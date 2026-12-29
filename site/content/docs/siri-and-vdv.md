+++
title = "SIRI, VDV and GTFS Realtime"
description = "How SIRI, VDV 453/454, VDV 736 and GTFS Realtime differ, how to tell which one you have, and which of them this library reads."
weight = 20

[extra]
seo_title = "SIRI vs GTFS Realtime vs VDV 453/454"
+++

Three families of formats carry live public transport data in Europe. This library reads the first.

| | SIRI | VDV 453 and 454 | GTFS Realtime |
|---|---|---|---|
| Origin | European standard EN 15531 | German transport association VDV | Google, transit agencies and developers |
| Made for | exchange between systems of operators, and open data | control centres in German-speaking countries | journey planners and apps |
| Form | XML | XML | Protocol Buffers |
| Belongs to | NeTEx, Transmodel | VDV 452 and others | GTFS |
| This library | reads it | refuses it and says so | is not made for it |

## Which one do I have?

Look at the root element of the file.

| Root element | Format | This library |
|---|---|---|
| `Siri` | SIRI, and with it VDV 736 | reads it |
| `DatenAbrufenAntwort` and other German names | VDV 453 or 454 | refuses it and says so |
| none, the file is binary | GTFS Realtime | is not made for it |

## GTFS Realtime

The three main contents have a counterpart, but no exact one:

| GTFS Realtime | SIRI |
|---|---|
| Trip updates | ET, estimated timetable |
| Vehicle positions | VM, vehicle monitoring |
| Alerts | SX, situation exchange |

SIRI says more: aimed, expected and actual times side by side, texts for each medium, the state of a disruption. GTFS
Realtime is smaller and simpler, and its identifiers point into a GTFS timetable. To convert, you need the timetable that
the identifiers belong to.

## VDV 736: it is SIRI

VDV-Schrift 736-2 describes how German-speaking countries exchange disruptions. It is SIRI SX 2.1 with rules on top, so
it is read like any other SX. One rule changes where you find the text: it is not in `summary` and `description`, but in
the publishing actions, made for a place, a point of the trip and a length.

```rust
use siri_transit::Situation;

/// Every text for passengers, wherever the producer puts it.
fn texts(situation: &Situation) -> Vec<&str> {
    let plain = situation.summary.iter().chain(&situation.description);
    let actions = situation.publishing_actions.iter().flat_map(|a| &a.publishing_action);
    let made = actions
        .flat_map(|a| &a.passenger_information_action)
        .flat_map(|a| &a.textual_content)
        .flat_map(|t| &t.summary_content);
    plain.chain(made).map(|t| t.value.as_str()).collect()
}
```

## VDV 453 and 454: they are not

VDV 453 and 454 are the older German interface between control centres. SIRI grew out of an earlier version of them, and
they are still widely used. The ideas are the same, the documents are not: German element names, no namespace, other
structures. This library does not read them. If your data hub offers both, ask for SIRI; VDV 453 itself says to look at
SIRI first when a need goes beyond what it covers.

The services correspond like this, by the tables in the two documents (version 3.1.0):

| VDV | SIRI |
|---|---|
| AUS (454), live timetable | ET, estimated timetable |
| REF-AUS (454), planned timetable of the day | PT, production timetable |
| VIS (453), visualisation | VM, vehicle monitoring |
| DFI and REF-DFI (453), stop displays | SM and ST, stop monitoring and stop timetable |
| ANS and REF-ANS (453), connections | CM and CT, connection monitoring and timetable |
| AND (453), general messages | GM, general messages |

If you convert between them, mind three things:

- **Times without an offset** are UTC in VDV 453 and 454. In SIRI nothing says so, and this library reports them.
- **Updates.** A journey without `Komplettfahrt` set to `true` holds only the stops that changed. In SIRI this is
  `IsCompleteStopSequence`, and when it is missing it means `false`.
- **Expected times.** The table in VDV 454 pairs `IstAbfahrtPrognose`, the forecast, with `AimedDepartureTime`; the one in
  VDV 453 pairs it with `ExpectedDepartureTime`. A forecast is an expected time.
