# Changelog

## 0.1.0 (2026-12-29)

- `read`: the records of a SIRI document one at a time, with types for estimated timetables, vehicle monitoring and
  situation exchange of SIRI 2.0 to 2.3. Everything else is kept as elements.
- Helpers for the usual questions: `departure`, `arrival`, `is_cancelled`, `id`, `day`, `reason` and `is_valid_at`.
- `check`: what is in a document and what is wrong with it: faults against the standard, values that contradict each
  other, and errors that the producer reports.
- `Writer`: writes records in the order of the standard, with everything that was read.
- `Limits` on the size, depth and count of what a document may hold.
- Python: `read` and `check` with the same names, for plain and gzip sources, `to_dict` for every record, and the
  command `siri-transit`.
- A VDV 453/454 document is refused with an error that says what it is.
- Needs Rust 1.86 or Python 3.11.

## 0.0.1 (2026-12-29)

- The name, reserved on crates.io and PyPI, without functions.
