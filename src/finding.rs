use std::fmt;

/// What kind of fault a [`Finding`] is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
#[non_exhaustive]
pub enum Kind {
    /// The text is not a value of the type of the element. The field is empty; the element is in `extra`.
    /// Only `True` and the like, which can mean one thing, are read all the same.
    InvalidValue,
    /// The code is not in the list of the standard. The field holds it as `Unlisted`.
    UnlistedCode,
    /// The standard has no such element here. It is in `extra`.
    UnknownElement,
    /// The element comes after one it should come before.
    OutOfOrder,
    /// The element may occur once and occurs again. The first is in the field, the others are in `extra`.
    Repeated,
    /// The standard requires an element that is not there.
    Missing,
    /// Text where only elements are allowed. It is not kept.
    StrayText,
    /// An attribute on a plain value that has no place for it. It is not kept.
    StrayAttribute,
    /// The document does not use the namespace of SIRI.
    NoNamespace,
    /// The producer says that it could not answer. The text is its error; records may be missing.
    ProducerError,
    /// Valid values that cannot be right: a departure before the arrival, a call before the one it follows,
    /// a period that ends before it begins, a location at 0/0. The fields hold them as they were sent.
    Implausible,
}

impl Kind {
    const ALL: [Self; 11] = [
        Self::InvalidValue,
        Self::UnlistedCode,
        Self::UnknownElement,
        Self::OutOfOrder,
        Self::Repeated,
        Self::Missing,
        Self::StrayText,
        Self::StrayAttribute,
        Self::NoNamespace,
        Self::ProducerError,
        Self::Implausible,
    ];

    /// The kind in words.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::InvalidValue => "invalid value",
            Self::UnlistedCode => "code not in the list",
            Self::UnknownElement => "unknown element",
            Self::OutOfOrder => "element out of order",
            Self::Repeated => "element repeated",
            Self::Missing => "element missing",
            Self::StrayText => "stray text",
            Self::StrayAttribute => "stray attribute",
            Self::NoNamespace => "no SIRI namespace",
            Self::ProducerError => "error reported by the producer",
            Self::Implausible => "implausible value",
        }
    }
}

impl fmt::Display for Kind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// Something wrong in a document that did not stop the reading.
///
/// Printed, it is one line, whatever the sender wrote.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct Finding {
    /// What is wrong.
    pub kind: Kind,
    /// The record: element name, number from 1, and its identifier when it has one.
    pub record: String,
    /// Path of the element below the record.
    pub path: String,
    /// What the standard expects, in words. Empty when the kind says it all.
    pub expected: &'static str,
    /// What was sent, cut after 200 bytes.
    pub text: String,
    /// Offset in the document, in bytes, just after the fault. For what is implausible, just after the call,
    /// period, location or journey.
    pub position: u64,
}

impl fmt::Display for Finding {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.record.escape_debug())?;
        if !self.path.is_empty() {
            write!(f, " {}", self.path.escape_debug())?;
        }
        write!(f, ": {}", self.kind)?;
        if !self.text.is_empty() {
            write!(f, " \"{}\"", self.text.escape_debug())?;
        }
        if !self.expected.is_empty() {
            write!(f, ", expected {}", self.expected)?;
        }
        write!(f, " (byte {})", self.position)
    }
}

/// The faults found so far: the first ones in full, all of them counted.
#[derive(Clone, Debug, Default)]
pub struct Findings {
    list: Vec<Finding>,
    counts: [u64; Kind::ALL.len()],
    max: usize,
}

const MAX_TEXT: usize = 200;

pub(crate) fn cut(text: &str) -> String {
    let mut end = text.len().min(MAX_TEXT);
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    text[..end].to_owned()
}

impl Findings {
    pub(crate) fn new(max: usize) -> Self {
        Self { max, ..Self::default() }
    }

    pub(crate) fn add(
        &mut self,
        kind: Kind,
        path: impl FnOnce() -> String,
        text: &str,
        expected: &'static str,
        position: u64,
    ) {
        self.counts[kind as usize] += 1;
        if self.list.len() < self.max {
            let path = cut(&path());
            self.list.push(Finding {
                kind,
                record: String::new(),
                path,
                expected,
                text: cut(text),
                position,
            });
        }
    }

    /// Findings kept in full.
    pub(crate) fn kept(&self) -> usize {
        self.list.len()
    }

    /// Names the record in the findings from `start` on.
    pub(crate) fn name(&mut self, start: usize, record: &str) {
        for finding in &mut self.list[start..] {
            finding.record = record.to_owned();
        }
    }

    /// The findings kept in full, in the order of the document.
    pub fn iter(&self) -> std::slice::Iter<'_, Finding> {
        self.list.iter()
    }

    /// The number of all findings, kept or not.
    pub fn total(&self) -> u64 {
        self.counts.iter().sum()
    }

    /// Whether nothing was found.
    pub fn is_empty(&self) -> bool {
        self.total() == 0
    }

    /// The number of findings of one kind, kept or not.
    pub fn count(&self, kind: Kind) -> u64 {
        self.counts[kind as usize]
    }

    /// Every kind that was found, with its number.
    pub fn counts(&self) -> impl Iterator<Item = (Kind, u64)> + '_ {
        Kind::ALL.into_iter().map(|k| (k, self.count(k))).filter(|(_, n)| *n > 0)
    }
}

impl<'a> IntoIterator for &'a Findings {
    type Item = &'a Finding;
    type IntoIter = std::slice::Iter<'a, Finding>;
    fn into_iter(self) -> Self::IntoIter {
        self.iter()
    }
}
