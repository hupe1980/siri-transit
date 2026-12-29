//! Hostile input: it ends with an error and costs no more than the limits allow.

use std::{
    cell::Cell,
    io::{BufReader, Read},
    rc::Rc,
};

use siri_transit::{Error, Kind, Limits, check, check_with, read_with};

const HEAD: &str = r#"<Siri xmlns="http://www.siri.org.uk/siri"><ServiceDelivery><VehicleMonitoringDelivery><VehicleActivity>"#;

/// Gives `head` once and then `more` for ever, and counts.
struct Endless {
    head: Vec<u8>,
    more: Vec<u8>,
    given: Rc<Cell<usize>>,
}

impl Read for Endless {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        let at = self.given.get();
        for (i, b) in buf.iter_mut().enumerate() {
            let p = at + i;
            *b = match self.head.get(p) {
                Some(b) => *b,
                None => self.more[(p - self.head.len()) % self.more.len()],
            };
        }
        self.given.set(at + buf.len());
        Ok(buf.len())
    }
}

fn endless(head: &str, more: &str, limits: Limits) -> (Error, usize) {
    let given = Rc::new(Cell::new(0));
    let source = Endless { head: head.into(), more: more.into(), given: given.clone() };
    let error = check_with(BufReader::with_capacity(4096, source), limits).unwrap_err();
    (error, given.get())
}

fn limit_of(error: Error) -> &'static str {
    match error {
        Error::Limit { limit, .. } => limit,
        e => panic!("{e}"),
    }
}

#[test]
fn endless_input_stops_at_the_budget() {
    let limits = Limits { record_bytes: 100_000, ..Limits::default() };
    for (what, head, more) in [
        ("text", format!("{HEAD}<ItemIdentifier>"), "x"),
        ("tag", format!("{HEAD}<"), "x"),
        ("attribute", format!("{HEAD}<A b=\""), "x"),
        ("comment", format!("{HEAD}<!--"), "x"),
        ("instruction", format!("{HEAD}<?x "), "x"),
        ("cdata", format!("{HEAD}<A><![CDATA["), "x"),
        ("record", HEAD.to_owned(), "<A>x</A>"),
        ("references", format!("{HEAD}<A>"), "&amp;"),
        ("blank before the root", String::new(), " "),
        ("root tag", "<Siri a=\"".to_owned(), "x"),
        ("doctype", "<!DOCTYPE Siri [".to_owned(), "x"),
    ] {
        let (error, given) = endless(&head, more, limits);
        assert_eq!(limit_of(error), "record_bytes", "{what}");
        // The budget starts again at the record, which begins less than 1 kB into the document.
        assert!(given <= limits.record_bytes + 4096 + 1024, "{what}: took {given} bytes");
    }
}

#[test]
fn a_long_document_of_small_records_is_no_problem() {
    let record = "<VehicleActivity><ItemIdentifier>1</ItemIdentifier></VehicleActivity>";
    let xml = format!(
        "{}{}</VehicleMonitoringDelivery></ServiceDelivery></Siri>",
        HEAD.trim_end_matches("<VehicleActivity>"),
        record.repeat(5_000)
    );
    let limits = Limits { record_bytes: 1_000, record_elements: 10, ..Limits::default() };
    assert_eq!(check_with(xml.as_bytes(), limits).unwrap().vehicles, 5_000);
}

#[test]
fn elements_of_a_record_are_counted() {
    let limits = Limits { record_elements: 1_000, ..Limits::default() };
    assert_eq!(limit_of(endless(HEAD, "<A/>", limits).0), "record_elements");
}

#[test]
fn the_default_depth_is_safe_on_a_small_stack() {
    let run = || {
        // Untyped nesting, up to the limit and beyond it.
        for (depth, fine) in [(60, true), (100_000, false)] {
            let xml = format!(
                "{HEAD}{}{}</VehicleActivity></VehicleMonitoringDelivery></ServiceDelivery></Siri>",
                "<A>".repeat(depth),
                "</A>".repeat(depth)
            );
            match check(xml.as_bytes()) {
                Ok(_) => assert!(fine),
                Err(e) => assert!(!fine && limit_of(e) == "depth"),
            }
        }
    };
    std::thread::Builder::new().stack_size(512 << 10).spawn(run).unwrap().join().unwrap();
}

#[test]
fn attributes_are_counted_with_declarations_and_may_not_repeat() {
    let with = |attributes: &str| format!("{HEAD}<A {attributes}/>");
    let many: String = (0..65).map(|i| format!("a{i}='' ")).collect();
    let declared: String = (0..65).map(|i| format!("xmlns:a{i}='u' ")).collect();
    for xml in [with(&many), with(&declared)] {
        assert_eq!(limit_of(check(xml.as_bytes()).unwrap_err()), "attributes");
    }
    for twice in ["a='1' a='2'", "xmlns:p='u' xmlns:q='u' p:a='1' q:a='2'", "xmlns:p='u' xmlns:p='u'"] {
        assert!(matches!(check(with(twice).as_bytes()), Err(Error::Xml { .. })), "{twice}");
    }
}

#[test]
fn what_xml_can_do_and_siri_does_not_need_is_refused() {
    let dtd = r#"<!DOCTYPE Siri [<!ENTITY a "b">]><Siri xmlns="http://www.siri.org.uk/siri"/>"#;
    assert!(check(dtd.as_bytes()).unwrap_err().to_string().contains("document type"));
    for bad in ["&a;", "&#0;", "&#xFFFE;", "&#xD800;", "\u{1}", "&", "</B>", "<p:B/>", "<B a=1/>", "]]>"] {
        let xml = format!(
            "{HEAD}<A>{bad}</A></VehicleActivity></VehicleMonitoringDelivery></ServiceDelivery></Siri>"
        );
        assert!(
            matches!(check(xml.as_bytes()), Err(Error::Xml { .. })),
            "{bad:?}: {:?}",
            check(xml.as_bytes())
        );
    }
    // Names, wherever they are read: the message, a delivery, a record, inside a record.
    let siri = r#"<Siri xmlns="http://www.siri.org.uk/siri">"#;
    for before in ["", "<ServiceDelivery>", HEAD.trim_start_matches(siri)] {
        for name in ["S\u{15}Delivery", "a<Delivery", "1Delivery", "Delivery&"] {
            let xml = format!("{siri}{before}<{name}/>");
            let message = check(xml.as_bytes()).unwrap_err().to_string();
            assert!(message.contains("name that XML forbids"), "{xml}: {message}");
        }
    }
    for cut in [HEAD, "", "<Siri"] {
        assert!(matches!(check(cut.as_bytes()), Err(Error::Xml { .. })), "{cut:?}");
    }
    assert!(matches!(check(&b"<Siri>\xFF</Siri>"[..]), Err(Error::Xml { .. })));
}

#[test]
fn a_document_that_stops_anywhere_is_cut_off() {
    let whole = format!(
        "{HEAD}<A b='c'>&amp;<!-- d --><![CDATA[e]]></A></VehicleActivity></VehicleMonitoringDelivery></ServiceDelivery></Siri>"
    );
    for end in 1..whole.len() {
        let message = check(&whole.as_bytes()[..end]).unwrap_err().to_string();
        assert!(message.contains("cut off"), "{:?}: {message}", &whole[..end]);
    }
    assert!(check(whole.as_bytes()).is_ok());
}

#[test]
fn a_flood_of_findings_is_counted_and_not_kept() {
    let faults = format!("<{}/>", "N".repeat(300)).repeat(1_000);
    let more = format!("</VehicleActivity><VehicleActivity>{faults}").repeat(99);
    let xml = format!(
        "{HEAD}{faults}{more}</VehicleActivity></VehicleMonitoringDelivery></ServiceDelivery></Siri>"
    );
    let summary = check(xml.as_bytes()).unwrap();
    assert_eq!(summary.findings.count(Kind::UnknownElement), 100_000);
    assert_eq!(summary.findings.iter().count(), 100);
    assert!(summary.findings.iter().all(|f| f.path.len() <= 200 && f.text.len() <= 200));
}

#[test]
fn a_finding_and_an_error_print_on_one_line() {
    let xml = format!(
        "{HEAD}<ValidUntilTime>a&#10;b&#x9B;31m\u{202E}</ValidUntilTime></VehicleActivity></VehicleMonitoringDelivery></ServiceDelivery></Siri>"
    );
    for finding in &check(xml.as_bytes()).unwrap().findings {
        let line = finding.to_string();
        assert!(!line.chars().any(|c| c.is_control() || c == '\u{202E}'), "{line:?}");
    }
    let long = "a".repeat(1_000_000);
    let mut latin1 = format!("<?xml version='1.0' encoding='{long}'?><Siri>").into_bytes();
    latin1.extend(b"\xFC</Siri>");
    for (xml, says) in [
        (format!("{HEAD}</{long}>").into_bytes(), "expected `</VehicleActivity>`"),
        (format!("<{long}/>").into_bytes(), "not a SIRI document"),
        (latin1, "the document declares aaa"),
    ] {
        let line = check(&xml[..]).unwrap_err().to_string();
        assert!(line.contains(says) && line.len() < 300, "{line}");
    }
    let line = check(format!("{HEAD}</a\u{9B}31m\u{202E}>").as_bytes()).unwrap_err().to_string();
    assert!(line.contains("31m") && !line.chars().any(|c| c.is_control() || c == '\u{202E}'), "{line:?}");
}

#[test]
fn an_error_of_the_source_is_passed_on() {
    struct Broken;
    impl Read for Broken {
        fn read(&mut self, _: &mut [u8]) -> std::io::Result<usize> {
            Err(std::io::ErrorKind::ConnectionReset.into())
        }
    }
    let source = BufReader::new(HEAD.as_bytes().chain(Broken));
    let mut feed = read_with(source, Limits::default()).unwrap();
    let last = feed.by_ref().last().unwrap();
    assert!(matches!(last, Err(Error::Io(e)) if e.kind() == std::io::ErrorKind::ConnectionReset));
    assert!(feed.next().is_none());
}

#[test]
fn a_long_namespace_is_paid_for_by_every_element_that_uses_it() {
    let uri = "u".repeat(100_000);
    let root = format!("<Siri xmlns='http://www.siri.org.uk/siri' xmlns:p='{uri}'>");
    for many in
        ["<p:a/>", "<A p:a=''/>", "<A xmlns:x='http://www.w3.org/2001/XMLSchema-instance' x:type='p:a'/>"]
    {
        let xml = format!("{root}{}", &HEAD[HEAD.find('>').unwrap() + 1..]) + &many.repeat(1_000);
        assert_eq!(limit_of(check(xml.as_bytes()).unwrap_err()), "record_bytes", "{many}");
    }
}
