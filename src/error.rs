use std::{fmt, io};

/// Why reading stopped.
///
/// A fault inside a record does not stop the reading; it becomes a [`Finding`](crate::Finding).
#[derive(Debug)]
#[non_exhaustive]
pub enum Error {
    /// The source failed.
    Io(io::Error),
    /// The document is not XML that this crate accepts: not well-formed, cut off, not UTF-8, or with a
    /// document type declaration.
    Xml {
        /// What is wrong.
        message: String,
        /// Offset in bytes.
        position: u64,
    },
    /// The document is XML, but its root is not `Siri`.
    NotSiri {
        /// Name of the root element.
        root: String,
    },
    /// A limit of [`Limits`] was exceeded.
    Limit {
        /// Name of the field in [`Limits`].
        limit: &'static str,
        /// Its value.
        value: usize,
        /// Offset in bytes.
        position: u64,
    },
}

/// Root elements of VDV 453/454, the German format that SIRI grew out of. A data hub may offer both.
const VDV_ROOTS: [&str; 10] = [
    "AboAnfrage",
    "AboAntwort",
    "ClientStatusAnfrage",
    "ClientStatusAntwort",
    "DatenAbrufenAnfrage",
    "DatenAbrufenAntwort",
    "DatenBereitAnfrage",
    "DatenBereitAntwort",
    "StatusAnfrage",
    "StatusAntwort",
];

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io(e) => write!(f, "the source failed: {e}"),
            Self::Xml { message, position } => {
                write!(f, "not acceptable XML at byte {position}: {}", message.escape_debug())
            }
            Self::NotSiri { root } => {
                write!(f, "not a SIRI document: the root element is {}, not Siri", root.escape_debug())?;
                if VDV_ROOTS.contains(&root.as_str()) {
                    f.write_str(" (this is VDV 453/454, a different format)")?;
                } else if root == "Envelope" {
                    f.write_str(" (this is SOAP, pass on what is in its body)")?;
                }
                Ok(())
            }
            Self::Limit { limit, value, position } => {
                write!(f, "limit exceeded at byte {position}: {limit} is {value}")
            }
        }
    }
}

impl std::error::Error for Error {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Io(e) => Some(e),
            _ => None,
        }
    }
}

/// What a document may cost. The length of a document is not limited; the size of one record is.
///
/// ```
/// use siri_transit::Limits;
///
/// let limits = Limits { record_bytes: 1 << 20, ..Limits::default() };
/// ```
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Limits {
    /// Bytes of one record, or of what comes before the first record. Default 16 MiB.
    pub record_bytes: usize,
    /// Elements in one record. Default 250,000.
    pub record_elements: usize,
    /// Nested elements. Default 64. A larger value needs a larger stack.
    pub depth: usize,
    /// Attributes and namespace declarations of one element. Default 64.
    pub attributes: usize,
    /// Findings kept in full; further ones are only counted. Default 100.
    pub findings: usize,
}

impl Default for Limits {
    fn default() -> Self {
        Self { record_bytes: 16 << 20, record_elements: 250_000, depth: 64, attributes: 64, findings: 100 }
    }
}
