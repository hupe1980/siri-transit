//! Any bytes are read without a panic. What was read can be written, and reads the same again.
#![no_main]

use libfuzzer_sys::fuzz_target;
use siri_transit::{Header, Limits, Record, Writer, read_with};

fn read(data: &[u8]) -> Option<(Header, Vec<Record>)> {
    let limits = Limits { record_bytes: 1 << 16, record_elements: 5_000, ..Limits::default() };
    let mut feed = read_with(data, limits).ok()?;
    let records = feed.by_ref().collect::<Result<_, _>>().ok()?;
    assert!(feed.findings().iter().all(|f| !f.to_string().chars().any(char::is_control)));
    Some((feed.header().clone(), records))
}

fn write(header: &Header, records: &[Record]) -> Vec<u8> {
    let mut writer = Writer::new(Vec::new(), header).expect("a header that was read");
    for record in records {
        writer.write(record).expect("a record that was read");
    }
    writer.finish().expect("a Vec takes everything")
}

fuzz_target!(|data: &[u8]| {
    let Some((header, records)) = read(data) else { return };
    // The first copy may order what was out of order, and may be longer than the limits allow.
    let once = write(&header, &records);
    let Some((header, records)) = read(&once) else { return };
    let twice = write(&header, &records);
    assert!(once == twice, "{}\n{}", String::from_utf8_lossy(&once), String::from_utf8_lossy(&twice));
});
