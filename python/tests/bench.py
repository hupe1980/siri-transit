"""Stop and times of every call of a feed: this package against lxml. `python bench.py FILE`."""

import sys
import time
from datetime import datetime

import siri_transit
from lxml import etree

NS = "{http://www.siri.org.uk/siri}"
TIMES = [f"{NS}{kind}DepartureTime" for kind in ("Actual", "Expected", "Aimed")]


def with_siri_transit(path):
    return [
        (call.stop_point_ref, call.departure and call.departure.time)
        for journey in siri_transit.read(path).journeys()
        for call in journey.calls()
    ]


def with_lxml(path):
    calls = []
    for call in etree.parse(path).iter(f"{NS}RecordedCall", f"{NS}EstimatedCall"):
        text = next((t for t in map(call.findtext, TIMES) if t), None)
        calls.append((call.findtext(f"{NS}StopPointRef"), text and datetime.fromisoformat(text)))
    return calls


def best(function, path, rounds=15):
    times = []
    for _ in range(rounds):
        start = time.perf_counter()
        result = function(path)
        times.append(time.perf_counter() - start)
    return min(times) * 1000, result


ours, a = best(with_siri_transit, sys.argv[1])
theirs, b = best(with_lxml, sys.argv[1])
assert sorted(map(str, a)) == sorted(map(str, b)), "the results differ"
print(f"{len(a)} calls: siri-transit {ours:.0f} ms, lxml {theirs:.0f} ms")
