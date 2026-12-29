# siri-transit

SIRI (EN 15531) for Rust and Python.

> Experimental: pre-1.0, the API can change.

SIRI, the Service Interface for Real-time Information, is the European standard (EN 15531) for
live public transport data: when the bus really comes, where it is, and what is disrupted.
Control centres, displays and travel information services exchange it as XML.

The goal:

- Estimated timetables, stop monitoring, vehicle positions and disruptions as typed messages.
- Request and response, and publish and subscribe, as state machines without I/O.
- Checks that name the element at fault, and limits on what a stranger can send.

This release reserves the name; it holds none of this yet.

An independent project, not affiliated with CEN or the SIRI maintainers.

Dual-licensed under MIT or Apache-2.0.
