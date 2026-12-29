//! What the reader says about documents that are not as they should be.

use siri_transit::{Kind, Record, Writer, check, read};

const NS: &str = r#"xmlns="http://www.siri.org.uk/siri""#;

fn vehicle(content: &str) -> String {
    format!(
        "<Siri {NS}><ServiceDelivery><ResponseTimestamp>2026-12-29T08:00:00Z</ResponseTimestamp>\
        <VehicleMonitoringDelivery><ResponseTimestamp>2026-12-29T08:00:00Z</ResponseTimestamp><VehicleActivity>\
        <RecordedAtTime>2026-12-29T08:00:00Z</RecordedAtTime><ValidUntilTime>2026-12-29T08:05:00Z</ValidUntilTime>\
        <MonitoredVehicleJourney>{content}</MonitoredVehicleJourney></VehicleActivity></VehicleMonitoringDelivery></ServiceDelivery></Siri>"
    )
}

/// Kind, path and text of every finding.
fn findings(content: &str) -> Vec<(Kind, String, String)> {
    let summary = check(vehicle(content).as_bytes()).unwrap();
    summary.findings.iter().map(|f| (f.kind, f.path.clone(), f.text.clone())).collect()
}

fn one(content: &str) -> (Kind, String, String) {
    let found = findings(content);
    assert_eq!(found.len(), 1, "{found:?}");
    found.into_iter().next().unwrap()
}

#[test]
fn a_valid_document_has_none() {
    assert_eq!(findings("<LineRef>L</LineRef><Monitored>true</Monitored><VehicleRef>V</VehicleRef>"), []);
}

#[test]
fn each_fault_has_its_kind_path_and_text() {
    let j = "MonitoredVehicleJourney";
    let expect = |content: &str, kind, path: &str, text: &str| {
        assert_eq!(one(content), (kind, format!("{j}/{path}"), text.to_owned()), "{content}");
    };
    expect("<Monitored>perhaps</Monitored>", Kind::InvalidValue, "Monitored", "perhaps");
    expect("<Occupancy>cosy</Occupancy>", Kind::UnlistedCode, "Occupancy", "cosy");
    expect("<LineReff>L</LineReff>", Kind::UnknownElement, "LineReff", "");
    expect("<VehicleRef>V</VehicleRef><LineRef>L</LineRef>", Kind::OutOfOrder, "LineRef", "");
    expect("<LineRef>L</LineRef><LineRef>M</LineRef>", Kind::Repeated, "LineRef", "");
    expect("<LineRef colour='red'>L</LineRef>", Kind::StrayAttribute, "LineRef", "colour");
    assert_eq!(one("late<LineRef>L</LineRef>"), (Kind::StrayText, j.into(), "late".into()));
    expect(
        "<FramedVehicleJourneyRef><DataFrameRef>D</DataFrameRef></FramedVehicleJourneyRef>",
        Kind::Missing,
        "FramedVehicleJourneyRef/DatedVehicleJourneyRef",
        "",
    );
}

#[test]
fn a_choice_that_is_not_made_is_missing() {
    let summary = check(vehicle("<VehicleLocation/>").as_bytes()).unwrap();
    let finding = summary.findings.iter().next().unwrap().to_string();
    assert!(finding.contains("MonitoredVehicleJourney/VehicleLocation: element missing"), "{finding}");
    assert!(finding.contains("one of Longitude, Latitude, Coordinates"), "{finding}");
}

#[test]
fn a_document_without_namespace_is_read_and_reported() {
    let xml = vehicle("<LineRef>L</LineRef>").replace(NS, "");
    let summary = check(xml.as_bytes()).unwrap();
    assert_eq!(summary.vehicles, 1);
    assert_eq!(summary.findings.count(Kind::NoNamespace), 1);
    assert_eq!(summary.findings.total(), 1);
}

#[test]
fn a_type_named_by_the_schema_is_no_fault() {
    let xsi = "xmlns:xsi='http://www.w3.org/2001/XMLSchema-instance' xsi:type='LineRefStructure'";
    assert_eq!(findings(&format!("<LineRef {xsi}>L</LineRef>")), []);
}

#[test]
fn what_cannot_be_read_is_empty_and_kept() {
    // Placeholders of this kind are in live feeds.
    let sent = "0001-01-01T00:00:00+00:53:28";
    let xml = vehicle(&format!(
        "<MonitoredCall><StopPointRef>A</StopPointRef><ActualArrivalTime>{sent}</ActualArrivalTime></MonitoredCall>"
    ));
    let mut feed = read(xml.as_bytes()).unwrap();
    let journey = feed.vehicles().next().unwrap().unwrap().monitored_vehicle_journey.unwrap();
    let call = journey.calls().next().unwrap();
    assert_eq!(call.actual_arrival_time, None);
    assert_eq!(call.arrival(), None);
    assert_eq!(call.extra.get("ActualArrivalTime").unwrap().text(), sent);
    assert_eq!(feed.findings().count(Kind::InvalidValue), 1);
}

#[test]
fn no_time_is_guessed() {
    for sent in [
        "2026-12-29T08:00:00",
        "2026-12-29T08:00:00+01:00:30",
        "0000-01-01T00:00:00Z",
        "2026-02-30T08:00:00Z",
        "08:00",
        "",
    ] {
        let found = one(&format!("<OriginAimedDepartureTime>{sent}</OriginAimedDepartureTime>"));
        assert_eq!((found.0, found.2.as_str()), (Kind::InvalidValue, sent));
    }
}

#[test]
fn an_unlisted_code_stays_visible() {
    let xml = vehicle("<Occupancy>cosy</Occupancy>");
    let journey = read(xml.as_bytes()).unwrap().vehicles().next().unwrap().unwrap();
    let occupancy = journey.monitored_vehicle_journey.unwrap().occupancy.unwrap();
    assert_eq!(occupancy.as_str(), "cosy");
}

#[test]
fn a_finding_names_the_record() {
    let xml = vehicle("<VehicleRef>V7</VehicleRef><LineRef>L</LineRef>");
    let summary = check(xml.as_bytes()).unwrap();
    assert_eq!(summary.findings.iter().next().unwrap().record, "VehicleActivity[1] V7");
}

#[test]
fn reading_goes_on_after_a_fault() {
    let xml = vehicle("<Monitored>perhaps</Monitored>");
    let begin = xml.find("<VehicleActivity>").unwrap();
    let end = xml.find("</VehicleActivity>").unwrap() + "</VehicleActivity>".len();
    let twice = format!("{}{}", &xml[..end], &xml[begin..]);
    let records = read(twice.as_bytes()).unwrap().filter(|r| matches!(r, Ok(Record::Vehicle(_)))).count();
    assert_eq!(records, 2);
}

fn error(document: &str) -> String {
    match read(document.as_bytes()) {
        Ok(_) => panic!("accepted: {document}"),
        Err(e) => e.to_string(),
    }
}

#[test]
fn a_vdv_document_is_named_as_such() {
    let plain = error("<DatenAbrufenAntwort/>");
    assert!(plain.contains("DatenAbrufenAntwort") && plain.contains("VDV 453/454"), "{plain}");
    let prefixed = error(r#"<v:AboAntwort xmlns:v="vdv453ger"/>"#);
    assert!(prefixed.contains("VDV 453/454"), "{prefixed}");
    assert!(!error("<html/>").contains("VDV"));
}

#[test]
fn a_repeated_element_is_reported_with_and_without_a_field() {
    for name in ["LineRef", "GroupOfLinesRef"] {
        let twice = format!("<{name}>a</{name}><{name}>b</{name}>");
        assert_eq!(one(&twice), (Kind::Repeated, format!("MonitoredVehicleJourney/{name}"), String::new()));
    }
    assert_eq!(findings("<DirectionName>a</DirectionName><DirectionName>b</DirectionName>"), []);
}

#[test]
fn a_second_message_is_reported() {
    let body = "<ServiceDelivery><ResponseTimestamp>2026-12-29T08:00:00Z</ResponseTimestamp><VehicleMonitoringDelivery><ResponseTimestamp>2026-12-29T08:00:00Z</ResponseTimestamp></VehicleMonitoringDelivery></ServiceDelivery>";
    let xml = |content: &str| format!(r#"<Siri xmlns="http://www.siri.org.uk/siri">{content}</Siri>"#);
    for (content, name) in [(format!("{body}{body}"), "ServiceDelivery"), ("<x xmlns='urn:x'/>".into(), "x")]
    {
        let summary = check(xml(&content).as_bytes()).unwrap();
        let found: Vec<_> =
            summary.findings.iter().map(|f| (f.kind, &f.record[..f.record.len() - 3])).collect();
        assert_eq!(found, [(Kind::UnknownElement, name)]);
    }
}

#[test]
fn elements_in_a_value_are_named_as_the_fault() {
    let xml = vehicle("<LineRef>a<b/></LineRef>");
    let summary = check(xml.as_bytes()).unwrap();
    assert!(summary.findings.iter().next().unwrap().to_string().contains("without elements"));
}

#[test]
fn a_boolean_in_another_case_is_read_and_reported() {
    let xml = vehicle("<Monitored>True</Monitored>");
    let mut feed = read(xml.as_bytes()).unwrap();
    let journey = feed.vehicles().next().unwrap().unwrap().monitored_vehicle_journey.unwrap();
    assert_eq!(journey.monitored, Some(true));
    assert!(journey.extra.is_empty());
    let finding = feed.findings().iter().next().unwrap();
    assert_eq!((finding.kind, finding.text.as_str()), (Kind::InvalidValue, "True"));
}

/// Path and text of what is implausible.
fn implausible(content: &str) -> Vec<(String, String)> {
    let found = findings(content);
    assert!(found.iter().all(|f| f.0 == Kind::Implausible), "{found:?}");
    let path = |p: &str| p.strip_prefix("MonitoredVehicleJourney/").unwrap().to_owned();
    found.into_iter().map(|(_, p, text)| (path(&p), text)).collect()
}

fn time(name: &str, minute: u32) -> String {
    format!("<{name}>2026-12-29T08:{minute:02}:00Z</{name}>")
}

#[test]
fn values_that_contradict_each_other_are_reported() {
    let found =
        implausible("<VehicleLocation><Longitude>0</Longitude><Latitude>0.0</Latitude></VehicleLocation>");
    assert_eq!(found, [("VehicleLocation".into(), "0 0".into())]);
    let null_island = "<VehicleLocation><Longitude>0</Longitude><Latitude>51.5</Latitude></VehicleLocation>";
    assert_eq!(implausible(null_island), []);

    let call =
        |inner: String| format!("<MonitoredCall><StopPointRef>A</StopPointRef>{inner}</MonitoredCall>");
    let early = call(time("ExpectedArrivalTime", 5) + &time("ExpectedDepartureTime", 4));
    let path = "MonitoredCall/ExpectedDepartureTime";
    assert_eq!(implausible(&early), [(path.into(), "2026-12-29T08:04:00Z".into())]);
    // The plan and the forecast may differ, and a cancelled call has no times to trust.
    let sources = call(time("ExpectedArrivalTime", 5) + &time("AimedDepartureTime", 4));
    assert_eq!(implausible(&sources), []);
    let status = |side: &str| format!("<{side}Status>cancelled</{side}Status>");
    let cancelled = time("ExpectedArrivalTime", 5)
        + &status("Arrival")
        + &time("ExpectedDepartureTime", 4)
        + &status("Departure");
    assert_eq!(implausible(&call(cancelled)), []);
}

#[test]
fn calls_against_the_order_of_the_journey_are_reported() {
    let calls = |calls: &[(u32, u32, &str)]| {
        let one = |(order, minute, more): &(u32, u32, &str)| {
            let time = time("AimedArrivalTime", *minute);
            format!(
                "<OnwardCall><StopPointRef>A</StopPointRef><Order>{order}</Order>{time}{more}</OnwardCall>"
            )
        };
        format!("<OnwardCalls>{}</OnwardCalls>", calls.iter().map(one).collect::<String>())
    };
    assert_eq!(implausible(&calls(&[(1, 0, ""), (3, 5, ""), (4, 5, "")])), []);
    let backwards = implausible(&calls(&[(1, 0, ""), (2, 5, ""), (3, 4, "")]));
    assert_eq!(
        backwards,
        [("OnwardCalls/OnwardCall/AimedArrivalTime".into(), "2026-12-29T08:04:00Z".into())]
    );
    let same = implausible(&calls(&[(1, 0, ""), (1, 5, "")]));
    assert_eq!(same, [("OnwardCalls/OnwardCall/Order".into(), "1".into())]);
    let cancelled = "<ArrivalStatus>cancelled</ArrivalStatus>";
    assert_eq!(implausible(&calls(&[(1, 9, cancelled), (2, 5, "")])), []);
}

#[test]
fn a_period_that_ends_before_it_begins_is_reported() {
    let period = siri_transit::model::Period {
        start_time: Some("2026-12-29T08:00:00Z".parse().unwrap()),
        end_time: Some("2026-12-29T09:00:00+02:00".parse().unwrap()),
        ..Default::default()
    };
    let situation = siri_transit::Situation { validity_period: vec![period], ..Default::default() };
    let now = "2026-12-29T08:00:00Z".parse().unwrap();
    let mut writer = Writer::new(Vec::new(), &siri_transit::Header::new("2.1", now)).unwrap();
    writer.write(&siri_transit::Delivery::situation_exchange(now).into()).unwrap();
    writer.write(&siri_transit::Frame::situations().into()).unwrap();
    writer.write(&situation.into()).unwrap();
    let findings = check(&writer.finish().unwrap()[..]).unwrap().findings;
    let found: Vec<_> =
        findings.iter().filter(|f| f.kind == Kind::Implausible).map(|f| &f.path[..]).collect();
    assert_eq!(found, ["ValidityPeriod/EndTime"]);
}
