//! Against the official schemas and examples and live feeds, which are not in the repository.
//!
//! `tools/reference.sh`, then `cargo test --release --test reference -- --ignored`. Needs `xmllint`.

use std::{
    collections::BTreeMap,
    fs,
    path::{Path, PathBuf},
    process::Command,
};

use quick_xml::{NsReader, XmlVersion, events::Event, name::ResolveResult};
use siri_transit::{Kind, Limits, Writer, check, check_with, read};

const REFERENCE: &str = "reference";

fn files(dir: &str) -> Vec<PathBuf> {
    fn walk(dir: &Path, found: &mut Vec<PathBuf>) {
        for entry in
            fs::read_dir(dir).unwrap_or_else(|e| panic!("{}: {e}; run tools/reference.sh", dir.display()))
        {
            let path = entry.unwrap().path();
            if path.is_dir() {
                walk(&path, found);
            } else if path.extension().is_some_and(|e| e == "xml") {
                found.push(path);
            }
        }
    }
    let mut found = Vec::new();
    walk(&Path::new(REFERENCE).join(dir), &mut found);
    found.sort();
    assert!(!found.is_empty());
    found
}

/// The official examples whose root is `Siri`.
fn examples() -> Vec<PathBuf> {
    let mut all = files("SIRI/examples");
    all.retain(|p| read(&fs::read(p).unwrap()[..]).is_ok());
    all
}

/// Faults by the element the schema names. `xmllint` stops at the first misplaced child of an element.
/// `libxml2` cannot load schema 2.0, so everything is held against 2.3.
fn schema_faults(path: &Path) -> BTreeMap<String, u64> {
    let output = Command::new("xmllint")
        .args(["--huge", "--noout", "--nonet", "--schema"])
        .arg(Path::new(REFERENCE).join("SIRI/xsd/siri.xsd"))
        .arg(path)
        .output()
        .expect("xmllint");
    // 0: valid, 3 and 4: not valid. Anything else means that nothing was checked.
    assert!(matches!(output.status.code(), Some(0 | 3 | 4)), "{}", String::from_utf8_lossy(&output.stderr));
    let mut faults = BTreeMap::new();
    for line in String::from_utf8_lossy(&output.stderr).lines() {
        if !line.contains("validity error") {
            continue;
        }
        // Digits beyond what libxml2 can hold are no fault of the document.
        let number = line.split('\'').nth(3).unwrap_or("");
        if line.contains("xs:decimal") && number.len() > 24 && number.parse::<f64>().is_ok() {
            continue;
        }
        let element = line.split("Element '").nth(1).and_then(|l| l.split('\'').next()).unwrap_or(line);
        *faults.entry(element.rsplit('}').next().unwrap().to_owned()).or_default() += 1;
    }
    faults
}

/// Every element with its path, attributes and text, whatever the order of siblings.
fn flat(xml: &[u8]) -> Vec<String> {
    struct Open {
        name: String,
        attributes: Vec<String>,
        text: String,
    }
    let mut reader = NsReader::from_reader(xml);
    reader.config_mut().expand_empty_elements = true;
    let (mut open, mut found): (Vec<Open>, Vec<String>) = (Vec::new(), Vec::new());
    let mut buf = Vec::new();
    loop {
        let (namespace, event) = reader.read_resolved_event_into(&mut buf).unwrap();
        let uri = |r: &ResolveResult<'_>| match r {
            ResolveResult::Bound(n) => {
                let uri: &str = n.as_ref();
                uri.to_owned()
            }
            _ => String::new(),
        };
        match event {
            Event::Start(start) => {
                let local = start.local_name();
                let local: &str = local.as_ref();
                let name = format!("{{{}}}{local}", uri(&namespace));
                let mut attributes = Vec::new();
                for a in start.attributes() {
                    let a = a.unwrap();
                    let key: &str = a.key.as_ref();
                    if key.starts_with("xmlns") || key.ends_with(":type") {
                        continue;
                    }
                    let key = key.rsplit(':').next().unwrap().to_owned();
                    attributes
                        .push(format!("{key}={}", a.normalized_value(XmlVersion::Implicit1_0).unwrap()));
                }
                attributes.sort();
                open.push(Open { name, attributes, text: String::new() });
            }
            Event::Text(t) => {
                if let Some(o) = open.last_mut() {
                    o.text.push_str(&t.xml10_content());
                }
            }
            Event::CData(t) => open.last_mut().unwrap().text.push_str(&t.xml10_content()),
            Event::GeneralRef(r) => {
                let name: &str = r.as_ref();
                let c = match name {
                    "lt" => '<',
                    "gt" => '>',
                    "amp" => '&',
                    "apos" => '\'',
                    "quot" => '"',
                    _ => r.resolve_char_ref().unwrap().unwrap(),
                };
                open.last_mut().unwrap().text.push(c);
            }
            Event::End(_) => {
                let path: Vec<_> = open.iter().map(|o| o.name.as_str()).collect();
                let path = path.join("/");
                let o = open.pop().unwrap();
                found.push(format!("{path} {:?} {:?}", o.attributes, normal(o.text.trim())));
            }
            Event::Eof => break,
            _ => {}
        }
        buf.clear();
    }
    found.sort();
    found
}

/// One spelling for values that have several.
fn normal(text: &str) -> String {
    match text {
        "true" => "1".into(),
        "false" => "0".into(),
        _ => match text.parse::<f64>() {
            Ok(n) if n.is_finite() => n.to_string(),
            _ => text.into(),
        },
    }
}

fn copy(xml: &[u8]) -> Vec<u8> {
    let feed = read(xml).unwrap();
    let mut writer = Writer::new(Vec::new(), feed.header()).unwrap();
    for record in feed {
        writer.write(&record.unwrap()).unwrap();
    }
    writer.finish().unwrap()
}

fn comes_back(path: &Path) -> Vec<u8> {
    let xml = fs::read(path).unwrap();
    let copy = copy(&xml);
    let (before, after) = (flat(&xml), flat(&copy));
    if before != after {
        let lost: Vec<_> = before.iter().filter(|l| after.binary_search(l).is_err()).take(5).collect();
        let new: Vec<_> = after.iter().filter(|l| before.binary_search(l).is_err()).take(5).collect();
        panic!(
            "{}: {} elements, then {}\nlost {lost:#?}\nnew {new:#?}",
            path.display(),
            before.len(),
            after.len()
        );
    }
    copy
}

#[test]
#[ignore = "needs reference"]
fn every_record_of_the_feeds_is_read() {
    for path in files("feeds") {
        let xml = fs::read_to_string(&path).unwrap();
        let count = |name: &str| xml.matches(&format!("</{name}>")).count() as u64;
        let summary = check(xml.as_bytes()).unwrap();
        let expected =
            (count("EstimatedVehicleJourney"), count("VehicleActivity"), count("PtSituationElement"));
        assert_eq!((summary.journeys, summary.vehicles, summary.situations), expected, "{}", path.display());
    }
}

#[test]
#[ignore = "needs reference"]
fn the_findings_in_the_feeds_are_the_faults_the_schema_names() {
    for path in files("feeds") {
        let input = std::io::BufReader::new(fs::File::open(&path).unwrap());
        let limits = Limits { findings: usize::MAX, ..Limits::default() };
        let mut ours: BTreeMap<String, u64> = BTreeMap::new();
        for finding in &check_with(input, limits).unwrap().findings {
            // A schema cannot compare two values.
            if finding.kind == Kind::Implausible {
                continue;
            }
            // For a missing element the schema names the one that stands in its place.
            let element = match (finding.kind, finding.record.split('[').next()) {
                (Kind::Missing, Some("PtSituationElement")) if finding.path.is_empty() => "Severity",
                _ => finding.path.rsplit('/').next().unwrap(),
            };
            *ours.entry(element.to_owned()).or_default() += 1;
        }
        assert_eq!(ours, schema_faults(&path), "{}", path.display());
    }
}

#[test]
#[ignore = "needs reference"]
fn the_official_examples_have_no_findings() {
    let mut wrong = Vec::new();
    let all = examples();
    for path in &all {
        let summary = check(&fs::read(path).unwrap()[..]).unwrap();
        for finding in &summary.findings {
            // The schema allows a time without offset and years beyond 9999; this crate does not.
            if ["2026-05-17T16:00:00", "22023-11-17T09:30:47-05:00"].contains(&finding.text.as_str()) {
                continue;
            }
            // Two examples hold calls that depart before they arrive or come before the call before.
            let known = ["ext_estimatedTimetable_response_deadrun.xml", "exv_vehicleMonitoring_response.xml"];
            if finding.kind == Kind::Implausible && known.iter().any(|name| path.ends_with(name)) {
                continue;
            }
            wrong.push(format!("{}: {finding}", path.display()));
        }
        assert_eq!(summary.findings.count(Kind::NoNamespace), 0);
    }
    assert!(wrong.is_empty(), "{} findings in {} examples\n{}", wrong.len(), all.len(), wrong.join("\n"));
}

#[test]
#[ignore = "needs reference"]
fn the_official_examples_come_back_and_stay_valid() {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR"));
    let all = examples();
    println!("{} examples", all.len());
    for (i, path) in all.iter().enumerate() {
        let copy = comes_back(path);
        if schema_faults(path).is_empty() {
            let file = dir.join(format!("copy{i}.xml"));
            fs::write(&file, copy).unwrap();
            assert_eq!(schema_faults(&file), BTreeMap::new(), "{}", path.display());
        }
    }
}

#[test]
#[ignore = "needs reference"]
fn the_feeds_come_back() {
    for path in files("feeds") {
        comes_back(&path);
    }
}
