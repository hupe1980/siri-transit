#![doc = include_str!("../README.md")]
#![forbid(unsafe_code)]

mod codes;
mod element;
mod error;
mod feed;
mod finding;
pub mod model;
mod order;
mod plausible;
mod value;
mod write;
mod xml;

pub use codes::*;
pub use element::{Attribute, Element, Extra, Node};
pub use error::{Error, Limits};
pub use feed::{Feed, Level, Record, Summary, check, check_with, read, read_with};
pub use finding::{Finding, Findings, Kind};
pub use model::{Call, CallTime, Delivery, Frame, Header, Journey, Situation, TimeSource, Vehicle};
pub use value::{Duration, InvalidTimestamp, Text, Timestamp};
pub use write::Writer;

/// The examples of the site run as tests.
#[cfg(doctest)]
mod site {
    #[doc = include_str!("../site/content/_index.md")]
    mod home {}
    #[doc = include_str!("../site/content/docs/getting-started.md")]
    mod getting_started {}
    #[doc = include_str!("../site/content/docs/siri-and-vdv.md")]
    mod siri_and_vdv {}
    #[doc = include_str!("../site/content/docs/reading.md")]
    mod reading {}
    #[doc = include_str!("../site/content/docs/recipes.md")]
    mod recipes {}
    #[doc = include_str!("../site/content/docs/findings.md")]
    mod findings {}
    #[doc = include_str!("../site/content/docs/writing.md")]
    mod writing {}
    #[doc = include_str!("../site/content/docs/limits.md")]
    mod limits {}
}
