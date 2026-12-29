+++
title = "Findings"
description = "Check a SIRI file: every fault with its record, path and the text that was sent, contradicting times, and errors of the producer."
weight = 40

[extra]
seo_title = "Validate SIRI feeds: findings"
+++

Real feeds break the standard, and one bad value should not cost you the other 1,499 journeys. So the reader goes on, and
says what it found.

```rust
let xml = r#"<Siri xmlns="http://www.siri.org.uk/siri"><ServiceDelivery>
  <ResponseTimestamp>2026-12-29T08:00:00</ResponseTimestamp></ServiceDelivery></Siri>"#;

let summary = siri_transit::check(xml.as_bytes()).unwrap();
let first = summary.findings.iter().next().unwrap().to_string();
assert!(first.starts_with(r#"Siri ResponseTimestamp: invalid value "2026-12-29T08:00:00", expected a date and time"#));
```

## Kinds

| Kind | What happens to the content |
|---|---|
| invalid value | the field is empty, the element is in `extra` |
| code not in the list | the field holds the code as `Unlisted` |
| unknown element | it is in `extra`; beside the message, it is a `Record::Other` |
| element out of order | it is read as usual |
| element repeated | the first is in the field, the others in `extra` |
| element missing | there is none; also when none of a required choice is there |
| stray text, stray attribute | it is not kept; the finding has its text or name |
| no SIRI namespace | the document is read as if it had one |
| implausible value | the fields hold what was sent |
| error reported by the producer | the finding has the text of its error; records may be missing |

A boolean in another case, such as `True`, is an invalid value too, but its meaning is clear, so the field holds it. If it
were dropped, a cancelled journey would look as if it ran.

The first 100 findings are kept in full, and all are counted by kind. Change the number with
[`Limits`](@/docs/limits.md).

## When values contradict each other

Some values are valid each and cannot be right together. They are reported as implausible:

- a departure before the arrival at the same stop,
- a call before the one it follows, by its time or its `Order`,
- a period that ends before it begins,
- a location at exactly 0/0, which a receiver without a fix sends.

Aimed, expected and actual times are each compared among themselves, cancelled calls are passed over, and no rule looks at
the clock.

## When the producer could not answer

A delivery can hold an error in place of data. A loop over `journeys()` is then just empty, so look at the findings
before you take that for "no journeys":

```rust
use siri_transit::{Kind, read};

let xml = r#"<Siri xmlns="http://www.siri.org.uk/siri"><ServiceDelivery>
  <ResponseTimestamp>2026-12-29T08:00:00Z</ResponseTimestamp><EstimatedTimetableDelivery>
  <ResponseTimestamp>2026-12-29T08:00:00Z</ResponseTimestamp><Status>false</Status>
  <ErrorCondition><AccessNotAllowedError><ErrorText>key expired</ErrorText></AccessNotAllowedError></ErrorCondition>
  </EstimatedTimetableDelivery></ServiceDelivery></Siri>"#;

let mut feed = read(xml.as_bytes()).unwrap();
assert_eq!(feed.journeys().count(), 0);
let refused = feed.findings().iter().find(|f| f.kind == Kind::ProducerError).unwrap();
assert_eq!(refused.text, "AccessNotAllowedError key expired");
```

## On the command line

The Python package brings a command:

```sh
siri-transit et.xml
```

Its exit status is 0 without findings, 1 with findings and 2 when the file cannot be read.

## What it does not check

It checks names, order, presence and values of what has a type, and the contradictions above. It does not look into other elements, and it does not
know the rules of a profile such as EPIP-RT or VDV 736. Of a location with only one coordinate it says nothing.

## Stricter than the schema

Some times are valid by the schema and findings here:

- a time without an offset, because nobody can say which instant it is,
- a year beyond 9999 and the hour 24,
- more than nine digits below the second.
