# siri-transit

Read, check and write SIRI (EN 15531), the European standard for live public transport data: when the bus really comes,
where it is, and what is disrupted. For Rust and Python.

> Experimental: before 1.0, the interface can change in any release.

- **One record at a time.** A 22 MB timetable is read at 400 MB/s; checking it takes 3.3 MB of memory.
- **Nothing lost.** What has no typed field stays with its record and is written back.
- **Nothing invented.** A value that cannot be read is empty, and a finding says where it was and what was sent.
- **Safe with strangers.** Limits on size, depth and count; no document types; fuzzed; no `unsafe`.

**[Documentation](https://hupe1980.github.io/siri-transit/)** · [What is SIRI?](https://hupe1980.github.io/siri-transit/docs/what-is-siri/) · [API](https://docs.rs/siri-transit) · [Changelog](https://github.com/hupe1980/siri-transit/blob/main/CHANGELOG.md)

## Rust

```sh
cargo add siri-transit
```

```rust,no_run
use std::{fs::File, io::BufReader};

let mut feed = siri_transit::read(BufReader::new(File::open("et.xml")?))?;
for journey in feed.journeys() {
    for call in journey?.calls() {
        if let Some(departure) = call.departure() {
            let stop = call.stop_point_ref.as_deref().unwrap_or("?");
            println!("{stop} {} {}", departure.time, departure.source.as_str());
        }
    }
}
for finding in feed.findings() {
    eprintln!("{finding}");
}
# Ok::<(), Box<dyn std::error::Error>>(())
```

`vehicles()` and `situations()` do the same for vehicle positions and disruptions. `check()` counts and reports, and
`Writer` writes records back.

## Python

```sh
pip install siri-transit
```

```python
import siri_transit

feed = siri_transit.read("et.xml")  # a path, bytes or a binary file, plain or gzip
for journey in feed.journeys():
    for call in journey.calls():
        if call.departure:
            print(call.stop_point_ref, call.departure.time, call.departure.source)
for finding in feed.findings:
    print(finding)
```

On the command line, `siri-transit FILE` prints what is in a file and what is wrong with it.

The [recipes](https://hupe1980.github.io/siri-transit/docs/recipes/) show a departure board, cancelled journeys and
current disruptions in both languages.

## What it covers

| SIRI 2.0 to 2.3 | Rust | Python |
|---|---|---|
| Estimated timetable (ET), vehicle monitoring (VM), situation exchange (SX, with VDV 736) | read, check, write | read, check |
| Other services | read and write as plain elements | read as plain elements |

VDV 453/454 and GTFS Realtime are other formats and are not read;
[how they compare](https://hupe1980.github.io/siri-transit/docs/siri-and-vdv/). There is no transport and no subscription.

An independent project, not affiliated with CEN, the VDV or the SIRI maintainers.

Dual-licensed under MIT or Apache-2.0.
