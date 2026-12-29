use std::io::BufRead;

use crate::{
    Error, Limits,
    element::{Element, Extra, Node as Content},
    finding::{Findings, Kind, cut},
    model::{Delivery, Frame, Header, Journey, Node, Order, Situation, Vehicle, fill, read_node, stray},
    order,
    xml::{Token, Xml},
};

/// What a [`Feed`] delivers.
///
/// A program usually takes the one or two kinds it needs and ignores the rest.
#[derive(Clone, Debug, PartialEq)]
#[non_exhaustive]
// One record exists at a time; a box would cost an allocation for each.
#[allow(clippy::large_enum_variant)]
pub enum Record {
    /// A delivery begins; the records after it belong to it.
    Delivery(Delivery),
    /// A group of records inside a delivery begins.
    Frame(Frame),
    /// A journey of an estimated timetable.
    Journey(Journey),
    /// A vehicle.
    Vehicle(Vehicle),
    /// A situation.
    Situation(Situation),
    /// Any other element, as it was sent, with the place where it stood. The records of services without
    /// types, such as stop monitoring, arrive like this.
    Other(Level, Element),
}

macro_rules! into_record {
    ($($t:ident)+) => {$(
        impl From<$t> for Record {
            fn from(record: $t) -> Self {
                Self::$t(record)
            }
        }
    )+};
}
into_record!(Delivery Frame Journey Vehicle Situation);

/// Where a [`Record::Other`] stands.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Level {
    /// Below the root, beside the message.
    Root,
    /// Below the message.
    Message,
    /// Below a delivery.
    Delivery,
    /// Below a frame.
    Frame,
}

/// An open element above the records.
struct Open {
    level: Level,
    order: Option<Order>,
}

/// The records of a document, read one at a time. Made by [`read`].
///
/// As an iterator it gives every [`Record`]; [`journeys`](Self::journeys), [`vehicles`](Self::vehicles) and
/// [`situations`](Self::situations) give one kind. After an error it ends.
pub struct Feed<R> {
    x: Xml<R>,
    header: Header,
    open: Vec<Open>,
    /// Records since the last delivery or frame began.
    records: u64,
    done: bool,
}

/// Reads a document from a file, a byte slice or any other [`BufRead`], with the default [`Limits`].
///
/// The header is read at once, the records when they are asked for.
///
/// ```no_run
/// use std::{fs::File, io::BufReader};
///
/// let mut feed = siri_transit::read(BufReader::new(File::open("et.xml")?))?;
/// for journey in feed.journeys() {
///     let journey = journey?;
///     for call in journey.calls() {
///         if let Some(departure) = call.departure() {
///             println!("{:?} {} {:?}", call.stop_point_ref, departure.time, departure.source);
///         }
///     }
/// }
/// for finding in feed.findings() {
///     eprintln!("{finding}");
/// }
/// # Ok::<(), Box<dyn std::error::Error>>(())
/// ```
///
/// # Errors
///
/// When the source fails, the document is not acceptable XML or not SIRI, or the header exceeds a limit.
pub fn read<R: BufRead>(input: R) -> Result<Feed<R>, Error> {
    read_with(input, Limits::default())
}

/// Reads a document with limits of your own.
///
/// # Errors
///
/// As [`read`].
pub fn read_with<R: BufRead>(mut input: R, limits: Limits) -> Result<Feed<R>, Error> {
    let hint = match input.fill_buf().map_err(Error::Io)? {
        [0x1F, 0x8B, ..] => Some("the document is gzip, unpack it first"),
        [0xFF, 0xFE, ..] | [0xFE, 0xFF, ..] => Some("the document is UTF-16, only UTF-8 is read"),
        [b'{' | b'[', ..] => Some("the document is JSON, only XML is read"),
        _ => None,
    };
    if let Some(hint) = hint {
        return Err(Error::Xml { message: hint.into(), position: 0 });
    }
    let mut x = Xml::new(input, limits);
    x.next()?;
    let bare = x.accept_bare();
    if !x.siri || x.name() != "Siri" {
        let root =
            if x.siri || x.name() != "Siri" { cut(x.name()) } else { "Siri of another namespace".into() };
        return Err(Error::NotSiri { root });
    }
    let mut header = Header::default();
    for attribute in std::mem::take(&mut x.attributes) {
        if attribute.name == "version" && attribute.namespace.is_none() {
            header.version = Some(attribute.value);
        } else {
            header.attributes.push(attribute);
        }
    }
    if bare {
        x.report(Kind::NoNamespace, "", "", "the namespace http://www.siri.org.uk/siri");
    }
    let mut feed =
        Feed { x, header, open: vec![Open { level: Level::Root, order: None }], records: 0, done: false };
    feed.read_header()?;
    feed.x.findings.name(0, "Siri");
    Ok(feed)
}

const TIMETABLE: &str = "EstimatedTimetableDelivery";
const VEHICLES: &str = "VehicleMonitoringDelivery";
const SITUATIONS: &str = "SituationExchangeDelivery";

impl<R: BufRead> Feed<R> {
    fn read_header(&mut self) -> Result<(), Error> {
        let x = &mut self.x;
        loop {
            match x.next()? {
                Token::Start => break,
                Token::Text => stray(x),
                Token::End | Token::Eof => {
                    self.open.clear();
                    return Ok(());
                }
            }
        }
        if !x.siri {
            x.unread();
            return Ok(());
        }
        self.header.message = Some(x.checked_name()?);
        self.header.extra.attributes = std::mem::take(&mut x.attributes);
        x.start_record();
        let mut order = None;
        if x.name() == "ServiceDelivery" {
            let mut o = Order::new(&order::SERVICE_DELIVERY);
            let more = fill(&mut self.header, &mut o, x, |name| name.ends_with("Delivery"))?;
            producer_error(x, self.header.status, &self.header.extra);
            if !more {
                o.end(x, "");
                return Ok(());
            }
            order = Some(o);
        }
        self.open.push(Open { level: Level::Message, order });
        Ok(())
    }

    /// What stands before the records.
    pub fn header(&self) -> &Header {
        &self.header
    }

    /// What was found wrong so far; everything, once the feed has ended.
    pub fn findings(&self) -> &Findings {
        &self.x.findings
    }

    /// The journeys of estimated timetables; everything else is passed over.
    pub fn journeys(&mut self) -> impl Iterator<Item = Result<Journey, Error>> + '_ {
        self.filter_map(|r| match r {
            Ok(Record::Journey(journey)) => Some(Ok(journey)),
            Ok(_) => None,
            Err(e) => Some(Err(e)),
        })
    }

    /// The vehicles; everything else is passed over.
    pub fn vehicles(&mut self) -> impl Iterator<Item = Result<Vehicle, Error>> + '_ {
        self.filter_map(|r| match r {
            Ok(Record::Vehicle(vehicle)) => Some(Ok(vehicle)),
            Ok(_) => None,
            Err(e) => Some(Err(e)),
        })
    }

    /// The situations; everything else is passed over.
    pub fn situations(&mut self) -> impl Iterator<Item = Result<Situation, Error>> + '_ {
        self.filter_map(|r| match r {
            Ok(Record::Situation(situation)) => Some(Ok(situation)),
            Ok(_) => None,
            Err(e) => Some(Err(e)),
        })
    }

    fn step(&mut self) -> Result<Option<Record>, Error> {
        loop {
            let first = self.x.findings.kept();
            self.x.refill();
            match self.x.next()? {
                Token::Start => {
                    let name = self.x.checked_name()?;
                    self.x.start_record();
                    match self.open.last_mut() {
                        Some(Open { order: Some(order), .. }) => {
                            if order.see(&mut self.x) {
                                self.x.report(Kind::Repeated, "", "", "");
                            }
                        }
                        Some(Open { level: Level::Root, .. }) => {
                            self.x.report(Kind::UnknownElement, "", "", "nothing beside the first message");
                        }
                        _ => {}
                    }
                    let record = self.record(&name)?;
                    self.records += 1;
                    if self.x.findings.kept() > first {
                        let mut label = format!("{name}[{}]", self.records);
                        if let Some(id) = id(&record) {
                            label.push(' ');
                            label.push_str(&cut(id));
                        }
                        self.x.findings.name(first, &label);
                    }
                    if matches!(record, Record::Delivery(_) | Record::Frame(_)) {
                        self.records = 0;
                    }
                    return Ok(Some(record));
                }
                Token::Text => {
                    self.x.start_record();
                    stray(&mut self.x);
                    self.x.findings.name(first, "Siri");
                }
                Token::End => {
                    self.x.start_record();
                    if let Some(order) = self.open.pop().and_then(|o| o.order) {
                        order.end(&mut self.x, "");
                        self.x.findings.name(first, "Siri");
                    }
                }
                Token::Eof => return Ok(None),
            }
        }
    }

    fn record(&mut self, name: &str) -> Result<Record, Error> {
        let x = &mut self.x;
        let level = self.open.last().map_or(Level::Root, |o| o.level);
        // The two frames hold different records.
        let own =
            matches!(self.open.last(), Some(Open { order: Some(o), .. }) if o.table.names.contains(&name));
        if !x.siri {
            return Ok(Record::Other(level, x.element()?));
        }
        Ok(match (level, name) {
            (Level::Message, _)
                if name.ends_with("Delivery")
                    && self.header.message.as_deref() == Some("ServiceDelivery") =>
            {
                let mut delivery = Delivery::default();
                delivery.extra.attributes = std::mem::take(&mut x.attributes);
                name.clone_into(&mut delivery.name);
                let table = match name {
                    TIMETABLE => Some(&order::ESTIMATED_TIMETABLE_DELIVERY),
                    VEHICLES => Some(&order::VEHICLE_MONITORING_DELIVERY),
                    SITUATIONS => Some(&order::SITUATION_EXCHANGE_DELIVERY),
                    _ => None,
                };
                // Every delivery begins with the same elements; the first other one is a record.
                let common = table.unwrap_or(&order::VEHICLE_MONITORING_DELIVERY);
                let mut order = Order::new(common);
                let head =
                    |n: &str| common.names.iter().take_while(|c| **c != "DefaultLanguage").any(|c| *c == n);
                if fill(&mut delivery, &mut order, x, |n| n != "DefaultLanguage" && !head(n))? {
                    self.open.push(Open { level: Level::Delivery, order: table.map(|_| order) });
                } else if table.is_some() {
                    order.end(x, "");
                }
                producer_error(x, delivery.status, &delivery.extra);
                Record::Delivery(delivery)
            }
            (Level::Delivery, "EstimatedJourneyVersionFrame" | "Situations") => {
                let mut frame = Frame::default();
                frame.extra.attributes = std::mem::take(&mut x.attributes);
                name.clone_into(&mut frame.name);
                let mut order = Order::new(Frame::shape(name).table);
                if fill(&mut frame, &mut order, x, |n| !Frame::FIELDS.contains(&n))? {
                    self.open.push(Open { level: Level::Frame, order: Some(order) });
                } else {
                    order.end(x, "");
                }
                Record::Frame(frame)
            }
            (Level::Frame, "EstimatedVehicleJourney") if own => Record::Journey(read_node("", x)?),
            (Level::Delivery, "VehicleActivity") => Record::Vehicle(read_node("", x)?),
            (Level::Frame, "PtSituationElement") if own => Record::Situation(read_node("", x)?),
            _ => Record::Other(level, x.element()?),
        })
    }
}

/// Reports what a producer says when it could not answer. Without this, a loop over journeys would just be
/// empty.
fn producer_error<R: BufRead>(x: &mut Xml<R>, status: Option<bool>, extra: &Extra) {
    fn words(element: &Element, out: &mut String) {
        for child in &element.children {
            match child {
                Content::Element(e) => {
                    // The name of the error is its code: `AccessNotAllowedError`.
                    if e.name.ends_with("Error") {
                        out.push_str(&e.name);
                        out.push(' ');
                    }
                    words(e, out);
                }
                Content::Text(text) => {
                    out.push_str(text.trim());
                    out.push(' ');
                }
            }
        }
    }
    let condition = extra.get("ErrorCondition");
    if status == Some(false) || condition.is_some() {
        let mut text = String::new();
        if let Some(condition) = condition {
            words(condition, &mut text);
        }
        let position = x.position();
        x.findings.add(Kind::ProducerError, String::new, text.trim_end(), "", position);
    }
}

fn id(record: &Record) -> Option<&str> {
    match record {
        Record::Journey(journey) => journey.id(),
        Record::Vehicle(vehicle) => {
            let journey = vehicle.monitored_vehicle_journey.as_ref();
            journey.and_then(|j| j.vehicle_ref.as_deref()).or(vehicle.item_identifier.as_deref())
        }
        Record::Situation(situation) => situation.situation_number.as_deref(),
        _ => None,
    }
}

impl<R: BufRead> Iterator for Feed<R> {
    type Item = Result<Record, Error>;

    fn next(&mut self) -> Option<Self::Item> {
        if self.done {
            return None;
        }
        let record = self.step().transpose();
        self.done = !matches!(record, Some(Ok(_)));
        record
    }
}

impl<R> std::fmt::Debug for Feed<R> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Feed")
            .field("header", &self.header)
            .field("records", &self.records)
            .finish_non_exhaustive()
    }
}

/// What [`check`] saw.
#[derive(Clone, Debug, Default)]
#[non_exhaustive]
pub struct Summary {
    /// What stands before the records.
    pub header: Header,
    /// Number of journeys.
    pub journeys: u64,
    /// Number of vehicles.
    pub vehicles: u64,
    /// Number of situations.
    pub situations: u64,
    /// Number of other elements.
    pub others: u64,
    /// What is wrong.
    pub findings: Findings,
}

/// Reads a document to its end and says what is in it and what is wrong with it.
///
/// It checks names, order, presence and values of everything that has a type in [`model`](crate::model),
/// and reports values that contradict each other and errors of the producer.
/// It does not look into other elements and does not know the rules of a profile. To check data you
/// have built, write them and check the result.
///
/// # Errors
///
/// As [`read`], for the whole document.
pub fn check<R: BufRead>(input: R) -> Result<Summary, Error> {
    check_with(input, Limits::default())
}

/// Checks a document with limits of your own.
///
/// # Errors
///
/// As [`check`].
pub fn check_with<R: BufRead>(input: R, limits: Limits) -> Result<Summary, Error> {
    let mut feed = read_with(input, limits)?;
    let mut summary = Summary::default();
    for record in &mut feed {
        match record? {
            Record::Journey(_) => summary.journeys += 1,
            Record::Vehicle(_) => summary.vehicles += 1,
            Record::Situation(_) => summary.situations += 1,
            Record::Other(..) => summary.others += 1,
            Record::Delivery(_) | Record::Frame(_) => {}
        }
    }
    summary.header = feed.header;
    summary.findings = feed.x.findings;
    Ok(summary)
}
