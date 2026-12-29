//! Writing what was read, and what was built.

use siri_transit::{
    Attribute, Call, Delivery, Element, Frame, Header, Journey, Level, Node, Record, Text, Writer, check,
    read,
};

fn copy(xml: &str) -> String {
    let feed = read(xml.as_bytes()).unwrap();
    let mut writer = Writer::new(Vec::new(), feed.header()).unwrap();
    for record in feed {
        writer.write(&record.unwrap()).unwrap();
    }
    String::from_utf8(writer.finish().unwrap()).unwrap()
}

fn records(xml: &str) -> Vec<Record> {
    read(xml.as_bytes()).unwrap().map(Result::unwrap).collect()
}

const DOCUMENT: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<Siri xmlns="http://www.siri.org.uk/siri" version="2.0"><ServiceDelivery><ResponseTimestamp>2026-12-29T08:00:00.120+01:00</ResponseTimestamp><Address>http://x/?a=1&amp;b=2</Address><EstimatedTimetableDelivery version="2.0"><ResponseTimestamp>2026-12-29T08:00:00+01:00</ResponseTimestamp><EstimatedJourneyVersionFrame><RecordedAtTime>2026-12-29T08:00:00+01:00</RecordedAtTime><EstimatedVehicleJourney><LineRef>L</LineRef><DirectionRef>1</DirectionRef><PublishedLineName xml:lang="de">A &lt; B</PublishedLineName><EstimatedCalls><EstimatedCall><StopPointRef>S</StopPointRef><ActualArrivalTime>0001-01-01T00:00:00+00:53:28</ActualArrivalTime></EstimatedCall></EstimatedCalls><Extensions><X xmlns="urn:x" k="&quot;&#10;">t<Y>u</Y></X></Extensions></EstimatedVehicleJourney></EstimatedJourneyVersionFrame></EstimatedTimetableDelivery></ServiceDelivery></Siri>"#;

#[test]
fn a_document_comes_back_with_everything_in_place() {
    let once = copy(DOCUMENT);
    assert_eq!(once, DOCUMENT);
}

#[test]
fn a_built_journey_has_the_order_of_the_standard() {
    let time = "2026-12-29T08:00:00+01:00".parse().unwrap();
    let journey = Journey {
        is_complete_stop_sequence: Some(true),
        estimated_calls: vec![Call {
            aimed_departure_time: Some(time),
            stop_point_ref: Some("S".into()),
            ..Call::default()
        }],
        direction_ref: Some("1".into()),
        line_ref: Some("L".into()),
        dated_vehicle_journey_ref: Some("J".into()),
        ..Journey::default()
    };
    let mut writer = Writer::new(Vec::new(), &Header::new("2.1", time)).unwrap();
    writer.write(&Delivery::estimated_timetable(time).into()).unwrap();
    writer.write(&Frame::journeys(time).into()).unwrap();
    writer.write(&journey.clone().into()).unwrap();
    let xml = writer.finish().unwrap();
    let summary = check(&xml[..]).unwrap();
    assert!(summary.findings.is_empty(), "{:?}", summary.findings);
    let back = read(&xml[..]).unwrap().journeys().next().unwrap().unwrap();
    assert_eq!(back, journey);
}

#[test]
fn a_record_needs_its_parents() {
    let header = Header { message: Some("ServiceDelivery".into()), ..Header::default() };
    let mut writer = Writer::new(Vec::new(), &header).unwrap();
    let error = writer.write(&Record::Journey(Journey::default())).unwrap_err();
    assert!(error.to_string().contains("before this record"), "{error}");
}

#[test]
fn a_text_cannot_become_markup() {
    let nasty = "</Siri><!-- ]]> & \" ' \r\n\t";
    let mut element = Element::with_text("Note", nasty);
    element.attributes.push(Attribute { name: "a".into(), namespace: None, value: nasty.into() });
    element.attributes.push(Attribute {
        name: "b".into(),
        namespace: Some("urn:\"<".into()),
        value: nasty.into(),
    });
    let header = Header { message: Some("CheckStatusRequest".into()), ..Header::default() };
    let mut writer = Writer::new(Vec::new(), &header).unwrap();
    let record = Record::Other(Level::Message, element);
    writer.write(&record).unwrap();
    let xml = String::from_utf8(writer.finish().unwrap()).unwrap();
    assert_eq!(records(&xml), [record]);
}

#[test]
fn what_xml_cannot_hold_is_refused() {
    let refused = |element: Element| {
        let mut writer = Writer::new(Vec::new(), &Header::default()).unwrap();
        assert!(writer.write(&Record::Other(Level::Root, element.clone())).is_err(), "{element:?}");
    };
    for name in ["", "a b", "a><b", "1a", "x:y", "a\u{0}"] {
        refused(Element::with_text(name, ""));
        refused(Element {
            name: "A".into(),
            attributes: vec![Attribute { name: name.into(), ..Attribute::default() }],
            ..Element::default()
        });
    }
    for text in ["\u{0}", "\u{1B}[31m", "\u{FFFE}"] {
        refused(Element::with_text("A", text));
        refused(Element {
            name: "A".into(),
            children: vec![Node::Element(Element {
                name: "B".into(),
                namespace: Some(text.into()),
                ..Element::default()
            })],
            ..Element::default()
        });
    }
    let journey = Journey {
        published_line_name: vec![Text { value: "\u{0}".into(), ..Text::default() }],
        ..Journey::default()
    };
    let feed = read(DOCUMENT.as_bytes()).unwrap();
    let mut writer = Writer::new(Vec::new(), feed.header()).unwrap();
    for record in feed {
        // A refused record leaves nothing behind, and writing goes on.
        if let Ok(record @ Record::Journey(_)) = &record {
            assert!(writer.write(&journey.clone().into()).is_err());
            writer.write(record).unwrap();
        } else {
            writer.write(&record.unwrap()).unwrap();
        }
    }
    assert_eq!(String::from_utf8(writer.finish().unwrap()).unwrap(), DOCUMENT);
}

const JOURNEY: &str = r#"<Siri xmlns="http://www.siri.org.uk/siri"><ServiceDelivery><EstimatedTimetableDelivery><EstimatedJourneyVersionFrame><EstimatedVehicleJourney>"#;

#[test]
fn a_list_stays_one_element() {
    let xml = JOURNEY.to_owned()
        + r#"<EstimatedCalls note="n"><EstimatedCall><Order>1</Order></EstimatedCall><Foo/></EstimatedCalls></EstimatedVehicleJourney></EstimatedJourneyVersionFrame></EstimatedTimetableDelivery></ServiceDelivery></Siri>"#;
    let again = copy(&xml);
    assert!(again.ends_with(&xml), "{again}");
}

#[test]
fn a_type_of_the_schema_keeps_its_prefix() {
    let xml = JOURNEY.to_owned()
        + r#"<Extensions><X xmlns:a0="urn:t" xmlns:i="http://www.w3.org/2001/XMLSchema-instance" i:type="a0:int">1</X></Extensions></EstimatedVehicleJourney></EstimatedJourneyVersionFrame></EstimatedTimetableDelivery></ServiceDelivery></Siri>"#;
    let again = copy(&xml);
    assert!(again.contains(r#"xmlns:a0="urn:t""#) && again.contains(r#":type="a0:int""#), "{again}");
    assert_eq!(records(&again), records(&xml));
    assert_eq!(copy(&again), again);
}

#[test]
fn a_record_in_a_strange_frame_comes_back() {
    for (delivery, frame, record) in [
        ("SituationExchangeDelivery", "Situations", "EstimatedVehicleJourney"),
        ("EstimatedTimetableDelivery", "EstimatedJourneyVersionFrame", "PtSituationElement"),
    ] {
        let xml = format!(
            r#"<Siri xmlns="http://www.siri.org.uk/siri"><ServiceDelivery><{delivery}><{frame}><{record}><A/></{record}></{frame}></{delivery}></ServiceDelivery></Siri>"#
        );
        assert!(copy(&xml).ends_with(&xml));
    }
}

#[test]
fn an_attribute_is_written_once() {
    let twice = Attribute { name: "a".into(), ..Attribute::default() };
    let element = Element { name: "A".into(), attributes: vec![twice.clone(), twice], ..Element::default() };
    let mut writer = Writer::new(Vec::new(), &Header::default()).unwrap();
    assert!(writer.write(&Record::Other(Level::Root, element)).is_err());
}
