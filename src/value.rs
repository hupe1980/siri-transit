use std::{
    fmt,
    str::FromStr,
    time::{Duration as StdDuration, SystemTime},
};

use crate::element::Attribute;

/// A plain value of an element.
pub(crate) trait Value: Sized {
    /// What the standard expects, in words.
    const EXPECTED: &'static str;
    /// Reads the text of the element `name`.
    fn parse(text: &str, name: &str) -> Option<Self>;
    /// Reads a text that is not valid but can only mean one thing. It is reported all the same.
    fn evident(_text: &str) -> Option<Self> {
        None
    }
    /// Takes an attribute, or leaves it.
    fn attribute(&mut self, _attribute: &Attribute) -> bool {
        false
    }
    /// Whether a code is in its list.
    fn listed(&self) -> bool {
        true
    }
    fn attributes(&self) -> Vec<Attribute> {
        Vec::new()
    }
    /// Appends the text.
    fn text(&self, out: &mut String);
}

fn display(value: &impl fmt::Display, out: &mut String) {
    use fmt::Write;
    write!(out, "{value}").expect("writing to a String");
}

/// White space of XML.
pub(crate) fn blank(c: char) -> bool {
    matches!(c, ' ' | '\t' | '\n' | '\r')
}

impl Value for String {
    const EXPECTED: &'static str = "text";
    fn parse(text: &str, _: &str) -> Option<Self> {
        Some(text.to_owned())
    }
    fn text(&self, out: &mut String) {
        out.push_str(self);
    }
}

impl Value for bool {
    const EXPECTED: &'static str = "true or false";
    fn parse(text: &str, _: &str) -> Option<Self> {
        match text.trim_matches(blank) {
            "true" | "1" => Some(true),
            "false" | "0" => Some(false),
            _ => None,
        }
    }
    /// `True`, as some languages print it. Dropping it would make a cancelled journey run.
    fn evident(text: &str) -> Option<Self> {
        text.trim_matches(blank).to_ascii_lowercase().parse().ok()
    }
    fn text(&self, out: &mut String) {
        display(self, out);
    }
}

impl Value for u32 {
    const EXPECTED: &'static str =
        "a whole number from 0 to 4294967295, or from 1 where the standard says so";
    fn parse(text: &str, name: &str) -> Option<Self> {
        let n = text.trim_matches(blank).parse().ok()?;
        let positive =
            matches!(name, "Order" | "VisitNumber") || name.ends_with("Priority") && name != "Priority";
        (n > 0 || !positive).then_some(n)
    }
    fn text(&self, out: &mut String) {
        display(self, out);
    }
}

/// The schema sets no bound for the version of a situation; some producers use the time.
impl Value for u64 {
    const EXPECTED: &'static str = "a whole number from 0 to 18446744073709551615";
    fn parse(text: &str, _: &str) -> Option<Self> {
        text.trim_matches(blank).parse().ok()
    }
    fn text(&self, out: &mut String) {
        display(self, out);
    }
}

impl Value for f64 {
    const EXPECTED: &'static str = "a decimal number in the range of the element";
    fn parse(text: &str, name: &str) -> Option<Self> {
        let text = text.trim_matches(blank);
        // A decimal number has digits, a sign and a point; Rust would also take "inf" and "1e5". Of all fields
        // only the bearing is a float in the schema, which allows an exponent.
        let exponent = |b| matches!(b, b'e' | b'E') && name == "Bearing";
        if !text.bytes().all(|b| b.is_ascii_digit() || matches!(b, b'.' | b'-' | b'+') || exponent(b)) {
            return None;
        }
        let n: f64 = text.parse().ok()?;
        let max = match name {
            "Longitude" => 180.0,
            "Latitude" => 90.0,
            _ => f64::MAX,
        };
        (n.abs() <= max).then_some(n)
    }
    fn text(&self, out: &mut String) {
        display(self, out);
    }
}

/// A text for passengers, with its language.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Text {
    /// The text.
    pub value: String,
    /// Its language, from `xml:lang`.
    pub lang: Option<String>,
    /// Whether the text replaces one made from the codes, from `overridden` in situations.
    pub overridden: Option<bool>,
}

impl From<&str> for Text {
    fn from(value: &str) -> Self {
        Self { value: value.to_owned(), ..Self::default() }
    }
}

impl fmt::Display for Text {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.pad(&self.value)
    }
}

pub(crate) const XML_NAMESPACE: &str = "http://www.w3.org/XML/1998/namespace";
/// Namespace of declarations, when one is kept as an attribute.
pub(crate) const XMLNS_NAMESPACE: &str = "http://www.w3.org/2000/xmlns/";

impl Value for Text {
    const EXPECTED: &'static str = "a text of at least one character";
    fn parse(text: &str, _: &str) -> Option<Self> {
        (!text.is_empty()).then(|| text.into())
    }
    fn attribute(&mut self, a: &Attribute) -> bool {
        match (a.namespace.as_deref(), a.name.as_str()) {
            (Some(XML_NAMESPACE), "lang") => self.lang = Some(a.value.clone()),
            (None, "overridden") => match bool::parse(&a.value, "") {
                Some(value) => self.overridden = Some(value),
                None => return false,
            },
            _ => return false,
        }
        true
    }
    fn attributes(&self) -> Vec<Attribute> {
        let lang = self.lang.iter().map(|value| Attribute {
            name: "lang".into(),
            namespace: Some(XML_NAMESPACE.into()),
            value: value.clone(),
        });
        let overridden = self.overridden.iter().map(|value| Attribute {
            name: "overridden".into(),
            namespace: None,
            value: value.to_string(),
        });
        lang.chain(overridden).collect()
    }
    fn text(&self, out: &mut String) {
        out.push_str(&self.value);
    }
}

/// A point in time with the offset from UTC that the sender used.
///
/// It is written as it was read, down to the digits of the second. Two times are equal when they are the
/// same instant, whatever their offsets. `chrono`, `jiff` and `time` convert from and to [`SystemTime`], and
/// so does this type; the text, which is RFC 3339, also keeps the offset.
///
/// ```
/// use siri_transit::Timestamp;
///
/// let a: Timestamp = "2026-12-29T08:26:04+01:00".parse()?;
/// let b: Timestamp = "2026-12-29T07:26:04Z".parse()?;
/// assert_eq!(a, b);
/// assert_eq!(a.to_string(), "2026-12-29T08:26:04+01:00");
/// assert_eq!(b.seconds_since(a), 0);
///
/// let now = Timestamp::try_from(std::time::SystemTime::now())?;
/// assert!(now > "2020-01-01T00:00:00Z".parse()?);
/// # Ok::<(), siri_transit::InvalidTimestamp>(())
/// ```
#[derive(Clone, Copy, Debug)]
pub struct Timestamp {
    seconds: i64,
    nanos: u32,
    offset: i16,
    digits: u8,
    zulu: bool,
}

/// The text is not a date and time with an offset.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct InvalidTimestamp;

impl fmt::Display for InvalidTimestamp {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("not a date and time with an offset")
    }
}
impl std::error::Error for InvalidTimestamp {}

fn digits(text: &[u8]) -> Option<i64> {
    text.iter().try_fold(0, |n, b| b.is_ascii_digit().then(|| n * 10 + i64::from(b - b'0')))
}

/// Days since 1970-01-01, after Howard Hinnant's `days_from_civil`.
fn days(year: i64, month: i64, day: i64) -> i64 {
    let year = if month <= 2 { year - 1 } else { year };
    let era = year.div_euclid(400);
    let of_era = year.rem_euclid(400);
    let of_year = (153 * ((month + 9) % 12) + 2) / 5 + day - 1;
    era * 146_097 + of_era * 365 + of_era / 4 - of_era / 100 + of_year - 719_468
}

fn date(days: i64) -> (i64, i64, i64) {
    let z = days + 719_468;
    let of_era = z.rem_euclid(146_097);
    let year = (of_era - of_era / 1460 + of_era / 36_524 - of_era / 146_096) / 365;
    let of_year = of_era - (365 * year + year / 4 - year / 100);
    let m = (5 * of_year + 2) / 153;
    let month = if m < 10 { m + 3 } else { m - 9 };
    let year = year + z.div_euclid(146_097) * 400 + i64::from(month <= 2);
    (year, month, of_year - (153 * m + 2) / 5 + 1)
}

impl FromStr for Timestamp {
    type Err = InvalidTimestamp;
    fn from_str(text: &str) -> Result<Self, InvalidTimestamp> {
        Self::read(text.trim_matches(blank).as_bytes()).ok_or(InvalidTimestamp)
    }
}

impl Timestamp {
    fn read(b: &[u8]) -> Option<Self> {
        if b.len() < 20 || b[4] != b'-' || b[7] != b'-' || b[10] != b'T' || b[13] != b':' || b[16] != b':' {
            return None;
        }
        let (year, month, day) = (digits(&b[..4])?, digits(&b[5..7])?, digits(&b[8..10])?);
        let (hour, minute, second) = (digits(&b[11..13])?, digits(&b[14..16])?, digits(&b[17..19])?);
        if year == 0 {
            return None;
        }
        let start = days(year, month, day);
        let clock = (0..24).contains(&hour) && minute < 60 && second < 60;
        if !(1..=12).contains(&month) || !clock || date(start) != (year, month, day) {
            return None;
        }
        let mut rest = &b[19..];
        let (mut nanos, mut count) = (0, 0);
        if let Some(fraction) = rest.strip_prefix(b".") {
            count = fraction.iter().take_while(|b| b.is_ascii_digit()).count();
            if !(1..=9).contains(&count) {
                return None;
            }
            nanos = digits(&fraction[..count])? * 10_i64.pow(9 - count as u32);
            rest = &fraction[count..];
        }
        let (offset, zulu) = match rest {
            b"Z" => (0, true),
            [sign @ (b'+' | b'-'), h1, h2, b':', m1, m2] => {
                let (h, m) = (digits(&[*h1, *h2])?, digits(&[*m1, *m2])?);
                if m > 59 || h * 60 + m > 14 * 60 {
                    return None;
                }
                (if *sign == b'-' { -(h * 60 + m) } else { h * 60 + m }, false)
            }
            _ => return None,
        };
        Some(Self {
            seconds: start * 86_400 + hour * 3600 + minute * 60 + second - offset * 60,
            nanos: nanos as u32,
            offset: offset as i16,
            digits: count as u8,
            zulu,
        })
    }

    /// A time in UTC. `None` outside the years 1 to 9999.
    pub fn from_unix_seconds(seconds: i64) -> Option<Self> {
        (days(1, 1, 1) * 86_400..days(10_000, 1, 1) * 86_400).contains(&seconds).then_some(Self {
            seconds,
            nanos: 0,
            offset: 0,
            digits: 0,
            zulu: true,
        })
    }

    /// Whole seconds since 1970-01-01T00:00:00Z, rounded down.
    pub fn unix_seconds(&self) -> i64 {
        self.seconds
    }

    /// Nanoseconds after [`unix_seconds`](Self::unix_seconds).
    pub fn subsec_nanos(&self) -> u32 {
        self.nanos
    }

    /// Offset from UTC in minutes, as sent.
    pub fn offset_minutes(&self) -> i16 {
        self.offset
    }

    /// Year, month, day, hour, minute and second as they were sent.
    pub fn local_parts(&self) -> [i64; 6] {
        let local = self.seconds + i64::from(self.offset) * 60;
        let (year, month, day) = date(local.div_euclid(86_400));
        let s = local.rem_euclid(86_400);
        [year, month, day, s / 3600, s / 60 % 60, s % 60]
    }

    /// Seconds from `earlier` to this time, without fractions: the delay, when `earlier` is the aimed time.
    pub fn seconds_since(&self, earlier: Self) -> i64 {
        self.seconds - earlier.seconds
    }
}

impl fmt::Display for Timestamp {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let [year, month, day, hour, minute, second] = self.local_parts();
        write!(f, "{year:04}-{month:02}-{day:02}T{hour:02}:{minute:02}:{second:02}")?;
        if self.digits > 0 {
            let width = usize::from(self.digits);
            write!(f, ".{:0width$}", self.nanos / 10_u32.pow(9 - u32::from(self.digits)))?;
        }
        if self.zulu {
            return f.write_str("Z");
        }
        let sign = if self.offset < 0 { '-' } else { '+' };
        write!(f, "{sign}{:02}:{:02}", self.offset.abs() / 60, self.offset.abs() % 60)
    }
}

/// A time in UTC. Fails outside the years 1 to 9999.
impl TryFrom<SystemTime> for Timestamp {
    type Error = InvalidTimestamp;
    fn try_from(time: SystemTime) -> Result<Self, InvalidTimestamp> {
        let (seconds, nanos) = match time.duration_since(SystemTime::UNIX_EPOCH) {
            Ok(after) => (i64::try_from(after.as_secs()).ok(), after.subsec_nanos()),
            Err(before) => {
                let before = before.duration();
                let up = u32::from(before.subsec_nanos() > 0);
                let seconds = i64::try_from(before.as_secs()).ok().map(|s| -s - i64::from(up));
                (seconds, up * 1_000_000_000 - before.subsec_nanos())
            }
        };
        let whole = seconds.and_then(Self::from_unix_seconds).ok_or(InvalidTimestamp)?;
        Ok(Self { nanos, digits: if nanos == 0 { 0 } else { 9 }, ..whole })
    }
}

/// Fails for a time that the system cannot hold; Windows begins in 1601.
impl TryFrom<Timestamp> for SystemTime {
    type Error = InvalidTimestamp;
    fn try_from(time: Timestamp) -> Result<Self, InvalidTimestamp> {
        let span = StdDuration::from_secs(time.seconds.unsigned_abs());
        let whole = if time.seconds < 0 {
            SystemTime::UNIX_EPOCH.checked_sub(span)
        } else {
            SystemTime::UNIX_EPOCH.checked_add(span)
        };
        whole.and_then(|t| t.checked_add(StdDuration::from_nanos(time.nanos.into()))).ok_or(InvalidTimestamp)
    }
}

impl PartialEq for Timestamp {
    fn eq(&self, other: &Self) -> bool {
        self.cmp(other).is_eq()
    }
}
impl Eq for Timestamp {}
impl PartialOrd for Timestamp {
    fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
        Some(self.cmp(other))
    }
}
impl Ord for Timestamp {
    fn cmp(&self, other: &Self) -> std::cmp::Ordering {
        (self.seconds, self.nanos).cmp(&(other.seconds, other.nanos))
    }
}
impl std::hash::Hash for Timestamp {
    fn hash<H: std::hash::Hasher>(&self, state: &mut H) {
        (self.seconds, self.nanos).hash(state);
    }
}

impl Value for Timestamp {
    const EXPECTED: &'static str = "a date and time with an offset, such as 2026-12-29T08:00:00+01:00";
    fn parse(text: &str, _: &str) -> Option<Self> {
        text.parse().ok()
    }
    fn text(&self, out: &mut String) {
        display(self, out);
    }
}

/// A span of time such as `PT1M30S`, as it was sent. Negative when a vehicle is early.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Duration(String);

impl Duration {
    /// A span of whole seconds.
    pub fn from_seconds(seconds: i64) -> Self {
        Self(format!("{}PT{}S", if seconds < 0 { "-" } else { "" }, seconds.unsigned_abs()))
    }

    /// The text, in the form of ISO 8601.
    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// Length in whole seconds, without the fraction. `None` when it is given in months or years, which
    /// have no fixed length, or is too long.
    pub fn seconds(&self) -> Option<i64> {
        Self::read(&self.0).flatten()
    }

    /// The outer `None` is for a text that is no span.
    #[allow(clippy::option_option)]
    fn read(text: &str) -> Option<Option<i64>> {
        let (sign, rest) = text.strip_prefix('-').map_or((1, text), |r| (-1, r));
        let mut rest = rest.strip_prefix('P')?;
        let mut units: &[(char, Option<i64>)] = &[('Y', None), ('M', None), ('D', Some(86_400))];
        let (mut total, mut in_time, mut any) = (Some(0_i64), false, false);
        while !rest.is_empty() {
            if let Some(r) = rest.strip_prefix('T').filter(|r| !in_time && !r.is_empty()) {
                (rest, in_time) = (r, true);
                units = &[('H', Some(3600)), ('M', Some(60)), ('S', Some(1))];
                continue;
            }
            let end = rest.find(|c: char| !c.is_ascii_digit())?;
            let whole = &rest[..end];
            rest = &rest[end..];
            let mut fraction = false;
            if let Some(r) = rest.strip_prefix('.') {
                let end = r.find(|c: char| !c.is_ascii_digit())?;
                (rest, fraction) = (&r[end..], end > 0);
                if !fraction {
                    return None;
                }
            }
            let unit = rest.chars().next()?;
            let at = units.iter().position(|(u, _)| *u == unit)?;
            if whole.is_empty() || fraction && unit != 'S' {
                return None;
            }
            total = total.and_then(|t| t.checked_add(whole.parse::<i64>().ok()?.checked_mul(units[at].1?)?));
            units = &units[at + 1..];
            rest = &rest[1..];
            any = true;
        }
        any.then_some(total.map(|t| sign * t))
    }
}

impl fmt::Display for Duration {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.pad(&self.0)
    }
}

impl Value for Duration {
    const EXPECTED: &'static str = "a span of time, such as PT1M30S";
    fn parse(text: &str, _: &str) -> Option<Self> {
        let text = text.trim_matches(blank);
        Self::read(text).map(|_| Self(text.to_owned()))
    }
    fn text(&self, out: &mut String) {
        out.push_str(&self.0);
    }
}

/// A list of codes of the standard, open for codes it does not have.
macro_rules! codes {
    ($(#[$doc:meta])* $name:ident $($variant:ident = $code:literal,)+) => {
        $(#[$doc])*
        #[derive(Clone, Debug, PartialEq, Eq, Hash)]
        #[non_exhaustive]
        pub enum $name {
            $(#[doc = concat!("`", $code, "`")] $variant,)+
            /// A code that is not in the list of the standard, as it was sent.
            Unlisted(String),
        }

        impl $name {
            /// The code as it stands in a document.
            pub fn as_str(&self) -> &str {
                match self {
                    $(Self::$variant => $code,)+
                    Self::Unlisted(code) => code,
                }
            }
        }

        impl From<&str> for $name {
            fn from(code: &str) -> Self {
                match code {
                    $($code => Self::$variant,)+
                    _ => Self::Unlisted(code.to_owned()),
                }
            }
        }

        impl std::fmt::Display for $name {
            fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                f.pad(self.as_str())
            }
        }

        impl crate::value::Value for $name {
            const EXPECTED: &'static str = concat!("a code of the list ", stringify!($name));
            fn parse(text: &str, _: &str) -> Option<Self> {
                Some(text.trim_matches(crate::value::blank).into())
            }
            fn listed(&self) -> bool {
                !matches!(self, Self::Unlisted(_))
            }
            fn text(&self, out: &mut String) {
                out.push_str(self.as_str());
            }
        }

        crate::model::impl_item!($name);
    };
}
pub(crate) use codes;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_timestamp_comes_back_as_it_was_sent() {
        for text in [
            "2026-12-29T08:26:04.953752353+01:00",
            "2026-12-29T08:26:04.100Z",
            "0001-01-01T00:00:00Z",
            "9999-12-31T23:59:59.9-14:00",
            "2024-02-29T00:00:00+00:00",
            "1969-12-31T23:59:59-00:30",
        ] {
            assert_eq!(text.parse::<Timestamp>().unwrap().to_string(), text);
        }
        for day in -800_000..800_000 {
            let (y, m, d) = date(day);
            assert_eq!(days(y, m, d), day);
        }
    }

    #[test]
    fn a_timestamp_goes_through_the_time_of_the_system() {
        for text in ["2026-12-29T08:26:04.5+01:00", "1969-12-31T23:59:58.25Z", "1970-01-01T00:00:00Z"] {
            let time: Timestamp = text.parse().unwrap();
            assert_eq!(Timestamp::try_from(SystemTime::try_from(time).unwrap()), Ok(time), "{text}");
        }
    }

    #[test]
    fn a_text_with_no_or_two_meanings_is_no_timestamp() {
        for text in [
            "",
            "2026-12-29T08:00:00",
            "0001-01-01T00:00:00+00:53:28",
            "0000-01-01T00:00:00Z",
            "2026-02-30T08:00:00Z",
            "2025-02-29T08:00:00Z",
            "2026-13-01T08:00:00Z",
            "2026-12-29T24:00:00Z",
            "2026-12-29T08:00:60Z",
            "2026-12-29T08:00:00.Z",
            "2026-12-29T08:00:00.0123456789Z",
            "2026-12-29T08:00:00+15:00",
            "2026-12-29 08:00:00Z",
            "2026-12-29T08:00:00+01:00x",
            "２026-12-29T08:00:00Z",
        ] {
            assert!(text.parse::<Timestamp>().is_err(), "{text}");
        }
    }

    #[test]
    fn a_duration_knows_its_seconds() {
        for (text, seconds) in [
            ("PT0S", Some(0)),
            ("PT1M30S", Some(90)),
            ("-PT30S", Some(-30)),
            ("P1DT2H", Some(93_600)),
            ("PT1.5S", Some(1)),
            ("P1M", None),
            ("PT9223372036854775807H", None),
        ] {
            assert_eq!(Duration::parse(text, "").unwrap().seconds(), seconds, "{text}");
        }
        for text in ["", "P", "PT", "90", "PT1S1M", "PT1", "P1S", "PT1.5M", "PT1.S", "PTT1S", "PT1M1M"] {
            assert_eq!(Duration::parse(text, ""), None, "{text}");
        }
        assert_eq!(Duration::from_seconds(-90).seconds(), Some(-90));
    }

    #[test]
    fn numbers_stay_in_their_range() {
        assert_eq!(f64::parse("-5.25", "Latitude"), Some(-5.25));
        assert_eq!(f64::parse("1.0E-4", "Bearing"), Some(0.0001));
        assert_eq!(f64::parse("INF", "Bearing"), None);
        assert_eq!(u64::parse("20261229080000", "Version"), Some(20_261_229_080_000));
        for (text, name) in
            [("90.1", "Latitude"), ("-181", "Longitude"), ("1e5", ""), ("NaN", ""), ("", ""), ("inf", "")]
        {
            assert_eq!(f64::parse(text, name), None, "{text}");
        }
        assert_eq!(u32::parse("0", "Order"), None);
        assert_eq!(u32::parse("0", "Priority"), Some(0));
    }
}
