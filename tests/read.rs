//! Reading documents that are as they should be.

use siri_transit::{
    Call, CallStatus, Header, Journey, Kind, Level, Record, Situation, TimeSource, Timestamp, check,
    model::{FramedJourneyRef, Period},
    read,
};

const NS: &str = r#"xmlns="http://www.siri.org.uk/siri""#;

fn timetable(journeys: &str) -> String {
    format!(
        r#"<Siri {NS} version="2.1"><ServiceDelivery>
        <ResponseTimestamp>2026-12-29T08:00:00+01:00</ResponseTimestamp><ProducerRef>P</ProducerRef><MoreData>true</MoreData>
        <EstimatedTimetableDelivery version="2.1"><ResponseTimestamp>2026-12-29T08:00:00+01:00</ResponseTimestamp>
        <EstimatedJourneyVersionFrame><RecordedAtTime>2026-12-29T08:00:00+01:00</RecordedAtTime>{journeys}</EstimatedJourneyVersionFrame>
        </EstimatedTimetableDelivery></ServiceDelivery></Siri>"#
    )
}

const JOURNEY: &str = "<EstimatedVehicleJourney><LineRef>L1</LineRef><DirectionRef>out</DirectionRef>
    <FramedVehicleJourneyRef><DataFrameRef>2026-12-29</DataFrameRef><DatedVehicleJourneyRef>J1</DatedVehicleJourneyRef></FramedVehicleJourneyRef>
    <EstimatedCalls><EstimatedCall><StopPointRef>A</StopPointRef>
    <AimedDepartureTime>2026-12-29T08:10:00+01:00</AimedDepartureTime>
    <ExpectedDepartureTime>2026-12-29T07:12:00Z</ExpectedDepartureTime></EstimatedCall></EstimatedCalls></EstimatedVehicleJourney>";

#[test]
fn a_timetable_gives_header_delivery_frame_and_journey_in_this_order() {
    let xml = timetable(JOURNEY);
    let mut feed = read(xml.as_bytes()).unwrap();
    assert_eq!(feed.header().version.as_deref(), Some("2.1"));
    assert_eq!(feed.header().message.as_deref(), Some("ServiceDelivery"));
    assert_eq!(feed.header().producer_ref.as_deref(), Some("P"));
    assert_eq!(feed.header().more_data, Some(true));
    assert_eq!(feed.header().response_timestamp.unwrap().to_string(), "2026-12-29T08:00:00+01:00");

    let records: Vec<_> = feed.by_ref().map(Result::unwrap).collect();
    let [Record::Delivery(delivery), Record::Frame(frame), Record::Journey(journey)] = &records[..] else {
        panic!("{records:?}")
    };
    assert_eq!(delivery.name, "EstimatedTimetableDelivery");
    assert_eq!(frame.name, "EstimatedJourneyVersionFrame");
    assert_eq!(journey.id(), Some("J1"));
    assert!(feed.findings().is_empty(), "{:?}", feed.findings());
}

#[test]
fn a_departure_is_the_actual_else_the_expected_else_the_aimed_time() {
    let departure = |times: &str| {
        let xml = timetable(
            &JOURNEY.replace("<ExpectedDepartureTime>2026-12-29T07:12:00Z</ExpectedDepartureTime>", times),
        );
        let mut feed = read(xml.as_bytes()).unwrap();
        let journey = feed.journeys().next().unwrap().unwrap();
        journey.calls().next().unwrap().departure().unwrap()
    };
    let aimed = departure("");
    // The producer says nothing about a delay; that is not "on time".
    assert_eq!((aimed.source, aimed.delay_seconds), (TimeSource::Aimed, None));
    // The delay is right across two offsets.
    let expected = departure("<ExpectedDepartureTime>2026-12-29T07:12:00Z</ExpectedDepartureTime>");
    assert_eq!((expected.source, expected.delay_seconds), (TimeSource::Expected, Some(120)));
}

#[test]
fn vehicles_and_situations_are_typed() {
    let xml = format!(
        r#"<Siri {NS} version="2.0"><ServiceDelivery><ResponseTimestamp>2026-12-29T08:00:00Z</ResponseTimestamp>
        <VehicleMonitoringDelivery version="2.0"><ResponseTimestamp>2026-12-29T08:00:00Z</ResponseTimestamp>
        <VehicleActivity><RecordedAtTime>2026-12-29T08:00:00Z</RecordedAtTime><ValidUntilTime>2026-12-29T08:05:00Z</ValidUntilTime>
        <MonitoredVehicleJourney><LineRef>L1</LineRef><VehicleRef>V7</VehicleRef></MonitoredVehicleJourney></VehicleActivity></VehicleMonitoringDelivery>
        <SituationExchangeDelivery version="2.0"><ResponseTimestamp>2026-12-29T08:00:00Z</ResponseTimestamp>
        <Situations><PtSituationElement><CreationTime>2026-12-29T08:00:00Z</CreationTime><SituationNumber>S1</SituationNumber>
        <Summary xml:lang="de">Gesperrt</Summary><Summary xml:lang="fr">Fermé &amp; barré</Summary></PtSituationElement></Situations></SituationExchangeDelivery></ServiceDelivery></Siri>"#
    );
    let vehicle = read(xml.as_bytes()).unwrap().vehicles().next().unwrap().unwrap();
    assert_eq!(vehicle.monitored_vehicle_journey.unwrap().vehicle_ref.as_deref(), Some("V7"));
    let situation = read(xml.as_bytes()).unwrap().situations().next().unwrap().unwrap();
    assert_eq!(situation.summary.len(), 2);
    assert_eq!(situation.summary[1].value, "Fermé & barré");
    assert_eq!(situation.summary[1].lang.as_deref(), Some("fr"));
}

#[test]
fn a_refused_delivery_says_why() {
    let xml = format!(
        r#"<Siri {NS}><ServiceDelivery><ResponseTimestamp>2026-12-29T08:00:00Z</ResponseTimestamp>
        <VehicleMonitoringDelivery><ResponseTimestamp>2026-12-29T08:00:00Z</ResponseTimestamp><Status>false</Status>
        <ErrorCondition><OtherError><ErrorText>closed</ErrorText></OtherError></ErrorCondition></VehicleMonitoringDelivery></ServiceDelivery></Siri>"#
    );
    // Also for a program that asks for vehicles only.
    let mut feed = read(xml.as_bytes()).unwrap();
    assert_eq!(feed.vehicles().count(), 0);
    let finding = feed.findings().iter().next().unwrap();
    assert_eq!((finding.kind, finding.text.as_str()), (Kind::ProducerError, "OtherError closed"));
    assert_eq!(finding.record, "VehicleMonitoringDelivery[1]");

    let whole = format!("<Siri {NS}><ServiceDelivery><Status>false</Status></ServiceDelivery></Siri>");
    let summary = check(whole.as_bytes()).unwrap();
    assert_eq!(summary.findings.count(Kind::ProducerError), 1, "{:?}", summary.findings);
}

#[test]
fn services_without_types_and_requests_arrive_as_elements() {
    let monitoring = format!(
        r#"<Siri {NS}><ServiceDelivery><StopMonitoringDelivery><ResponseTimestamp>2026-12-29T08:00:00Z</ResponseTimestamp>
        <MonitoredStopVisit><MonitoringRef>M</MonitoringRef></MonitoredStopVisit></StopMonitoringDelivery></ServiceDelivery></Siri>"#
    );
    let records: Vec<_> = read(monitoring.as_bytes()).unwrap().map(Result::unwrap).collect();
    let [Record::Delivery(_), Record::Other(Level::Delivery, visit)] = &records[..] else {
        panic!("{records:?}")
    };
    assert_eq!(visit.get("MonitoringRef").unwrap().text(), "M");

    let request =
        format!("<Siri {NS}><CheckStatusRequest><RequestorRef>R</RequestorRef></CheckStatusRequest></Siri>");
    let mut feed = read(request.as_bytes()).unwrap();
    assert_eq!(feed.header().message.as_deref(), Some("CheckStatusRequest"));
    let Some(Ok(Record::Other(Level::Message, requestor))) = feed.next() else { panic!() };
    assert_eq!(requestor.text(), "R");
}

#[test]
fn prefixes_do_not_matter_and_foreign_elements_keep_their_namespace() {
    let xml = r#"<s:Siri xmlns:s="http://www.siri.org.uk/siri"><s:ServiceDelivery><s:VehicleMonitoringDelivery>
        <s:VehicleActivity><s:MonitoredVehicleJourney><s:LineRef>L</s:LineRef></s:MonitoredVehicleJourney>
        <s:Extensions><Heat xmlns="urn:x" unit="C">21</Heat></s:Extensions></s:VehicleActivity></s:VehicleMonitoringDelivery></s:ServiceDelivery></s:Siri>"#;
    let vehicle = read(xml.as_bytes()).unwrap().vehicles().next().unwrap().unwrap();
    let heat = vehicle.extra.get("Extensions").unwrap().get("Heat").unwrap();
    assert_eq!((heat.namespace.as_deref(), heat.text().as_str()), (Some("urn:x"), "21"));
    assert_eq!(heat.attributes[0].value, "C");
}

#[test]
fn a_situation_is_valid_in_its_periods() {
    let period = |start: &str, end: Option<&str>| Period {
        start_time: Some(start.parse().unwrap()),
        end_time: end.map(|e| e.parse().unwrap()),
        ..Default::default()
    };
    let situation = Situation {
        validity_period: vec![
            Period { start_time: None, ..period("2026-11-01T00:00:00Z", Some("2026-11-02T00:00:00Z")) },
            period("2026-12-01T00:00:00Z", Some("2026-12-02T00:00:00Z")),
            period("2026-12-29T09:00:00+01:00", None),
        ],
        ..Default::default()
    };
    for (time, valid) in [
        ("1999-12-31T00:00:00Z", true),
        ("2026-11-03T00:00:00Z", false),
        ("2026-12-01T12:00:00Z", true),
        ("2026-12-03T00:00:00Z", false),
        ("2026-12-29T07:59:59Z", false),
        ("2026-12-29T08:00:00Z", true),
    ] {
        assert_eq!(situation.is_valid_at(time.parse().unwrap()), valid, "{time}");
    }
}

#[test]
fn a_situation_without_a_period_is_valid() {
    assert!(Situation::default().is_valid_at("2026-12-29T08:00:00Z".parse().unwrap()));
}

fn at(minute: u32) -> Option<Timestamp> {
    Some(format!("2026-12-29T08:{minute:02}:00Z").parse().unwrap())
}

#[test]
fn a_call_is_cancelled_when_every_side_it_has_is() {
    let cancelled = Some(CallStatus::Cancelled);
    let first = Call { aimed_departure_time: at(0), departure_status: cancelled.clone(), ..Call::default() };
    assert!(first.is_cancelled());
    let last = Call { aimed_arrival_time: at(9), arrival_status: cancelled.clone(), ..Call::default() };
    assert!(last.is_cancelled());
    // It still arrives.
    let half = Call { aimed_arrival_time: at(0), ..first.clone() };
    assert!(!half.is_cancelled());
    let on_time = Call { departure_status: Some(CallStatus::OnTime), ..last.clone() };
    assert!(!on_time.is_cancelled());
    assert!(!Call::default().is_cancelled());
    assert!(Call { cancellation: Some(true), ..Call::default() }.is_cancelled());

    let journey = |complete, calls: &[&Call]| Journey {
        is_complete_stop_sequence: complete,
        estimated_calls: calls.iter().copied().cloned().collect(),
        ..Journey::default()
    };
    assert!(journey(Some(true), &[&first, &last]).is_cancelled());
    assert!(!journey(None, &[&first, &last]).is_cancelled());
    assert!(!journey(Some(true), &[&first, &half]).is_cancelled());
    assert!(!journey(Some(true), &[]).is_cancelled());
}

#[test]
fn a_journey_has_an_id_and_a_day() {
    let framed = FramedJourneyRef {
        data_frame_ref: Some("2026-12-29".into()),
        dated_vehicle_journey_ref: Some("J".into()),
        ..Default::default()
    };
    let journey = Journey {
        framed_vehicle_journey_ref: Some(framed),
        vehicle_journey_ref: Some("P".into()),
        ..Journey::default()
    };
    assert_eq!((journey.id(), journey.day()), (Some("J"), Some("2026-12-29")));
    let monitored = Journey { framed_vehicle_journey_ref: None, ..journey };
    assert_eq!((monitored.id(), monitored.day()), (Some("P"), None));
    // In a timetable the element names the journey that this one stands for.
    let timetable = Journey { estimated_calls: vec![Call::default()], ..monitored };
    assert_eq!(timetable.id(), None);
}

#[test]
fn an_empty_element_has_the_value_of_the_schema() {
    let xml = timetable(&JOURNEY.replace("<EstimatedCalls>", "<Monitored/><EstimatedCalls>").replace(
        "</StopPointRef>",
        "</StopPointRef><Cancellation/><PredictionInaccurate></PredictionInaccurate>",
    ));
    let mut feed = read(xml.as_bytes()).unwrap();
    let journey = feed.journeys().next().unwrap().unwrap();
    assert_eq!((journey.monitored, journey.cancellation), (Some(true), None));
    let call = &journey.estimated_calls[0];
    assert_eq!((call.cancellation, call.prediction_inaccurate), (Some(false), Some(false)));
    assert!(feed.findings().is_empty(), "{:?}", feed.findings());
}

#[test]
fn a_document_of_another_kind_is_named() {
    let error = |bytes: &[u8]| read(bytes).unwrap_err().to_string();
    assert!(error(b"\x1F\x8B\x08\0").contains("gzip"));
    assert!(error(b"\xFF\xFE<\0").contains("UTF-16"));
    assert!(error(b"{\"Siri\": {}}").contains("JSON"));
    let soap = error(b"<s:Envelope xmlns:s='http://schemas.xmlsoap.org/soap/envelope/'/>");
    assert!(soap.contains("SOAP"), "{soap}");
}

#[test]
fn a_header_is_made_in_one_line() {
    let header = Header::new("2.1", at(0).unwrap());
    assert_eq!(header.message.as_deref(), Some("ServiceDelivery"));
}
