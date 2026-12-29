//! Prints the departures from one stop: `cargo run --example departures -- FILE STOP`.

use std::{fs::File, io::BufReader};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut args = std::env::args().skip(1);
    let (path, stop) = (args.next().ok_or("no file")?, args.next().ok_or("no stop")?);
    let mut feed = siri_transit::read(BufReader::new(File::open(path)?))?;
    for journey in feed.journeys() {
        let journey = journey?;
        for call in journey.calls().filter(|c| c.stop_point_ref.as_ref() == Some(&stop)) {
            let Some(departure) = call.departure() else { continue };
            let line = journey.line_ref.as_deref().unwrap_or("?");
            let to = call.destination_display.first().map_or("", |t| &t.value);
            let gone = if journey.is_cancelled() || call.is_cancelled() { " CANCELLED" } else { "" };
            println!("{} {:?} {line} {to}{gone}", departure.time, departure.source);
        }
    }
    Ok(())
}
