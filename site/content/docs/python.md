+++
title = "Python"
description = "Read and check SIRI XML in Python from paths, bytes and files, plain or gzip, and turn records into tables or JSON."
weight = 60

[extra]
seo_title = "Read SIRI in Python"
+++

```sh
pip install siri-transit
```

Python 3.11 or newer. There is nothing else to install, and type information is included.

## Read

`read` takes a path, bytes or a binary file. Gzip is recognised and unpacked while it is read.

```python
import siri_transit

for journey in siri_transit.read("et.xml").journeys():
    if journey.is_cancelled:
        continue
    for call in journey.calls():
        if call.departure and (call.departure.delay_seconds or 0) > 300:
            print(journey.line_ref, call.stop_point_ref, call.departure.delay_seconds)
```

From the network, without a file:

```python,no_run
import urllib.request
import siri_transit

with urllib.request.urlopen("https://api.entur.io/realtime/v1/rest/vm") as response:
    for vehicle in siri_transit.read(response).vehicles():
        journey = vehicle.monitored_vehicle_journey
        print(journey.vehicle_ref, journey.vehicle_location)
```

Times are `datetime` with the offset that was sent, codes are `str`. Python keeps microseconds; more digits are
cut. Names are the same as in Rust; `id`, `day`, `is_cancelled`, `arrival`, `departure` and `reason` are attributes.

## Into a table

```python
import siri_transit

rows = [
    {"line": journey.line_ref, "stop": call.stop_point_ref, "time": call.departure.time}
    for journey in siri_transit.read("et.xml").journeys()
    for call in journey.calls()
    if call.departure
]
```

`pandas.DataFrame(rows)` or `polars.DataFrame(rows)` does the rest.

## Into JSON

`to_dict` gives a record with everything in it as `dict`, `list` and plain values. Only the times need a word:

```python
import json
import siri_transit

for journey in siri_transit.read("et.xml").journeys():
    print(json.dumps(journey.to_dict(), default=str))
```

## Check

```python
import siri_transit

summary = siri_transit.check("et.xml")
print(summary.journeys, summary.findings.total, summary.findings.counts)
for finding in summary.findings:
    print(finding.record, finding.path, finding.text)
```

`findings` is a sequence of the first 100; `total` and `counts` count all. The command `siri-transit et.xml` prints the
same, and says when the producer has more data to ask for.

## Errors and limits

A document that cannot be read, also a damaged gzip file, raises `SiriError`, a `ValueError`. What your file object
raises comes through as it is. The [limits](@/docs/limits.md) are keyword arguments: `siri_transit.read(source, record_bytes=1_000_000)`.

## Good to know

`journey.calls()` and fields with a list give a new list each time; keep it in a variable when you need it twice. Records
with the same content are equal. They cannot be pickled: with `multiprocessing`, give each process a file, not records.

Python reads and checks. To build or write records, use [Rust](@/docs/writing.md).
