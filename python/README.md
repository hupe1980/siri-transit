# siri-transit

Read and check SIRI (EN 15531), the European standard for live public transport data: when the bus really comes, where
it is, and what is disrupted.

> Experimental: before 1.0, the interface can change in any release.

- **One record at a time.** The stops and times of a 22 MB timetable take about 80 ms, half of what `lxml` needs.
- **Nothing lost.** What has no typed field stays with its record.
- **Nothing invented.** A value that cannot be read is empty, and a finding says where it was and what was sent.
- **Safe with strangers.** Limits on size, depth and count; no document types; fuzzed; no `unsafe`.

**[Documentation](https://hupe1980.github.io/siri-transit/)** · [What is SIRI?](https://hupe1980.github.io/siri-transit/docs/what-is-siri/) · [Changelog](https://github.com/hupe1980/siri-transit/blob/main/CHANGELOG.md)

```sh
pip install siri-transit
```

Python 3.11 or newer, no other dependencies, with type information.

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

`vehicles()` and `situations()` do the same for vehicle positions and disruptions. The [recipes](https://hupe1980.github.io/siri-transit/docs/recipes/)
show a departure board, cancelled journeys and current disruptions.

On the command line, `siri-transit FILE` prints what is in a file and what is wrong with it.

## What it covers

Estimated timetables (ET), vehicle monitoring (VM) and situation exchange (SX, with VDV 736) of SIRI 2.0 to 2.3 have
types. Other services are read as plain elements. Writing is only in the
[Rust crate](https://crates.io/crates/siri-transit).

VDV 453/454 and GTFS Realtime are other formats and are not read;
[how they compare](https://hupe1980.github.io/siri-transit/docs/siri-and-vdv/). There is no transport and no subscription.

An independent project, not affiliated with CEN, the VDV or the SIRI maintainers.

Dual-licensed under MIT or Apache-2.0.
