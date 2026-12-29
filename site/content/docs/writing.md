+++
title = "Writing"
description = "Write SIRI XML in Rust: forward a part of a feed or build a delivery, with elements in the order of the standard."
weight = 50

[extra]
seo_title = "Write and filter SIRI XML in Rust"
+++

Writing is in Rust only.

The writer takes the header, then record after record. Elements come out in the order of the standard, whatever the order
in which you set the fields. What was in `extra` goes back to its place.

## Forward a part of a feed

```rust
use siri_transit::{Record, Writer, read};

fn without_cancelled(xml: &[u8]) -> Result<Vec<u8>, Box<dyn std::error::Error>> {
    let feed = read(xml)?;
    let mut writer = Writer::new(Vec::new(), feed.header())?;
    for record in feed {
        let record = record?;
        if !matches!(&record, Record::Journey(j) if j.is_cancelled()) {
            writer.write(&record)?;
        }
    }
    Ok(writer.finish()?)
}
```

## Build a delivery

```rust
use siri_transit::{Call, Delivery, Frame, Header, Journey, Timestamp, Writer, check};

let now: Timestamp = "2026-12-29T08:00:00+01:00".parse().unwrap();
let journey = Journey {
    line_ref: Some("18".into()),
    direction_ref: Some("1".into()),
    dated_vehicle_journey_ref: Some("4711".into()),
    estimated_calls: vec![Call {
        stop_point_ref: Some("de:05315:11111".into()),
        aimed_departure_time: Some(now),
        ..Call::default()
    }],
    ..Journey::default()
};

let mut writer = Writer::new(Vec::new(), &Header::new("2.1", now)).unwrap();
writer.write(&Delivery::estimated_timetable(now).into()).unwrap();
writer.write(&Frame::journeys(now).into()).unwrap();
writer.write(&journey.into()).unwrap();
let xml = writer.finish().unwrap();

// The writer does not judge. The check does.
assert!(check(&xml[..]).unwrap().findings.is_empty());
```

Vehicles follow `Delivery::vehicle_monitoring` directly. Situations need `Delivery::situation_exchange` and
`Frame::situations`.

## What it refuses and what it changes

The writer adds nothing of its own: no version, no time, no default. It refuses:

- names, characters and repeated attributes that cannot stand in XML,
- a record whose delivery or frame was not written before it.

A refused record leaves nothing in the document. You can skip it and write the next one.

Not kept: prefixes (except the one in the value of `xsi:type`), comments, blank text between elements, `xsi:type` on plain
values, and the spelling of numbers and of `true` and `false`.
