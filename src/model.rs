//! The typed records. A field has the name of its element in snake case; what has no field is in `extra`.
//!
//! Every single value is an `Option`: `None` says that the element is not there or could not be read, and
//! [`Findings`](crate::Findings) say which. Nothing is filled in for an element that is not there.

use std::io::{self, BufRead};

use crate::{
    Error,
    codes::*,
    element::{Attribute, Element, Extra, Node as Content},
    finding::Kind,
    order, plausible,
    value::{Duration, Text, Timestamp, Value, XMLNS_NAMESPACE, blank},
    write::Out,
    xml::{Token, Xml},
};

const XSI: &str = "http://www.w3.org/2001/XMLSchema-instance";

/// Names of the children of an element in their order, and which of them are required.
pub(crate) struct Table {
    pub names: &'static [&'static str],
    required: u128,
    /// Those that may come more than once.
    many: u128,
    /// At least one of these has to be there, if there are any; and how to say so.
    one_of: u128,
    choice: &'static str,
    repeating: bool,
}

const fn same(a: &str, b: &str) -> bool {
    let (a, b) = (a.as_bytes(), b.as_bytes());
    let mut i = 0;
    while i < a.len() && i < b.len() && a[i] == b[i] {
        i += 1;
    }
    a.len() == b.len() && i == a.len()
}

/// The set of positions in `names` that are in `others`.
const fn positions(names: &[&str], others: &[&str]) -> u128 {
    assert!(names.len() <= 128);
    let (mut set, mut i) = (0, 0);
    while i < names.len() {
        let mut j = 0;
        while j < others.len() {
            if same(names[i], others[j]) {
                set |= 1 << i;
            }
            j += 1;
        }
        i += 1;
    }
    set
}

impl Table {
    pub(crate) const fn new(names: &'static [&'static str], required: &'static [&'static str]) -> Self {
        Self { names, required: positions(names, required), many: 0, one_of: 0, choice: "", repeating: false }
    }

    pub(crate) const fn one_of(mut self, names: &'static [&'static str], choice: &'static str) -> Self {
        self.one_of = positions(self.names, names);
        self.choice = choice;
        self
    }

    pub(crate) const fn many(mut self, names: &'static [&'static str]) -> Self {
        self.many = positions(self.names, names);
        self
    }

    /// The order of the children says nothing, because a group of them repeats.
    pub(crate) const fn repeating(mut self) -> Self {
        self.repeating = true;
        self
    }
}

/// Follows the children of one element through its table.
pub(crate) struct Order {
    pub table: &'static Table,
    last: usize,
    seen: u128,
}

impl Order {
    pub fn new(table: &'static Table) -> Self {
        Self { table, last: 0, seen: 0 }
    }

    /// Looks at the current element. Returns whether it was there before and may not come again; the
    /// caller reports that, because a field does it too.
    pub fn see<R: BufRead>(&mut self, x: &mut Xml<R>) -> bool {
        let names = self.table.names;
        let name = x.name();
        let find = |names: &[&str]| names.iter().position(|n| *n == name).filter(|_| x.siri);
        let (at, late) = match find(&names[self.last..]) {
            Some(p) => (p + self.last, false),
            None => match find(&names[..self.last]) {
                Some(p) => (p, true),
                None => {
                    x.report(Kind::UnknownElement, "", "", "");
                    return false;
                }
            },
        };
        let again = self.seen & !self.table.many & 1 << at != 0;
        self.seen |= 1 << at;
        if self.table.repeating {
            return false;
        }
        if late {
            x.report(Kind::OutOfOrder, "", "", "it before those already seen");
        } else {
            self.last = at;
        }
        again
    }

    /// Called when the element has ended.
    pub fn end<R: BufRead>(&self, x: &mut Xml<R>, element: &str) {
        if self.table.one_of != 0 && self.table.one_of & self.seen == 0 {
            x.report(Kind::Missing, element, "", self.table.choice);
        }
        let missing = self.table.required & !self.seen;
        if missing != 0 {
            for (i, name) in self.table.names.iter().enumerate() {
                if missing & 1 << i != 0 {
                    let path =
                        if element.is_empty() { (*name).to_owned() } else { format!("{element}/{name}") };
                    x.report(Kind::Missing, &path, "", "");
                }
            }
        }
    }
}

/// How a structure is read and written under one element name.
pub(crate) struct Shape {
    element: &'static str,
    pub table: &'static Table,
    /// Names with a field that the table does not have.
    outside: u128,
}

pub(crate) const fn shape(
    element: &'static str,
    table: &'static Table,
    fields: &'static [&'static str],
) -> Shape {
    let all = if fields.len() == 128 { u128::MAX } else { (1 << fields.len()) - 1 };
    Shape { element, table, outside: all & !positions(fields, table.names) }
}

/// A structure with fields for some of its children.
pub(crate) trait Node: Default {
    /// Names with a field.
    const FIELDS: &'static [&'static str];
    /// One for each element name; the first is for all others.
    const SHAPES: &'static [Shape];
    /// Reads the current element into its field, if it has one.
    fn child<R: BufRead>(&mut self, x: &mut Xml<R>) -> Result<bool, Error>;
    /// Writes the field for `name`, if it has one. Returns whether it took the first element of this name
    /// in `extra` along.
    fn put(&self, name: &str, out: &mut Out) -> io::Result<bool>;
    fn extra(&self) -> &Extra;
    fn extra_mut(&mut self) -> &mut Extra;
    /// Reports values that cannot be right together, once the element `name` has been read.
    fn examine<R: BufRead>(&self, _name: &str, _x: &mut Xml<R>) {}

    fn shape(element: &str) -> &'static Shape {
        Self::SHAPES.iter().find(|s| s.element == element).unwrap_or(&Self::SHAPES[0])
    }
}

/// Something that stands in an element of its own: a value or a structure.
pub(crate) trait Item: Sized {
    /// Reads the current element. `None` when the value cannot be read; the element is then in `extra`.
    fn read<R: BufRead>(name: &'static str, x: &mut Xml<R>, extra: &mut Extra)
    -> Result<Option<Self>, Error>;
    fn write(&self, name: &str, out: &mut Out) -> io::Result<()>;
}

pub(crate) fn read_value<T: Value, R: BufRead>(
    name: &'static str,
    x: &mut Xml<R>,
    extra: &mut Extra,
) -> Result<Option<T>, Error> {
    let attributes = std::mem::take(&mut x.attributes);
    let complex = x.leaf()?;
    if complex.is_none() {
        if x.text.is_empty() {
            // An element without content has the value that the schema gives it.
            let default = order::DEFAULTS.iter().find(|(element, _)| *element == name);
            x.text.push_str(default.map_or("", |(_, value)| value));
        }
        let mut value = T::parse(&x.text, name);
        if value.is_none() {
            value = T::evident(&x.text);
            if value.is_some() {
                let text = std::mem::take(&mut x.text);
                x.report(Kind::InvalidValue, name, &text, T::EXPECTED);
            }
        }
        if let Some(mut value) = value {
            if !value.listed() {
                let text = std::mem::take(&mut x.text);
                x.report(Kind::UnlistedCode, name, &text, T::EXPECTED);
            }
            for attribute in &attributes {
                // `xsi:type` repeats what the element already says.
                let of_schema = match attribute.namespace.as_deref() {
                    Some(XSI) => attribute.name == "type",
                    Some(XMLNS_NAMESPACE) => true,
                    _ => false,
                };
                if !of_schema && !value.attribute(attribute) {
                    x.report(Kind::StrayAttribute, name, &attribute.name, "");
                }
            }
            return Ok(Some(value));
        }
    }
    let text = std::mem::take(&mut x.text);
    let expected = if complex.is_some() { "a value without elements in it" } else { T::EXPECTED };
    x.report(Kind::InvalidValue, name, &text, expected);
    let children =
        complex.unwrap_or_else(|| if text.is_empty() { vec![] } else { vec![Content::Text(text)] });
    extra.elements.push(Element { name: name.to_owned(), namespace: None, attributes, children });
    Ok(None)
}

/// Reads children until the element ends or `stop` says that the current one is not for this structure.
/// Returns whether it was stopped.
pub(crate) fn fill<T: Node, R: BufRead>(
    node: &mut T,
    order: &mut Order,
    x: &mut Xml<R>,
    stop: impl Fn(&str) -> bool,
) -> Result<bool, Error> {
    loop {
        match x.next()? {
            Token::Start => {
                if x.siri && stop(x.name()) {
                    x.unread();
                    return Ok(true);
                }
                let again = order.see(x);
                if !(x.siri && node.child(x)?) {
                    if again {
                        x.report(Kind::Repeated, "", "", "");
                    }
                    let element = x.element()?;
                    node.extra_mut().elements.push(element);
                }
                x.text.clear();
            }
            Token::End | Token::Eof => return Ok(false),
            Token::Text => stray(x),
        }
    }
}

pub(crate) fn stray<R: BufRead>(x: &mut Xml<R>) {
    if !x.text.chars().all(blank) {
        let text = std::mem::take(&mut x.text);
        x.report(Kind::StrayText, "", text.trim(), "");
    }
    x.text.clear();
}

pub(crate) fn read_node<T: Node, R: BufRead>(name: &str, x: &mut Xml<R>) -> Result<T, Error> {
    let mut node = T::default();
    let mut order = Order::new(T::shape(x.name()).table);
    node.extra_mut().attributes = std::mem::take(&mut x.attributes);
    x.text.clear();
    fill(&mut node, &mut order, x, |_| false)?;
    order.end(x, name);
    node.examine(name, x);
    Ok(node)
}

/// Writes the fields and the extra elements in the order of the table; what the table does not have comes last.
pub(crate) fn write_children<T: Node>(node: &T, element: &str, out: &mut Out) -> io::Result<()> {
    let shape = T::shape(element);
    let extra = &node.extra().elements;
    let outside = T::FIELDS.iter().enumerate().filter(|(i, _)| shape.outside & 1 << i != 0).map(|(_, n)| n);
    for name in shape.table.names.iter().chain(outside) {
        let taken = node.put(name, out)?;
        if !extra.is_empty() {
            let same = extra.iter().filter(|e| e.namespace.is_none() && e.name == *name);
            for e in same.skip(usize::from(taken)) {
                out.element(e)?;
            }
        }
    }
    let known = |name: &str| shape.table.names.contains(&name) || T::FIELDS.contains(&name);
    for e in extra.iter().filter(|e| e.namespace.is_some() || !known(&e.name)) {
        out.element(e)?;
    }
    Ok(())
}

pub(crate) fn write_node<T: Node>(node: &T, name: &str, out: &mut Out) -> io::Result<()> {
    out.start(name, &node.extra().attributes)?;
    write_children(node, name, out)?;
    out.end(name);
    Ok(())
}

/// Implements `Item` for a value.
macro_rules! impl_item {
    ($($t:ty),+) => {$(
        impl crate::model::Item for $t {
            fn read<R: std::io::BufRead>(
                name: &'static str,
                x: &mut crate::xml::Xml<R>,
                extra: &mut crate::element::Extra,
            ) -> Result<Option<Self>, crate::Error> {
                crate::model::read_value(name, x, extra)
            }
            fn write(&self, name: &str, out: &mut crate::write::Out) -> std::io::Result<()> {
                out.value(name, self)
            }
        }
    )+};
}
pub(crate) use impl_item;
impl_item!(String, bool, u32, u64, f64, Text, Timestamp, Duration);

/// A field: at most one item, or any number.
trait Field {
    fn read<R: BufRead>(
        &mut self,
        name: &'static str,
        x: &mut Xml<R>,
        extra: &mut Extra,
    ) -> Result<(), Error>;
    fn write(&self, name: &str, out: &mut Out) -> io::Result<()>;
}

impl<T: Item> Field for Option<T> {
    fn read<R: BufRead>(
        &mut self,
        name: &'static str,
        x: &mut Xml<R>,
        extra: &mut Extra,
    ) -> Result<(), Error> {
        if self.is_some() {
            x.report(Kind::Repeated, "", "", "");
            extra.elements.push(x.element()?);
        } else {
            *self = T::read(name, x, extra)?;
        }
        Ok(())
    }
    fn write(&self, name: &str, out: &mut Out) -> io::Result<()> {
        self.iter().try_for_each(|item| item.write(name, out))
    }
}

impl<T: Item> Field for Vec<T> {
    fn read<R: BufRead>(
        &mut self,
        name: &'static str,
        x: &mut Xml<R>,
        extra: &mut Extra,
    ) -> Result<(), Error> {
        self.extend(T::read(name, x, extra)?);
        Ok(())
    }
    fn write(&self, name: &str, out: &mut Out) -> io::Result<()> {
        self.iter().try_for_each(|item| item.write(name, out))
    }
}

/// Reads a list in an element of its own, such as `EstimatedCalls` with many `EstimatedCall`.
fn read_list<T: Item, R: BufRead>(
    list: &mut Vec<T>,
    (outer, inner): (&'static str, &'static str),
    x: &mut Xml<R>,
    extra: &mut Extra,
) -> Result<(), Error> {
    // What is not an item stays in an element with the name of the list.
    let mut rest = Extra { attributes: std::mem::take(&mut x.attributes), elements: vec![] };
    let mut any = false;
    if !list.is_empty() {
        x.report(Kind::Repeated, "", "", "");
    }
    x.text.clear();
    loop {
        match x.next()? {
            Token::Start if x.siri && x.name() == inner => {
                list.extend(T::read(inner, x, &mut rest)?);
                any = true;
            }
            Token::Start => {
                x.report(Kind::UnknownElement, "", "", "");
                rest.elements.push(x.element()?);
            }
            Token::Text => stray(x),
            Token::End | Token::Eof => break,
        }
        x.text.clear();
    }
    if !any {
        x.report(Kind::Missing, &format!("{outer}/{inner}"), "", "");
    }
    if !any || !rest.is_empty() {
        extra.elements.push(Element {
            name: outer.to_owned(),
            namespace: None,
            attributes: rest.attributes,
            children: rest.elements.into_iter().map(Content::Element).collect(),
        });
    }
    Ok(())
}

/// Writes a list, with the attributes and further content that `extra` holds for it.
fn write_list<T: Item>(
    list: &[T],
    (outer, inner): (&str, &str),
    extra: &Extra,
    out: &mut Out,
) -> io::Result<bool> {
    if list.is_empty() {
        return Ok(false);
    }
    let rest = extra.elements.iter().find(|e| e.namespace.is_none() && e.name == outer);
    out.start(outer, rest.map_or(&[], |e| &e.attributes))?;
    list.iter().try_for_each(|item| item.write(inner, out))?;
    out.content(rest.map_or(&[], |e| &e.children))?;
    out.end(outer);
    Ok(rest.is_some())
}

/// One typed structure, for the files that are generated from the model.
#[doc(hidden)]
#[derive(Debug)]
pub struct Description {
    pub name: &'static str,
    pub doc: &'static str,
    pub elements: Vec<&'static str>,
    /// Field, type, element, documentation.
    pub fields: Vec<[&'static str; 4]>,
}

macro_rules! read_field {
    ($self:ident, $x:ident, $field:ident, $name:literal) => {
        Field::read(&mut $self.$field, $name, $x, &mut $self.extra)
    };
    ($self:ident, $x:ident, $field:ident, $name:literal, $inner:literal) => {
        read_list(&mut $self.$field, ($name, $inner), $x, &mut $self.extra)
    };
}

macro_rules! write_field {
    ($self:ident, $out:ident, $field:ident, $name:literal) => {
        Field::write(&$self.$field, $name, $out).map(|()| false)
    };
    ($self:ident, $out:ident, $field:ident, $name:literal, $inner:literal) => {
        write_list(&$self.$field, ($name, $inner), &$self.extra, $out)
    };
}

/// Declares typed structures: `Name ["Element": TABLE, …] { field: Type = "Element" / "Inner", … }`. After
/// `examined by` stands the function of [`plausible`] for it.
macro_rules! nodes {
    ($(
        $(#[doc = $doc:literal])+
        $name:ident $(($named:ident))? $(examined by $examine:ident)? [$($element:literal: $table:ident),+] {
            $($(#[doc = $fdoc:literal])+ $field:ident: $t:ty = $child:literal $(/ $inner:literal)?,)+
        }
    )+) => {
        $(
            $(#[doc = $doc])+
            #[derive(Clone, Debug, Default, PartialEq)]
            pub struct $name {
                $(/// Name of the element.
                pub $named: String,)?
                $($(#[doc = $fdoc])+ pub $field: $t,)+
                /// What has no field, and values that could not be read.
                pub extra: Extra,
            }

            impl Node for $name {
                const FIELDS: &'static [&'static str] = &[$($child),+];
                const SHAPES: &'static [Shape] = &[$(shape($element, &order::$table, Self::FIELDS)),+];
                fn child<R: BufRead>(&mut self, x: &mut Xml<R>) -> Result<bool, Error> {
                    match x.name() {
                        $($child => read_field!(self, x, $field, $child $(, $inner)?)?,)+
                        _ => return Ok(false),
                    }
                    Ok(true)
                }
                fn put(&self, name: &str, out: &mut Out) -> io::Result<bool> {
                    match name {
                        $($child => write_field!(self, out, $field, $child $(, $inner)?),)+
                        _ => Ok(false),
                    }
                }
                fn extra(&self) -> &Extra {
                    &self.extra
                }
                fn extra_mut(&mut self) -> &mut Extra {
                    &mut self.extra
                }
                $(fn examine<R: BufRead>(&self, name: &str, x: &mut Xml<R>) {
                    plausible::$examine(self, name, x);
                })?
            }

            impl Item for $name {
                fn read<R: BufRead>(name: &'static str, x: &mut Xml<R>, _: &mut Extra) -> Result<Option<Self>, Error> {
                    read_node(name, x).map(Some)
                }
                fn write(&self, name: &str, out: &mut Out) -> io::Result<()> {
                    write_node(self, name, out)
                }
            }
        )+

        /// Every typed structure, for the generated reference.
        #[doc(hidden)]
        pub fn describe() -> Vec<Description> {
            vec![$(Description {
                name: stringify!($name),
                doc: concat!($($doc, "\n"),+),
                elements: vec![$($element),+],
                fields: vec![$([
                    stringify!($field),
                    stringify!($t),
                    concat!($child $(, "/", $inner)?),
                    concat!($($fdoc),+),
                ]),+],
            }),+]
        }
    };
}

nodes! {
    /// A delivery of one service. It comes before its records and says whether the producer could answer.
    Delivery (name) ["Delivery": ESTIMATED_TIMETABLE_DELIVERY] {
        /// When the delivery was made.
        response_timestamp: Option<Timestamp> = "ResponseTimestamp",
        /// The request it answers.
        request_message_ref: Option<String> = "RequestMessageRef",
        /// Who asked.
        subscriber_ref: Option<String> = "SubscriberRef",
        /// The subscription it belongs to.
        subscription_ref: Option<String> = "SubscriptionRef",
        /// `false` when the producer could not answer; `extra` then holds `ErrorCondition`, and a finding has its text.
        status: Option<bool> = "Status",
        /// How long the data hold.
        valid_until: Option<Timestamp> = "ValidUntil",
        /// How often it makes sense to ask.
        shortest_possible_cycle: Option<Duration> = "ShortestPossibleCycle",
        /// Language of texts that do not state theirs.
        default_language: Option<String> = "DefaultLanguage",
    }

    /// A group of records inside a delivery: `EstimatedJourneyVersionFrame` or `Situations`.
    Frame (name) ["EstimatedJourneyVersionFrame": ESTIMATED_JOURNEY_VERSION_FRAME, "Situations": SITUATIONS] {
        /// When the producer recorded the journeys.
        recorded_at_time: Option<Timestamp> = "RecordedAtTime",
        /// Version of the timetable the journeys belong to.
        version_ref: Option<String> = "VersionRef",
    }

    /// A journey: `EstimatedVehicleJourney`, or the `MonitoredVehicleJourney` of a vehicle.
    Journey examined by journey ["EstimatedVehicleJourney": ESTIMATED_VEHICLE_JOURNEY, "MonitoredVehicleJourney": MONITORED_VEHICLE_JOURNEY] {
        /// When these data were recorded.
        recorded_at_time: Option<Timestamp> = "RecordedAtTime",
        /// Line.
        line_ref: Option<String> = "LineRef",
        /// Direction.
        direction_ref: Option<String> = "DirectionRef",
        /// Journey in the timetable, with its day.
        framed_vehicle_journey_ref: Option<FramedJourneyRef> = "FramedVehicleJourneyRef",
        /// Journey on its day.
        dated_vehicle_journey_ref: Option<String> = "DatedVehicleJourneyRef",
        /// Code of a journey that is not in the timetable.
        estimated_vehicle_journey_code: Option<String> = "EstimatedVehicleJourneyCode",
        /// Whether the journey was added to the timetable.
        extra_journey: Option<bool> = "ExtraJourney",
        /// Whether the journey is cancelled, or no longer cancelled.
        cancellation: Option<bool> = "Cancellation",
        /// Journey pattern.
        journey_pattern_ref: Option<String> = "JourneyPatternRef",
        /// Modes of transport.
        vehicle_mode: Vec<VehicleMode> = "VehicleMode",
        /// Route.
        route_ref: Option<String> = "RouteRef",
        /// Line as passengers know it.
        published_line_name: Vec<Text> = "PublishedLineName",
        /// Direction as passengers know it.
        direction_name: Vec<Text> = "DirectionName",
        /// First stop.
        origin_ref: Option<String> = "OriginRef",
        /// Name of the first stop.
        origin_name: Vec<Text> = "OriginName",
        /// Last stop.
        destination_ref: Option<String> = "DestinationRef",
        /// Name of the last stop.
        destination_name: Vec<Text> = "DestinationName",
        /// Operator.
        operator_ref: Option<String> = "OperatorRef",
        /// Product category.
        product_category_ref: Option<String> = "ProductCategoryRef",
        /// Features of the service.
        service_feature_ref: Vec<String> = "ServiceFeatureRef",
        /// Features of the vehicle, such as a low floor.
        vehicle_feature_ref: Vec<String> = "VehicleFeatureRef",
        /// Name of the journey, such as a train number.
        vehicle_journey_name: Vec<Text> = "VehicleJourneyName",
        /// Notes for passengers.
        journey_note: Vec<Text> = "JourneyNote",
        /// Planned departure at the first stop.
        origin_aimed_departure_time: Option<Timestamp> = "OriginAimedDepartureTime",
        /// Planned arrival at the last stop.
        destination_aimed_arrival_time: Option<Timestamp> = "DestinationAimedArrivalTime",
        /// Whether live data are available.
        monitored: Option<bool> = "Monitored",
        /// Whether the vehicle is in congestion.
        in_congestion: Option<bool> = "InCongestion",
        /// Whether the prediction cannot be relied on.
        prediction_inaccurate: Option<bool> = "PredictionInaccurate",
        /// System the data come from.
        data_source: Option<String> = "DataSource",
        /// Where the vehicle is.
        vehicle_location: Option<Location> = "VehicleLocation",
        /// When it was there.
        location_recorded_at_time: Option<Timestamp> = "LocationRecordedAtTime",
        /// Direction of travel in degrees from north, clockwise.
        bearing: Option<f64> = "Bearing",
        /// How well the vehicle gets on.
        progress_rate: Option<ProgressRate> = "ProgressRate",
        /// Speed in metres a second, unless agreed otherwise.
        velocity: Option<u32> = "Velocity",
        /// How full the vehicle is.
        occupancy: Option<Occupancy> = "Occupancy",
        /// Delay; negative when early.
        delay: Option<Duration> = "Delay",
        /// How the journey is going.
        vehicle_status: Option<VehicleStatus> = "VehicleStatus",
        /// Block the vehicle works.
        block_ref: Option<String> = "BlockRef",
        /// In vehicle monitoring the journey, without its day. In an estimated timetable the planned journey
        /// that this one stands for.
        vehicle_journey_ref: Option<String> = "VehicleJourneyRef",
        /// Vehicle.
        vehicle_ref: Option<String> = "VehicleRef",
        /// Calls already made, in an estimated timetable.
        recorded_calls: Vec<Call> = "RecordedCalls" / "RecordedCall",
        /// Calls still to be made, in an estimated timetable.
        estimated_calls: Vec<Call> = "EstimatedCalls" / "EstimatedCall",
        /// Calls already made, in vehicle monitoring.
        previous_calls: Vec<Call> = "PreviousCalls" / "PreviousCall",
        /// The call the vehicle is at or comes to next, in vehicle monitoring.
        monitored_call: Option<Call> = "MonitoredCall",
        /// Calls after that one, in vehicle monitoring.
        onward_calls: Vec<Call> = "OnwardCalls" / "OnwardCall",
        /// Whether the calls are all calls of the journey. Unless `true`, a call you know from an earlier
        /// message and miss here is unchanged, not gone.
        is_complete_stop_sequence: Option<bool> = "IsCompleteStopSequence",
    }

    /// A journey at a stop.
    Call examined by call [
        "EstimatedCall": ESTIMATED_CALL, "RecordedCall": RECORDED_CALL, "PreviousCall": PREVIOUS_CALL,
        "MonitoredCall": MONITORED_CALL, "OnwardCall": ONWARD_CALL
    ] {
        /// Stop.
        stop_point_ref: Option<String> = "StopPointRef",
        /// Which visit to this stop within the journey, from 1.
        visit_number: Option<u32> = "VisitNumber",
        /// Position in the journey, from 1.
        order: Option<u32> = "Order",
        /// Name of the stop.
        stop_point_name: Vec<Text> = "StopPointName",
        /// Whether the call was added to the timetable.
        extra_call: Option<bool> = "ExtraCall",
        /// Whether the call is cancelled, or no longer cancelled.
        cancellation: Option<bool> = "Cancellation",
        /// Whether the prediction cannot be relied on.
        prediction_inaccurate: Option<bool> = "PredictionInaccurate",
        /// How full the vehicle is.
        occupancy: Option<Occupancy> = "Occupancy",
        /// Whether the vehicle is at the stop.
        vehicle_at_stop: Option<bool> = "VehicleAtStop",
        /// Whether it stops only on request.
        request_stop: Option<bool> = "RequestStop",
        /// Destination on the sign of the vehicle.
        destination_display: Vec<Text> = "DestinationDisplay",
        /// Notes for passengers.
        call_note: Vec<Text> = "CallNote",
        /// Situations that affect the call.
        situation_ref: Vec<SituationRef> = "SituationRef",
        /// Planned arrival.
        aimed_arrival_time: Option<Timestamp> = "AimedArrivalTime",
        /// Arrival as it happened.
        actual_arrival_time: Option<Timestamp> = "ActualArrivalTime",
        /// Predicted arrival.
        expected_arrival_time: Option<Timestamp> = "ExpectedArrivalTime",
        /// How good the prediction is.
        expected_arrival_prediction_quality: Option<PredictionQuality> = "ExpectedArrivalPredictionQuality",
        /// How the arrival is going.
        arrival_status: Option<CallStatus> = "ArrivalStatus",
        /// Platform of arrival.
        arrival_platform_name: Option<Text> = "ArrivalPlatformName",
        /// Whether passengers may leave the vehicle.
        arrival_boarding_activity: Option<ArrivalBoardingActivity> = "ArrivalBoardingActivity",
        /// Planned and actual quay of arrival.
        arrival_stop_assignment: Vec<StopAssignment> = "ArrivalStopAssignment",
        /// Planned departure.
        aimed_departure_time: Option<Timestamp> = "AimedDepartureTime",
        /// Departure as it happened.
        actual_departure_time: Option<Timestamp> = "ActualDepartureTime",
        /// Predicted departure.
        expected_departure_time: Option<Timestamp> = "ExpectedDepartureTime",
        /// How good the prediction is.
        expected_departure_prediction_quality: Option<PredictionQuality> = "ExpectedDeparturePredictionQuality",
        /// How the departure is going.
        departure_status: Option<CallStatus> = "DepartureStatus",
        /// Platform of departure.
        departure_platform_name: Option<Text> = "DeparturePlatformName",
        /// Whether passengers may board.
        departure_boarding_activity: Option<DepartureBoardingActivity> = "DepartureBoardingActivity",
        /// Planned and actual quay of departure.
        departure_stop_assignment: Vec<StopAssignment> = "DepartureStopAssignment",
    }

    /// A journey of the timetable on one day.
    FramedJourneyRef ["FramedVehicleJourneyRef": FRAMED_VEHICLE_JOURNEY_REF] {
        /// The day, or another frame the reference is unique in.
        data_frame_ref: Option<String> = "DataFrameRef",
        /// The journey.
        dated_vehicle_journey_ref: Option<String> = "DatedVehicleJourneyRef",
    }

    /// A place in WGS 84 coordinates, unless `extra` holds `Coordinates` or `srsName` says otherwise.
    Location examined by location ["Location": LOCATION] {
        /// Degrees east.
        longitude: Option<f64> = "Longitude",
        /// Degrees north.
        latitude: Option<f64> = "Latitude",
    }

    /// Which quay a vehicle uses.
    StopAssignment ["StopAssignment": STOP_ASSIGNMENT] {
        /// Planned quay.
        aimed_quay_ref: Option<String> = "AimedQuayRef",
        /// Name of the planned quay.
        aimed_quay_name: Vec<Text> = "AimedQuayName",
        /// Predicted quay.
        expected_quay_ref: Option<String> = "ExpectedQuayRef",
        /// Name of the predicted quay.
        expected_quay_name: Vec<Text> = "ExpectedQuayName",
        /// Quay that was used.
        actual_quay_ref: Option<String> = "ActualQuayRef",
        /// Name of the quay that was used.
        actual_quay_name: Vec<Text> = "ActualQuayName",
    }

    /// How good a prediction is.
    PredictionQuality ["PredictionQuality": PREDICTION_QUALITY] {
        /// How reliable it is.
        prediction_level: Option<QualityIndex> = "PredictionLevel",
        /// Share of vehicles inside the limits.
        percentile: Option<f64> = "Percentile",
        /// Earliest time.
        lower_time_limit: Option<Timestamp> = "LowerTimeLimit",
        /// Latest time.
        higher_time_limit: Option<Timestamp> = "HigherTimeLimit",
    }

    /// Where a vehicle is and how its journey is going: `VehicleActivity`.
    Vehicle ["VehicleActivity": VEHICLE_ACTIVITY] {
        /// When these data were recorded.
        recorded_at_time: Option<Timestamp> = "RecordedAtTime",
        /// Identifier of this message.
        item_identifier: Option<String> = "ItemIdentifier",
        /// How long the data hold.
        valid_until_time: Option<Timestamp> = "ValidUntilTime",
        /// Group of vehicles it was asked for.
        vehicle_monitoring_ref: Option<String> = "VehicleMonitoringRef",
        /// Way between two stops.
        progress_between_stops: Option<ProgressBetweenStops> = "ProgressBetweenStops",
        /// The journey, with the location of the vehicle.
        monitored_vehicle_journey: Option<Journey> = "MonitoredVehicleJourney",
    }

    /// How far a vehicle is between two stops.
    ProgressBetweenStops ["ProgressBetweenStops": PROGRESS_BETWEEN_STOPS] {
        /// Distance between the stops in metres.
        link_distance: Option<f64> = "LinkDistance",
        /// Share of it that is done, in percent.
        percentage: Option<f64> = "Percentage",
    }

    /// A disruption or another event: `PtSituationElement`.
    Situation ["PtSituationElement": PT_SITUATION_ELEMENT] {
        /// When it was first recorded.
        creation_time: Option<Timestamp> = "CreationTime",
        /// Country of the participant.
        country_ref: Option<String> = "CountryRef",
        /// System that numbers the situation.
        participant_ref: Option<String> = "ParticipantRef",
        /// Number of the situation, unique for the participant.
        situation_number: Option<String> = "SituationNumber",
        /// Version of the situation.
        version: Option<u64> = "Version",
        /// Related situations.
        references: Vec<RelatedSituation> = "References" / "RelatedToRef",
        /// Where the information comes from.
        source: Option<SituationSource> = "Source",
        /// When this version was made.
        versioned_at_time: Option<Timestamp> = "VersionedAtTime",
        /// Where the situation is in its life.
        progress: Option<SituationProgress> = "Progress",
        /// When the situation holds.
        validity_period: Vec<Period> = "ValidityPeriod",
        /// When it should be published.
        publication_window: Vec<Period> = "PublicationWindow",
        /// Cause, since SIRI 2.1. See [`Situation::reason`].
        alert_cause: Option<String> = "AlertCause",
        /// Cause of another kind.
        miscellaneous_reason: Option<String> = "MiscellaneousReason",
        /// Cause that lies with staff.
        personnel_reason: Option<String> = "PersonnelReason",
        /// Cause that lies with equipment.
        equipment_reason: Option<String> = "EquipmentReason",
        /// Cause that lies with weather or surroundings.
        environment_reason: Option<String> = "EnvironmentReason",
        /// No cause given.
        undefined_reason: Option<String> = "UndefinedReason",
        /// Cause in words.
        reason_name: Vec<Text> = "ReasonName",
        /// How severe it is.
        severity: Option<Severity> = "Severity",
        /// Rank among situations; a small number comes first.
        priority: Option<u32> = "Priority",
        /// Whom it is meant for.
        audience: Option<Audience> = "Audience",
        /// What it is about.
        scope_type: Option<ScopeType> = "ScopeType",
        /// Kind of report.
        report_type: Option<ReportType> = "ReportType",
        /// Whether it was planned.
        planned: Option<bool> = "Planned",
        /// Keywords, separated by spaces.
        keywords: Option<String> = "Keywords",
        /// Language of texts that do not state theirs.
        language: Option<String> = "Language",
        /// Headline.
        summary: Vec<Text> = "Summary",
        /// Text.
        description: Vec<Text> = "Description",
        /// More text.
        detail: Vec<Text> = "Detail",
        /// What passengers should do.
        advice: Vec<Text> = "Advice",
        /// Links to more information.
        info_links: Vec<InfoLink> = "InfoLinks" / "InfoLink",
        /// What is affected.
        affects: Option<Affects> = "Affects",
        /// What it does to the service.
        consequences: Vec<Consequence> = "Consequences" / "Consequence",
        /// Texts made for channels and places, as VDV 736 uses them.
        publishing_actions: Option<PublishingActions> = "PublishingActions",
    }

    /// Reference to a situation.
    SituationRef ["SituationRef": SITUATION_REF] {
        /// The number alone.
        situation_simple_ref: Option<String> = "SituationSimpleRef",
        /// Number with participant.
        situation_full_ref: Option<SituationFullRef> = "SituationFullRef",
    }

    /// Number of a situation together with the participant that gave it.
    SituationFullRef ["SituationFullRef": SITUATION_FULL_REF] {
        /// Participant.
        participant_ref: Option<String> = "ParticipantRef",
        /// Number.
        situation_number: Option<String> = "SituationNumber",
        /// Version.
        version: Option<u64> = "Version",
    }

    /// A situation that belongs to another.
    RelatedSituation ["RelatedToRef": RELATED_TO_REF] {
        /// When it was first recorded.
        creation_time: Option<Timestamp> = "CreationTime",
        /// Participant.
        participant_ref: Option<String> = "ParticipantRef",
        /// Number.
        situation_number: Option<String> = "SituationNumber",
        /// Version.
        version: Option<u64> = "Version",
        /// How the two belong together.
        related_as: Option<String> = "RelatedAs",
    }

    /// Where the information about a situation comes from.
    SituationSource ["Source": SOURCE] {
        /// How it became known.
        source_type: Option<SourceType> = "SourceType",
        /// Name of the source.
        name: Option<Text> = "Name",
    }

    /// A span with an open or fixed end.
    Period examined by period ["Period": PERIOD] {
        /// Begin.
        start_time: Option<Timestamp> = "StartTime",
        /// End; `None` is open.
        end_time: Option<Timestamp> = "EndTime",
        /// What an open end means.
        end_time_status: Option<EndTimeStatus> = "EndTimeStatus",
    }

    /// A link for passengers.
    InfoLink ["InfoLink": INFO_LINK] {
        /// Address.
        uri: Option<String> = "Uri",
        /// Text to show.
        label: Vec<Text> = "Label",
    }

    /// What a situation affects.
    Affects ["Affects": AFFECTS] {
        /// Operators.
        operators: Option<Operators> = "Operators",
        /// Networks with their lines.
        networks: Vec<AffectedNetwork> = "Networks" / "AffectedNetwork",
        /// Stops.
        stop_points: Vec<AffectedStopPoint> = "StopPoints" / "AffectedStopPoint",
        /// Stations.
        stop_places: Vec<AffectedStopPlace> = "StopPlaces" / "AffectedStopPlace",
        /// Journeys.
        vehicle_journeys: Vec<AffectedVehicleJourney> = "VehicleJourneys" / "AffectedVehicleJourney",
    }

    /// Operators that are affected.
    Operators ["Operators": OPERATORS] {
        /// The operators.
        affected_operator: Vec<AffectedOperator> = "AffectedOperator",
    }

    /// An operator that is affected.
    AffectedOperator ["AffectedOperator": AFFECTED_OPERATOR] {
        /// Operator.
        operator_ref: Option<String> = "OperatorRef",
        /// Its name.
        operator_name: Vec<Text> = "OperatorName",
    }

    /// A network that is affected.
    AffectedNetwork ["AffectedNetwork": AFFECTED_NETWORK] {
        /// Operators.
        affected_operator: Vec<AffectedOperator> = "AffectedOperator",
        /// Network.
        network_ref: Option<String> = "NetworkRef",
        /// Its name.
        network_name: Vec<Text> = "NetworkName",
        /// Mode of transport.
        vehicle_mode: Option<VehicleMode> = "VehicleMode",
        /// Lines.
        affected_line: Vec<AffectedLine> = "AffectedLine",
    }

    /// A line that is affected.
    AffectedLine ["AffectedLine": AFFECTED_LINE] {
        /// Operators.
        affected_operator: Vec<AffectedOperator> = "AffectedOperator",
        /// Line.
        line_ref: Option<String> = "LineRef",
        /// Line as passengers know it.
        published_line_name: Vec<Text> = "PublishedLineName",
        /// Destinations that are affected.
        destinations: Vec<AffectedStopPoint> = "Destinations",
        /// Directions that are affected.
        direction: Vec<Direction> = "Direction",
        /// Routes that are affected.
        routes: Vec<AffectedRoute> = "Routes" / "AffectedRoute",
        /// Stops of the line that are affected.
        stop_points: Vec<AffectedStopPoint> = "StopPoints" / "AffectedStopPoint",
    }

    /// A direction of a line.
    Direction ["Direction": DIRECTION] {
        /// Direction.
        direction_ref: Option<String> = "DirectionRef",
        /// Its name.
        direction_name: Vec<Text> = "DirectionName",
    }

    /// A route that is affected.
    AffectedRoute ["AffectedRoute": AFFECTED_ROUTE] {
        /// Route.
        route_ref: Option<String> = "RouteRef",
        /// Directions.
        direction: Vec<Direction> = "Direction",
        /// Stops of the route.
        stop_points: Option<RouteStopPoints> = "StopPoints",
    }

    /// Stops of a route. Projections between them are in `extra` and lose their place among the stops.
    RouteStopPoints ["StopPoints": ROUTE_STOP_POINTS] {
        /// Whether only the listed stops are affected.
        affected_only: Option<bool> = "AffectedOnly",
        /// The stops.
        affected_stop_point: Vec<AffectedStopPoint> = "AffectedStopPoint",
    }

    /// A stop that is affected.
    AffectedStopPoint ["AffectedStopPoint": AFFECTED_STOP_POINT] {
        /// Stop.
        stop_point_ref: Option<String> = "StopPointRef",
        /// Its name.
        stop_point_name: Vec<Text> = "StopPointName",
        /// Where it is.
        location: Option<Location> = "Location",
        /// Which use of the stop is affected.
        stop_condition: Vec<StopCondition> = "StopCondition",
    }

    /// A station that is affected.
    AffectedStopPlace ["AffectedStopPlace": AFFECTED_STOP_PLACE] {
        /// Station.
        stop_place_ref: Option<String> = "StopPlaceRef",
        /// Its name.
        stop_place_name: Vec<Text> = "StopPlaceName",
        /// Town or area it belongs to.
        place_name: Vec<Text> = "PlaceName",
    }

    /// A journey that is affected.
    AffectedVehicleJourney ["AffectedVehicleJourney": AFFECTED_VEHICLE_JOURNEY] {
        /// Journey in the timetable, with its day.
        framed_vehicle_journey_ref: Option<FramedJourneyRef> = "FramedVehicleJourneyRef",
        /// Journeys in the timetable, without their day.
        vehicle_journey_ref: Vec<String> = "VehicleJourneyRef",
        /// Journeys on their day.
        dated_vehicle_journey_ref: Vec<String> = "DatedVehicleJourneyRef",
        /// Names of the journey.
        journey_name: Vec<Text> = "JourneyName",
        /// Operator.
        operator: Option<AffectedOperator> = "Operator",
        /// Line.
        line_ref: Option<String> = "LineRef",
        /// Line as passengers know it.
        published_line_name: Vec<Text> = "PublishedLineName",
        /// Routes, with the stops that are affected.
        route: Vec<AffectedRoute> = "Route",
        /// Planned departure at the first stop.
        origin_aimed_departure_time: Option<Timestamp> = "OriginAimedDepartureTime",
    }

    /// What a situation does to the service.
    Consequence ["Consequence": CONSEQUENCE] {
        /// When.
        period: Vec<Period> = "Period",
        /// What happens.
        condition: Vec<ServiceCondition> = "Condition",
        /// How severe it is.
        severity: Option<Severity> = "Severity",
        /// What is affected.
        affects: Option<Affects> = "Affects",
        /// Whether journey planners should avoid it.
        blocking: Option<Blocking> = "Blocking",
        /// Expected delays.
        delays: Option<Delays> = "Delays",
    }

    /// Whether systems should stop offering the service.
    Blocking ["Blocking": BLOCKING] {
        /// Journey planners.
        journey_planner: Option<bool> = "JourneyPlanner",
        /// Live information.
        real_time: Option<bool> = "RealTime",
    }

    /// Delays to expect.
    Delays ["Delays": DELAYS] {
        /// Band of delays.
        delay_band: Option<String> = "DelayBand",
        /// Kind of delays.
        delay_type: Option<String> = "DelayType",
        /// Additional time.
        delay: Option<Duration> = "Delay",
    }

    /// What to publish about a situation. Actions for single channels are in `extra`.
    PublishingActions ["PublishingActions": PUBLISHING_ACTIONS] {
        /// The actions.
        publishing_action: Vec<PublishingAction> = "PublishingAction",
    }

    /// Texts for one scope, since SIRI 2.1.
    PublishingAction ["PublishingAction": PUBLISHING_ACTION] {
        /// Where to publish.
        publish_at_scope: Option<PublishAtScope> = "PublishAtScope",
        /// What to publish.
        passenger_information_action: Vec<PassengerInformationAction> = "PassengerInformationAction",
    }

    /// Where to publish.
    PublishAtScope ["PublishAtScope": PUBLISH_AT_SCOPE] {
        /// Kind of place.
        scope_type: Option<ScopeType> = "ScopeType",
        /// The places.
        affects: Option<Affects> = "Affects",
    }

    /// Information for passengers in one place and time.
    PassengerInformationAction ["PassengerInformationAction": PASSENGER_INFORMATION_ACTION] {
        /// When to publish.
        publication_window: Vec<Period> = "PublicationWindow",
        /// Identifier of the action.
        action_ref: Option<String> = "ActionRef",
        /// When it was recorded.
        recorded_at_time: Option<Timestamp> = "RecordedAtTime",
        /// Version.
        version: Option<u64> = "Version",
        /// Who publishes.
        owner_ref: Option<String> = "OwnerRef",
        /// Where the passengers are.
        perspective: Vec<Perspective> = "Perspective",
        /// The texts, one for each size.
        textual_content: Vec<TextualContent> = "TextualContent",
    }

    /// Texts of one size. Every list holds one text for each language.
    TextualContent ["TextualContent": TEXTUAL_CONTENT] {
        /// Size, such as `S`, `M` or `L`.
        textual_content_size: Option<String> = "TextualContentSize",
        /// Headline.
        summary_content: Vec<Text> = "SummaryContent" / "SummaryText",
        /// Cause.
        reason_content: Vec<Text> = "ReasonContent" / "ReasonText",
        /// Descriptions.
        description_content: Vec<DescriptionContent> = "DescriptionContent",
        /// Consequences.
        consequence_content: Vec<ConsequenceContent> = "ConsequenceContent",
        /// What passengers should do.
        recommendation_content: Vec<RecommendationContent> = "RecommendationContent",
        /// How long it lasts.
        duration_content: Vec<Text> = "DurationContent" / "DurationText",
        /// Remarks.
        remark_content: Vec<RemarkContent> = "RemarkContent",
        /// Links.
        info_link: Vec<InfoLink> = "InfoLink",
    }

    /// A description.
    DescriptionContent ["DescriptionContent": DESCRIPTION_CONTENT] {
        /// The text.
        description_text: Vec<Text> = "DescriptionText",
        /// Rank, from 1.
        description_priority: Option<u32> = "DescriptionPriority",
    }

    /// A consequence in words.
    ConsequenceContent ["ConsequenceContent": CONSEQUENCE_CONTENT] {
        /// The text.
        consequence_text: Vec<Text> = "ConsequenceText",
        /// Rank, from 1.
        consequence_priority: Option<u32> = "ConsequencePriority",
    }

    /// A recommendation.
    RecommendationContent ["RecommendationContent": RECOMMENDATION_CONTENT] {
        /// The text.
        recommendation_text: Vec<Text> = "RecommendationText",
        /// Rank, from 1.
        recommendation_priority: Option<u32> = "RecommendationPriority",
    }

    /// A remark.
    RemarkContent ["RemarkContent": REMARK_CONTENT] {
        /// The text.
        remark: Vec<Text> = "Remark",
        /// Rank, from 1.
        remark_priority: Option<u32> = "RemarkPriority",
    }
}

/// Which time of a call applies.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum TimeSource {
    /// It happened.
    Actual,
    /// It is predicted.
    Expected,
    /// It is planned; the producer says nothing newer.
    Aimed,
}

impl TimeSource {
    /// `actual`, `expected` or `aimed`.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Actual => "actual",
            Self::Expected => "expected",
            Self::Aimed => "aimed",
        }
    }
}

/// When a vehicle arrives or departs, and how that is known.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct CallTime {
    /// The time.
    pub time: Timestamp,
    /// How it is known.
    pub source: TimeSource,
    /// Seconds after the planned time; negative when early. `None` without a planned time, and when the
    /// producer says nothing but the planned time: that is no news, not "on time".
    pub delay_seconds: Option<i64>,
}

fn call_time(
    actual: Option<Timestamp>,
    expected: Option<Timestamp>,
    aimed: Option<Timestamp>,
) -> Option<CallTime> {
    let news = actual.map(|t| (t, TimeSource::Actual)).or(expected.map(|t| (t, TimeSource::Expected)));
    let (time, source) = news.or(aimed.map(|t| (t, TimeSource::Aimed)))?;
    let delay_seconds = news.and(aimed).map(|a| time.seconds_since(a));
    Some(CallTime { time, source, delay_seconds })
}

impl Header {
    /// The header of a `ServiceDelivery` of this version of SIRI, made at this time.
    pub fn new(version: impl Into<String>, response_timestamp: Timestamp) -> Self {
        Self {
            version: Some(version.into()),
            message: Some("ServiceDelivery".into()),
            response_timestamp: Some(response_timestamp),
            ..Self::default()
        }
    }
}

impl Delivery {
    fn new(name: &str, response_timestamp: Timestamp) -> Self {
        Self { name: name.into(), response_timestamp: Some(response_timestamp), ..Self::default() }
    }

    /// A delivery for journeys, made at this time. Its records need a [`Frame::journeys`].
    pub fn estimated_timetable(response_timestamp: Timestamp) -> Self {
        Self::new("EstimatedTimetableDelivery", response_timestamp)
    }

    /// A delivery for vehicles, made at this time.
    pub fn vehicle_monitoring(response_timestamp: Timestamp) -> Self {
        Self::new("VehicleMonitoringDelivery", response_timestamp)
    }

    /// A delivery for situations, made at this time. Its records need a [`Frame::situations`].
    pub fn situation_exchange(response_timestamp: Timestamp) -> Self {
        Self::new("SituationExchangeDelivery", response_timestamp)
    }
}

impl Frame {
    /// The frame around journeys that were recorded at this time.
    pub fn journeys(recorded_at_time: Timestamp) -> Self {
        Self {
            name: "EstimatedJourneyVersionFrame".into(),
            recorded_at_time: Some(recorded_at_time),
            ..Self::default()
        }
    }

    /// The frame around situations.
    pub fn situations() -> Self {
        Self { name: "Situations".into(), ..Self::default() }
    }
}

impl Call {
    /// When the vehicle arrives: the actual time, else the expected, else the aimed one.
    ///
    /// It does not look at cancellations; ask [`is_cancelled`](Self::is_cancelled) and the journey.
    pub fn arrival(&self) -> Option<CallTime> {
        call_time(self.actual_arrival_time, self.expected_arrival_time, self.aimed_arrival_time)
    }

    /// When the vehicle departs: the actual time, else the expected, else the aimed one.
    ///
    /// It does not look at cancellations; ask [`is_cancelled`](Self::is_cancelled) and the journey.
    pub fn departure(&self) -> Option<CallTime> {
        call_time(self.actual_departure_time, self.expected_departure_time, self.aimed_departure_time)
    }

    /// Whether the call is cancelled as a whole: by its flag, or by the status of its arrival and departure.
    /// When only one of the two is cancelled, the vehicle still calls. At the first and the last stop there
    /// is only one.
    pub fn is_cancelled(&self) -> bool {
        // `None` when the producer says nothing about this side.
        let side = |status: &Option<CallStatus>, time: Option<CallTime>| match status {
            Some(status) => Some(*status == CallStatus::Cancelled),
            None => time.map(|_| false),
        };
        let arrival = side(&self.arrival_status, self.arrival());
        let departure = side(&self.departure_status, self.departure());
        let statuses = arrival.or(departure).is_some() && arrival != Some(false) && departure != Some(false);
        self.cancellation == Some(true) || statuses
    }
}

impl Journey {
    /// All calls in the order of the journey.
    pub fn calls(&self) -> impl Iterator<Item = &Call> {
        self.recorded_calls
            .iter()
            .chain(&self.estimated_calls)
            .chain(&self.previous_calls)
            .chain(&self.monitored_call)
            .chain(&self.onward_calls)
    }

    /// Whether the whole journey is cancelled: by its flag, or because all its calls are. The second counts
    /// only when the producer says that the calls are complete; else others may still be served.
    pub fn is_cancelled(&self) -> bool {
        let complete = self.is_complete_stop_sequence == Some(true) && self.calls().next().is_some();
        self.cancellation == Some(true) || complete && self.calls().all(Call::is_cancelled)
    }

    /// The reference to the journey, from whichever element the producer uses. Many producers use it again
    /// every day; it is then unique together with [`day`](Self::day).
    pub fn id(&self) -> Option<&str> {
        // There the last of these elements names another journey.
        let timetable = !self.recorded_calls.is_empty() || !self.estimated_calls.is_empty();
        self.framed_vehicle_journey_ref
            .as_ref()
            .and_then(|f| f.dated_vehicle_journey_ref.as_deref())
            .or(self.dated_vehicle_journey_ref.as_deref())
            .or(self.estimated_vehicle_journey_code.as_deref())
            .or(self.vehicle_journey_ref.as_deref().filter(|_| !timetable))
    }

    /// The day of the journey in the timetable, or another frame that [`id`](Self::id) is unique in.
    pub fn day(&self) -> Option<&str> {
        self.framed_vehicle_journey_ref.as_ref()?.data_frame_ref.as_deref()
    }
}

impl Situation {
    /// The code of the cause, from whichever element the producer uses. `None` also when the producer
    /// calls it undefined; `undefined_reason` and `reason_name` may then hold a text.
    pub fn reason(&self) -> Option<&str> {
        [
            &self.alert_cause,
            &self.miscellaneous_reason,
            &self.personnel_reason,
            &self.equipment_reason,
            &self.environment_reason,
        ]
        .into_iter()
        .find_map(|r| r.as_deref())
    }

    /// Whether the time is in one of the validity periods. A side that a period does not state is open, and
    /// a situation without periods is always valid.
    ///
    /// It does not look at `progress`: a situation can be closed before its period ends.
    pub fn is_valid_at(&self, time: Timestamp) -> bool {
        let within = |p: &Period| {
            p.start_time.is_none_or(|start| start <= time) && p.end_time.is_none_or(|end| time <= end)
        };
        self.validity_period.is_empty() || self.validity_period.iter().any(within)
    }
}

/// The message as a whole: what stands before the deliveries.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Header {
    /// Version of SIRI as stated on the root element.
    pub version: Option<String>,
    /// Further attributes of the root element.
    pub attributes: Vec<Attribute>,
    /// Name of the element below the root: `ServiceDelivery` when there are records, else a request, an
    /// answer or a notification. `None` when there is none.
    pub message: Option<String>,
    /// When the message was made. This field and those below are read from a `ServiceDelivery` only.
    pub response_timestamp: Option<Timestamp>,
    /// Who sends it.
    pub producer_ref: Option<String>,
    /// `false` when the producer could not answer.
    pub status: Option<bool>,
    /// Whether another message follows. The data are complete only after one without `true`.
    pub more_data: Option<bool>,
    /// What has no field, and values that could not be read.
    pub extra: Extra,
}

impl Node for Header {
    const FIELDS: &'static [&'static str] = &["ResponseTimestamp", "ProducerRef", "Status", "MoreData"];
    const SHAPES: &'static [Shape] = &[shape("ServiceDelivery", &order::SERVICE_DELIVERY, Self::FIELDS)];
    fn child<R: BufRead>(&mut self, x: &mut Xml<R>) -> Result<bool, Error> {
        match x.name() {
            "ResponseTimestamp" => read_field!(self, x, response_timestamp, "ResponseTimestamp")?,
            "ProducerRef" => read_field!(self, x, producer_ref, "ProducerRef")?,
            "Status" => read_field!(self, x, status, "Status")?,
            "MoreData" => read_field!(self, x, more_data, "MoreData")?,
            _ => return Ok(false),
        }
        Ok(true)
    }
    fn put(&self, name: &str, out: &mut Out) -> io::Result<bool> {
        match name {
            "ResponseTimestamp" => write_field!(self, out, response_timestamp, "ResponseTimestamp"),
            "ProducerRef" => write_field!(self, out, producer_ref, "ProducerRef"),
            "Status" => write_field!(self, out, status, "Status"),
            "MoreData" => write_field!(self, out, more_data, "MoreData"),
            _ => Ok(false),
        }
    }
    fn extra(&self) -> &Extra {
        &self.extra
    }
    fn extra_mut(&mut self) -> &mut Extra {
        &mut self.extra
    }
}
