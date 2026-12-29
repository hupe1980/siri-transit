+++
title = "Limits and untrusted input"
description = "Read SIRI XML from strangers safely: limits for size, depth and count of each record, and which documents are refused."
weight = 70

[extra]
nav_title = "Untrusted input"
seo_title = "Limits: reading untrusted SIRI XML safely"
+++

A feed comes from somebody else. The length of a document is not limited, the size of one record is.

| Limit | Default | Counts |
|---|---|---|
| `record_bytes` | 16 MiB | bytes of one record, or of what comes before the first |
| `record_elements` | 250,000 | elements in one record |
| `depth` | 64 | nested elements |
| `attributes` | 64 | attributes and namespace declarations of one element |
| `findings` | 100 | findings kept in full; all are counted |

```rust
use siri_transit::{Error, Limits, check_with};

let limits = Limits { record_bytes: 1_000, ..Limits::default() };
let long = format!("<Siri xmlns='http://www.siri.org.uk/siri'><!--{}--></Siri>", "x".repeat(2_000));
assert!(matches!(check_with(long.as_bytes(), limits), Err(Error::Limit { limit: "record_bytes", .. })));
```

## How bytes are counted

A namespace is declared once and used by many elements, each with its own copy of the name. Every copy counts as bytes of
the record.

The byte limit is applied before the parser gets the bytes, so an endless text or tag stops there. With gzip in Python,
it counts the unpacked bytes.

## What is refused

Reading ends with an error for XML that is not well-formed, encodings other than UTF-8, document type declarations and
entities, and a document that stops too early. Findings and errors print on one line with control characters escaped, so
they are safe to log.

The library opens no connection and has no `unsafe` code of its own. Report a panic or unbounded memory [in private](https://github.com/hupe1980/siri-transit/security/advisories/new).
