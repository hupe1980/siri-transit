//! Values that are valid each and cannot be right together. The rules need no clock and compare only what the
//! producer says about the same thing: an actual time after an expected one is no contradiction.

use std::io::BufRead;

use crate::{
    Timestamp,
    finding::Kind,
    model::{Call, Journey, Location, Period},
    xml::Xml,
};

/// Arrival, departure and the names of their elements, for each source.
fn times(call: &Call) -> [(Option<Timestamp>, Option<Timestamp>, [&'static str; 2]); 3] {
    [
        (call.aimed_arrival_time, call.aimed_departure_time, ["AimedArrivalTime", "AimedDepartureTime"]),
        (
            call.expected_arrival_time,
            call.expected_departure_time,
            ["ExpectedArrivalTime", "ExpectedDepartureTime"],
        ),
        (call.actual_arrival_time, call.actual_departure_time, ["ActualArrivalTime", "ActualDepartureTime"]),
    ]
}

pub(crate) fn call<R: BufRead>(call: &Call, name: &str, x: &mut Xml<R>) {
    for (arrival, departure, [_, element]) in times(call) {
        if let (Some(arrival), Some(departure)) = (arrival, departure) {
            if departure < arrival && !call.is_cancelled() {
                let path = format!("{name}/{element}");
                x.report(Kind::Implausible, &path, &departure.to_string(), "a time not before the arrival");
            }
        }
    }
}

pub(crate) fn journey<R: BufRead>(journey: &Journey, name: &str, x: &mut Xml<R>) {
    let lists = [
        ("RecordedCalls/RecordedCall", &journey.recorded_calls[..]),
        ("EstimatedCalls/EstimatedCall", &journey.estimated_calls[..]),
        ("PreviousCalls/PreviousCall", &journey.previous_calls[..]),
        ("MonitoredCall", journey.monitored_call.as_slice()),
        ("OnwardCalls/OnwardCall", &journey.onward_calls[..]),
    ];
    let slash = if name.is_empty() { "" } else { "/" };
    let mut order = None;
    let mut last = [None; 3];
    for (list, call) in lists.iter().flat_map(|(list, calls)| calls.iter().map(move |call| (list, call))) {
        if call.order.is_some() {
            if call.order <= order {
                let path = format!("{name}{slash}{list}/Order");
                let number = call.order.map_or_else(String::new, |n| n.to_string());
                x.report(Kind::Implausible, &path, &number, "a number above that of the call before");
            }
            order = call.order;
        }
        if call.is_cancelled() {
            continue;
        }
        for (last, (arrival, departure, names)) in last.iter_mut().zip(times(call)) {
            let element = names[usize::from(arrival.is_none())];
            if let Some(time) = arrival.or(departure) {
                if last.is_some_and(|last| time < last) {
                    let path = format!("{name}{slash}{list}/{element}");
                    let expected = "a time not before the call before";
                    x.report(Kind::Implausible, &path, &time.to_string(), expected);
                }
            }
            *last = departure.or(arrival).or(*last);
        }
    }
}

/// A receiver without a fix sends zeros; the place is in the sea off Africa.
pub(crate) fn location<R: BufRead>(location: &Location, name: &str, x: &mut Xml<R>) {
    if location.longitude == Some(0.0) && location.latitude == Some(0.0) {
        x.report(Kind::Implausible, name, "0 0", "the place of the vehicle or stop");
    }
}

pub(crate) fn period<R: BufRead>(period: &Period, name: &str, x: &mut Xml<R>) {
    if let (Some(start), Some(end)) = (period.start_time, period.end_time) {
        if end < start {
            let path = format!("{name}/EndTime");
            x.report(Kind::Implausible, &path, &end.to_string(), "a time not before the start");
        }
    }
}
