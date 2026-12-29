+++
title = "Status and measurements"
description = "What siri-transit covers and what not, the live feeds and official examples it was tested with, and how fast it is."
weight = 90

[extra]
nav_title = "Status and speed"
+++

Experimental: before 1.0 the interface can change in any release.

## Covered

| | Rust | Python |
|---|---|---|
| Read ET, VM and SX of SIRI 2.0 to 2.3 with types | yes | yes |
| Read every other service as plain elements | yes | yes |
| Check names, order, presence and values, and some contradictions | yes | yes, also as a command |
| Write, filter and build | yes | no |

## Not covered

- Types for services other than ET, VM and SX. They are read as plain elements.
- Requests and subscriptions. Their messages can be read and written as elements, but no session is kept.
- Transport, SOAP and SIRI Lite in JSON.
- The rules of profiles such as EPIP-RT.
- [VDV 453 and 454](@/docs/siri-and-vdv.md).
- Encodings other than UTF-8.

## Tested with

- Live feeds of 29 December 2026: Entur in Norway (SIRI 2.0; ET, VM and SX) and GTFS.be in Belgium (2.1; 43 messages).
  Every record is read, and every fault that `xmllint` names against schema 2.3 is a finding at the same element. The
  only others are values that contradict each other, which a schema cannot see.
- The 80 official examples whose root is `Siri`. They come back from the writer with every element, attribute and text,
  and stay valid. The only findings are times that are stricter here than in the schema, and two examples whose calls run
  backwards; both are described under [findings](@/docs/findings.md).

Neither the feeds nor the official schemas are in the repository; a script fetches them.

## Measurements

The Entur timetable of 22 MB with 1,500 journeys and 37,842 calls, on one core of an Apple M4 Pro with other
programs running:

| What | Result |
|---|---|
| Read in Rust, all departures | 400 MB/s |
| Memory of the whole `check` process | 3.3 MB |
| Python, stop and departure of every call as `datetime` | about 80 ms, against 170 ms with `lxml` |

Repeat them in a copy of the repository. The first command fetches the schemas and feeds:

```sh
tools/reference.sh
cargo build --release --examples
cargo test --release --test budget -- --ignored --nocapture
python python/tests/bench.py reference/feeds/et.xml
```
