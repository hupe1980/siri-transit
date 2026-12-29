+++
title = "siri-transit"
description = "SIRI (EN 15531) reader and checker for Rust and Python, writer for Rust: live journeys, vehicle positions and disruptions from feeds of any size."
template = "index.html"

[extra]
finding = 'EstimatedVehicleJourney[2] trip-1802 EstimatedCalls/EstimatedCall/AimedDepartureTime: invalid value "2026-12-29T08:02:00", expected a date and time with an offset, such as 2026-12-29T08:00:00+01:00 (byte 2052)'

# What the example prints for example.xml; python/tests/test_docs.py compares them.
[[extra.board]]
aimed = "08:00"
line = "5"
to = "University"
time = "08:01"
state = "actual"

[[extra.board]]
aimed = "08:02"
line = "18"
to = "Harbour"
time = "08:07"
state = "expected"

[[extra.board]]
aimed = "08:05"
line = "12"
to = "Airport"
time = "08:05"
state = "cancelled"

[[extra.board]]
aimed = "08:10"
line = "RE1"
to = "Lakeside"
time = "08:10"
state = "aimed"

[[extra.faq]]
q = "What is SIRI?"
a = "SIRI, the Service Interface for Real-time Information, is the European standard EN 15531 for live public transport data. Operators, control centres and passenger information systems exchange it as XML. [Read the introduction](@/docs/what-is-siri.md)."

[[extra.faq]]
q = "How do I read a SIRI XML file in Python?"
a = "Install it with `pip install siri-transit` and loop over `siri_transit.read(\"et.xml\").journeys()`. Vehicles and situations work the same way. Plain and gzip files, bytes and open files are accepted. [Python guide](@/docs/python.md)."

[[extra.faq]]
q = "How do I validate a SIRI file?"
a = "Run `siri-transit FILE` after installing the Python package, or call `check`. It names every record, element and value that breaks the standard, and times that contradict each other. It does not check the rules of national profiles. [What is checked](@/docs/findings.md)."

[[extra.faq]]
q = "Can it read GTFS Realtime, or VDV 453 and 454?"
a = "No. GTFS Realtime is a binary format, and VDV 453 and 454 are older German XML interfaces with other element names. VDV 736 is a profile of SIRI and works. [Compare the formats](@/docs/siri-and-vdv.md)."

[[extra.faq]]
q = "Do I need the official XML schema?"
a = "No. The names, the order and the types of the three supported services are built in. No schema is downloaded or included."

[[extra.faq]]
q = "Does it fetch feeds or manage subscriptions?"
a = "No. You fetch the data with the HTTP client you already use and hand over the bytes, a file or a stream. The library opens no connection."

[[extra.faq]]
q = "Can it write SIRI from Python?"
a = "No. Python reads and checks. Rust also writes: what was read, changed, filtered or built from nothing. [Writing in Rust](@/docs/writing.md)."

[[extra.faq]]
q = "Is it ready for production?"
a = "It is experimental. It is tested with live feeds from Norway and Belgium, the official examples and a fuzzer, but the interface can change in any release before 1.0. [See the status](@/docs/status.md)."
+++

<div class="tabs">
<input type="radio" name="lang" id="tab-python" checked>
<label for="tab-python">Python</label>
<input type="radio" name="lang" id="tab-rust">
<label for="tab-rust">Rust</label>
<div class="tab">

```python
import siri_transit

feed = siri_transit.read("example.xml")
for journey in feed.journeys():
    line, to = journey.line_ref, journey.destination_name[0]
    for call in journey.calls():
        if departure := call.departure:
            state = departure.source
            if journey.is_cancelled:
                state = "cancelled"
            print(f"{departure.time:%H:%M}", line, to, state)

for finding in feed.findings:
    print(finding)
```

</div>
<div class="tab">

```rust,no_run
use std::{fs::File, io::BufReader};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let file = BufReader::new(File::open("example.xml")?);
    let mut feed = siri_transit::read(file)?;
    for journey in feed.journeys() {
        let journey = journey?;
        for call in journey.calls() {
            if let Some(departure) = call.departure() {
                println!("{} {:?}", departure.time, departure.source);
            }
        }
    }
    for finding in feed.findings() {
        eprintln!("{finding}");
    }
    Ok(())
}
```

</div>
</div>
