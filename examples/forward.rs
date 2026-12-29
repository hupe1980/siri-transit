//! Copies a delivery, but only the journeys of one line: `cargo run --example forward -- IN OUT LINE`.

use siri_transit::{Record, Writer};
use std::{fs::File, io::BufReader};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut args = std::env::args().skip(1);
    let mut next = || args.next().ok_or("usage: forward IN OUT LINE");
    let (from, to, line) = (next()?, next()?, next()?);
    let feed = siri_transit::read(BufReader::new(File::open(from)?))?;
    let mut writer = Writer::new(File::create(to)?, feed.header())?;
    for record in feed {
        let record = record?;
        if !matches!(&record, Record::Journey(j) if j.line_ref.as_ref() != Some(&line)) {
            writer.write(&record)?;
        }
    }
    writer.finish()?;
    Ok(())
}
