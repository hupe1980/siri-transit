+++
title = "Recipes"
description = "Short programs in Python and Rust: a departure board from SIRI ET, the cancelled journeys, and the disruptions that apply now."
weight = 25

[extra]
seo_title = "SIRI recipes: departure board, cancellations, disruptions"
+++

Each recipe is a whole program in Python, and a function in Rust. [Getting started](@/docs/getting-started.md) says where
to get a feed.

## The next departures of a stop

Records come in the order of the feed, so collect and sort. Many producers send references and no names; fall back to them.

```python
from datetime import datetime, timezone
import siri_transit

STOP = "NSR:Quay:571"
now = datetime.now(timezone.utc)

board = []
for journey in siri_transit.read("et.xml").journeys():
    line = str(journey.published_line_name[0]) if journey.published_line_name else journey.line_ref
    for call in journey.calls():
        if call.stop_point_ref == STOP and call.departure and call.departure.time >= now:
            cancelled = journey.is_cancelled or call.is_cancelled
            board.append((call.departure.time, line, "cancelled" if cancelled else call.departure.source))

for time, line, state in sorted(board, key=lambda row: row[0])[:10]:
    print(f"{time.astimezone():%H:%M}  {line}  {state}")
```

```rust
use std::{error::Error, io::BufRead, time::SystemTime};
use siri_transit::{Timestamp, read};

fn board(input: impl BufRead, stop: &str) -> Result<Vec<(Timestamp, String, bool)>, Box<dyn Error>> {
    let now = Timestamp::try_from(SystemTime::now())?;
    let mut board = Vec::new();
    for journey in read(input)?.journeys() {
        let journey = journey?;
        let name = journey.published_line_name.first().map(|name| &name.value);
        let line = name.or(journey.line_ref.as_ref()).cloned().unwrap_or_default();
        for call in journey.calls().filter(|call| call.stop_point_ref.as_deref() == Some(stop)) {
            if let Some(departure) = call.departure().filter(|departure| departure.time >= now) {
                let cancelled = journey.is_cancelled() || call.is_cancelled();
                board.push((departure.time, line.clone(), cancelled));
            }
        }
    }
    board.sort_by_key(|row| row.0);
    Ok(board)
}
```

## Cancelled journeys

A producer can cancel the journey, or every call of it. `is_cancelled` of the journey sees both. The second counts only
when the producer says that the calls are complete, because others may still be served.

```python
import siri_transit

for journey in siri_transit.read("et.xml").journeys():
    if journey.is_cancelled:
        print(journey.line_ref, journey.day, journey.id)
```

```rust
use siri_transit::{Error, read};

fn cancelled(xml: &[u8]) -> Result<Vec<String>, Error> {
    let mut found = Vec::new();
    for journey in read(xml)?.journeys() {
        let journey = journey?;
        if journey.is_cancelled() {
            found.push(format!("{} {}", journey.day().unwrap_or("?"), journey.id().unwrap_or("?")));
        }
    }
    Ok(found)
}
```

Keep `day` with `id`: many producers use the same reference every day. A journey can also run and leave out some stops;
ask `is_cancelled` of the call for those.

## Disruptions that apply now

A situation applies in its validity periods, unless the producer has closed it. Its texts come in one or more languages.

```python
from datetime import datetime, timezone
import siri_transit

now = datetime.now(timezone.utc)
for situation in siri_transit.read("sx.xml").situations():
    if situation.is_valid_at(now) and situation.progress != "closed":
        for text in situation.summary:
            print(situation.situation_number, text.lang, text.value)
```

```rust
use siri_transit::{Situation, SituationProgress, Timestamp};

fn applies(situation: &Situation, now: Timestamp) -> bool {
    situation.is_valid_at(now) && situation.progress != Some(SituationProgress::Closed)
}

fn summary<'a>(situation: &'a Situation, lang: &str) -> Option<&'a str> {
    let wanted = situation.summary.iter().find(|text| text.lang.as_deref() == Some(lang));
    wanted.or(situation.summary.first()).map(|text| text.value.as_str())
}
```

Producers that follow VDV 736 put the texts for passengers into `publishing_actions`; the [model](@/docs/model.md) lists
the fields.
