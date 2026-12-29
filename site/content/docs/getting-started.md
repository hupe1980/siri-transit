+++
title = "Getting started"
description = "Read your first SIRI file in Rust or Python: install, get a feed, print the departures, check for faults."
weight = 10

[extra]
seo_title = "Read a SIRI feed in Rust or Python"
+++

## Get a file

This small example is made up and has four departures:

```sh
curl -O https://hupe1980.github.io/siri-transit/example.xml
```

For real data, take the live timetable of Norway. Entur publishes it without a key and allows four requests a minute:

```sh
curl --compressed -o et.xml "https://api.entur.io/realtime/v1/rest/et?maxSize=1500"
```

`et` is the estimated timetable. `vm` gives vehicle positions and `sx` disruptions.

## Python

Needs Python 3.11 or newer.

```sh
pip install siri-transit
```

```python
import siri_transit

for journey in siri_transit.read("example.xml").journeys():
    for call in journey.calls():
        if call.departure:
            print(journey.line_ref, call.stop_point_ref, call.departure.time, call.departure.source)
```

## Rust

Needs Rust 1.86 or newer.

```sh
cargo add siri-transit
```

```rust,no_run
use std::{fs::File, io::BufReader};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut feed = siri_transit::read(BufReader::new(File::open("example.xml")?))?;
    for journey in feed.journeys() {
        for call in journey?.calls() {
            if let Some(departure) = call.departure() {
                let stop = call.stop_point_ref.as_deref().unwrap_or("?");
                println!("{stop} {} {:?}", departure.time, departure.source);
            }
        }
    }
    Ok(())
}
```

## Which time is it?

A call can have an actual, an expected and an aimed time. `departure` gives the first of them that is there, says
which one it is in `source`, and how late it is in `delay_seconds`. Without news from the producer the source is `aimed`
and the delay is empty.

A cancelled call still has times. Ask `is_cancelled` of the call and of the journey before you show one.

## Is the file good?

The Python package brings a command that says what is in a file and what is wrong with it:

```sh
siri-transit example.xml
```

```text
example.xml: SIRI 2.1, 4 journeys, 0 vehicles, 0 situations, 0 other elements, 0 findings
```

In a program, `check` does the same. [Findings](@/docs/findings.md) explains the result.

## Next

- [Recipes](@/docs/recipes.md): a departure board, cancelled journeys, current disruptions.
- [What is SIRI?](@/docs/what-is-siri.md): the terms, when the names of the fields are new to you.
