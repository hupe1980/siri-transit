//! Speed (needs `tools/reference.sh`) and memory (also in CI): `cargo build --release --examples`, then
//! `cargo test --release --test budget -- --ignored --nocapture`.

use std::{fs::File, io::BufReader, process::Command, time::Instant};

const FEED: &str = "reference/feeds/et.xml";

#[test]
#[ignore = "needs reference and a quiet machine"]
fn the_large_feed_is_read_fast() {
    let megabytes = std::fs::metadata(FEED).expect("run tools/reference.sh").len() as f64 / 1e6;
    let mut best = f64::MAX;
    for _ in 0..20 {
        let start = Instant::now();
        let mut feed =
            siri_transit::read(BufReader::with_capacity(1 << 16, File::open(FEED).unwrap())).unwrap();
        let departures: usize =
            feed.journeys().map(|j| j.unwrap().calls().filter(|c| c.departure().is_some()).count()).sum();
        assert!(departures > 0);
        best = best.min(start.elapsed().as_secs_f64());
    }
    println!("{megabytes:.1} MB at {:.0} MB/s", megabytes / best);
    assert!(cfg!(debug_assertions) || megabytes / best >= 400.0);
}

#[test]
#[ignore = "needs the examples in release mode"]
fn a_long_document_is_read_in_little_memory() {
    let call = "<EstimatedCall><StopPointRef>S</StopPointRef><Order>1</Order><AimedDepartureTime>2026-12-29T08:00:00Z</AimedDepartureTime></EstimatedCall>";
    let journey = format!(
        "<EstimatedVehicleJourney><LineRef>L</LineRef><DirectionRef>1</DirectionRef><EstimatedVehicleJourneyCode>J</EstimatedVehicleJourneyCode><EstimatedCalls>{}</EstimatedCalls></EstimatedVehicleJourney>",
        call.repeat(30)
    );
    let path = std::env::temp_dir().join(format!("siri-transit-{}.xml", std::process::id()));
    let document = format!(
        r#"<Siri xmlns="http://www.siri.org.uk/siri"><ServiceDelivery><EstimatedTimetableDelivery><EstimatedJourneyVersionFrame>{}</EstimatedJourneyVersionFrame></EstimatedTimetableDelivery></ServiceDelivery></Siri>"#,
        journey.repeat(10_000)
    );
    std::fs::write(&path, &document).unwrap();
    let mac = cfg!(target_os = "macos");
    let output = Command::new("/usr/bin/time")
        .arg(if mac { "-l" } else { "-v" })
        .arg("target/release/examples/check")
        .arg(&path)
        .output()
        .expect("/usr/bin/time");
    std::fs::remove_file(&path).unwrap();
    assert!(String::from_utf8_lossy(&output.stdout).contains(" 10000 journeys"), "{output:?}");
    let report = String::from_utf8_lossy(&output.stderr);
    let line =
        report.lines().find(|l| l.to_lowercase().contains("maximum resident set size")).expect(&report);
    let number: f64 = line.split_whitespace().find_map(|w| w.parse().ok()).unwrap();
    let megabytes = if mac { number / 1e6 } else { number / 1e3 };
    println!("{megabytes:.1} MB of memory for a document of {} MB", document.len() / 1_000_000);
    assert!(megabytes < 10.0);
}
