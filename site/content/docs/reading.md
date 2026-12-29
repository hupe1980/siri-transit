+++
title = "Reading"
description = "Records one at a time: deliveries, journeys, vehicles, situations, and everything without a type."
weight = 30

[extra]
seo_title = "Read SIRI ET, VM and SX in Rust"
+++

The examples are in Rust. [Python](@/docs/python.md) has the same records and names.

`read` takes any `BufRead`: a file, a socket, a decompressor, a byte slice. It reads the header at once and each record
when you ask for it.

## One kind of record

`journeys()`, `vehicles()` and `situations()` pass over everything else.

```rust
let xml = r#"<Siri xmlns="http://www.siri.org.uk/siri" version="2.1"><ServiceDelivery>
  <ResponseTimestamp>2026-12-29T08:00:00+01:00</ResponseTimestamp><VehicleMonitoringDelivery>
  <ResponseTimestamp>2026-12-29T08:00:00+01:00</ResponseTimestamp><VehicleActivity>
    <RecordedAtTime>2026-12-29T07:59:58+01:00</RecordedAtTime><ValidUntilTime>2026-12-29T08:05:00+01:00</ValidUntilTime>
    <MonitoredVehicleJourney><LineRef>18</LineRef><VehicleLocation><Longitude>6.96</Longitude>
    <Latitude>50.94</Latitude></VehicleLocation></MonitoredVehicleJourney>
  </VehicleActivity></VehicleMonitoringDelivery></ServiceDelivery></Siri>"#;

let mut feed = siri_transit::read(xml.as_bytes()).unwrap();
let vehicle = feed.vehicles().next().unwrap().unwrap();
let journey = vehicle.monitored_vehicle_journey.unwrap();
assert_eq!(journey.line_ref.as_deref(), Some("18"));
assert_eq!(journey.vehicle_location.unwrap().latitude, Some(50.94));
```

## All records

```rust
use siri_transit::{Error, Record, read};

fn show(xml: &[u8]) -> Result<(), Error> {
    let feed = read(xml)?;
    println!("SIRI {:?} from {:?}", feed.header().version, feed.header().producer_ref);
    for record in feed {
        match record? {
            Record::Delivery(d) => println!("{} of {:?}", d.name, d.response_timestamp),
            Record::Journey(j) => println!("journey {:?}", j.id()),
            Record::Vehicle(v) => println!("vehicle at {:?}", v.recorded_at_time),
            Record::Situation(s) => println!("situation {:?}", s.situation_number),
            Record::Other(level, element) => println!("{level:?}: {}", element.name),
            _ => {}
        }
    }
    Ok(())
}
```

Records of services without types, such as stop monitoring, arrive as `Record::Other` with everything in them.

## Fields

A field has the name of its element in snake case, so the documentation of the standard applies. Every single value is an
`Option`. `None` says that the element is not there, or could not be read; then there is a [finding](@/docs/findings.md).
What has no field is in `extra` of its parent, with names, attributes and text.

An element without content, such as `<Monitored/>`, has the value that the schema gives it. An element that is not there
stays `None`: the library does not guess what the producer meant by leaving it out.

## Parts and updates

- An empty answer is not always good news: the producer may have refused. The [findings](@/docs/findings.md) say so.
- When `header().more_data` is `true`, another message follows. The data are complete only after one without it.
- Unless `is_complete_stop_sequence` is `true`, a stop you know from an earlier message and miss here is unchanged, not
  gone. This library reads messages; it does not keep the state of journeys.

## Time

A `Timestamp` keeps the offset that was sent. Two are equal when they are the same instant. It converts from
and to `SystemTime`, as `chrono`, `jiff` and `time` do. The text is RFC 3339 and keeps the offset.

`delay_seconds` of an arrival or departure is empty when the producer gives nothing but the aimed time. That means "no
news", not "on time".
