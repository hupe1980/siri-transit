use std::io::{self, Write};

use crate::{
    element::{Attribute, Element, Node as Content},
    feed::{Level, Record},
    model::{Header, write_children, write_node},
    value::{Value, XML_NAMESPACE, XMLNS_NAMESPACE},
    xml::{SIRI, forbidden, is_name},
};

/// Writes a document: the header first, then record after record.
///
/// Elements come in the order of the standard, whatever the order in which fields were set. The writer adds
/// nothing of its own: a delivery and a frame have to be written before their records, because both need
/// times that only the producer knows. Every record type converts into a [`Record`]. The writer does not judge;
/// use [`check`](crate::check) on the result.
///
/// ```
/// use siri_transit::{Record, Writer};
///
/// # let input = br#"<Siri xmlns="http://www.siri.org.uk/siri" version="2.1"><ServiceDelivery/></Siri>"#;
/// // Forward everything except cancelled journeys.
/// let feed = siri_transit::read(&input[..])?;
/// let mut writer = Writer::new(Vec::new(), feed.header())?;
/// for record in feed {
///     let record = record?;
///     if !matches!(&record, Record::Journey(j) if j.is_cancelled()) {
///         writer.write(&record)?;
///     }
/// }
/// let output = writer.finish()?;
/// # assert!(output.ends_with(b"</Siri>"));
/// # Ok::<(), Box<dyn std::error::Error>>(())
/// ```
#[derive(Debug)]
pub struct Writer<W> {
    inner: W,
    /// Complete text for the sink.
    out: String,
    /// The record that is being written. It moves to `out` when it is complete.
    record: Out,
    message: Option<String>,
    delivery: Option<String>,
    frame: Option<String>,
}

/// The text to be written.
#[derive(Debug, Default)]
pub(crate) struct Out {
    text: String,
    scratch: String,
}

fn invalid(message: String) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidInput, message)
}

fn end(out: &mut String, name: &str) {
    out.push_str("</");
    out.push_str(name);
    out.push('>');
}

impl Out {
    pub fn start(&mut self, name: &str, attributes: &[Attribute]) -> io::Result<()> {
        self.text.push('<');
        self.text.push_str(name);
        self.attributes(attributes)?;
        self.text.push('>');
        Ok(())
    }

    pub fn end(&mut self, name: &str) {
        end(&mut self.text, name);
    }

    fn attributes(&mut self, attributes: &[Attribute]) -> io::Result<()> {
        for (i, a) in attributes.iter().enumerate() {
            if !is_name(&a.name) || a.namespace.is_none() && a.name == "xmlns" {
                return Err(invalid(format!("{:?} is not a name for an attribute", a.name)));
            }
            if attributes[..i].iter().any(|b| a.name == b.name && a.namespace == b.namespace) {
                return Err(invalid(format!("the attribute {:?} is there twice", a.name)));
            }
            let prefix = match a.namespace.as_deref() {
                None | Some("") => String::new(),
                Some(XMLNS_NAMESPACE) if matches!(a.name.as_str(), "xml" | "xmlns") || a.value.is_empty() => {
                    return Err(invalid(format!("the prefix {:?} cannot be declared like this", a.name)));
                }
                Some(XMLNS_NAMESPACE) => "xmlns:".to_owned(),
                Some(XML_NAMESPACE) => "xml:".to_owned(),
                Some(uri) => {
                    let mut prefix = format!("a{i}");
                    while attributes
                        .iter()
                        .any(|b| b.namespace.as_deref() == Some(XMLNS_NAMESPACE) && b.name == prefix)
                    {
                        prefix.push('_');
                    }
                    self.text.push_str(&format!(" xmlns:{prefix}=\""));
                    self.escape(uri, true)?;
                    self.text.push('"');
                    prefix + ":"
                }
            };
            self.text.push(' ');
            self.text.push_str(&prefix);
            self.text.push_str(&a.name);
            self.text.push_str("=\"");
            self.escape(&a.value, true)?;
            self.text.push('"');
        }
        Ok(())
    }

    fn escape(&mut self, text: &str, attribute: bool) -> io::Result<()> {
        if forbidden(text) {
            return Err(invalid(format!("XML forbids a character in {text:?}")));
        }
        let mut from = 0;
        for (i, b) in text.bytes().enumerate() {
            let escaped = match b {
                b'&' => "&amp;",
                b'<' => "&lt;",
                b'>' => "&gt;",
                b'\r' => "&#13;",
                b'"' if attribute => "&quot;",
                b'\n' if attribute => "&#10;",
                b'\t' if attribute => "&#9;",
                _ => continue,
            };
            self.text.push_str(&text[from..i]);
            self.text.push_str(escaped);
            from = i + 1;
        }
        self.text.push_str(&text[from..]);
        Ok(())
    }

    pub fn value<T: Value>(&mut self, name: &str, value: &T) -> io::Result<()> {
        self.start(name, &value.attributes())?;
        let mut scratch = std::mem::take(&mut self.scratch);
        scratch.clear();
        value.text(&mut scratch);
        let result = self.escape(&scratch, false);
        self.scratch = scratch;
        self.end(name);
        result
    }

    /// Writes an element whose parent is in the namespace of SIRI.
    pub fn element(&mut self, element: &Element) -> io::Result<()> {
        self.nested(element, SIRI)
    }

    fn nested(&mut self, element: &Element, parent: &str) -> io::Result<()> {
        if !is_name(&element.name) {
            return Err(invalid(format!("{:?} is not a name for an element", element.name)));
        }
        let namespace = element.namespace.as_deref().unwrap_or(SIRI);
        self.text.push('<');
        self.text.push_str(&element.name);
        if namespace != parent {
            self.text.push_str(" xmlns=\"");
            self.escape(namespace, true)?;
            self.text.push('"');
        }
        self.attributes(&element.attributes)?;
        if element.children.is_empty() {
            self.text.push_str("/>");
            return Ok(());
        }
        self.text.push('>');
        self.children(&element.children, namespace)?;
        self.end(&element.name);
        Ok(())
    }

    fn children(&mut self, children: &[Content], parent: &str) -> io::Result<()> {
        children.iter().try_for_each(|child| match child {
            Content::Element(e) => self.nested(e, parent),
            Content::Text(t) => self.escape(t, false),
        })
    }

    /// Writes content whose parent is in the namespace of SIRI.
    pub fn content(&mut self, children: &[Content]) -> io::Result<()> {
        self.children(children, SIRI)
    }
}

const FLUSH: usize = 1 << 16;

impl<W: Write> Writer<W> {
    /// Begins a document.
    ///
    /// # Errors
    ///
    /// When the sink fails, or a text cannot stand in XML.
    pub fn new(inner: W, header: &Header) -> io::Result<Self> {
        let mut out = Out::default();
        out.text.push_str("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<Siri xmlns=\"");
        out.text.push_str(SIRI);
        out.text.push('"');
        if let Some(version) = &header.version {
            out.text.push_str(" version=\"");
            out.escape(version, true)?;
            out.text.push('"');
        }
        out.attributes(&header.attributes)?;
        out.text.push('>');
        if let Some(message) = &header.message {
            if !is_name(message) {
                return Err(invalid(format!("{message:?} is not a name for an element")));
            }
            out.start(message, &header.extra.attributes)?;
            write_children(header, message, &mut out)?;
        }
        let message = header.message.clone();
        Ok(Self { inner, out: out.text, record: Out::default(), message, delivery: None, frame: None })
    }

    /// Ends the open elements below `level`.
    fn close(&mut self, level: Level) {
        for (open, at) in [
            (&mut self.frame, Level::Frame),
            (&mut self.delivery, Level::Delivery),
            (&mut self.message, Level::Message),
        ] {
            if at > level {
                if let Some(name) = open.take() {
                    end(&mut self.out, &name);
                }
            }
        }
    }

    fn require(&self, level: Level, frame: Option<&str>) -> io::Result<()> {
        let missing = match level {
            Level::Root => None,
            Level::Message => self.message.is_none().then_some("a header with a message"),
            Level::Delivery | Level::Frame if self.delivery.is_none() => Some("a delivery"),
            Level::Frame if self.frame.is_none() => Some(frame.unwrap_or("a frame")),
            Level::Frame if frame.is_some() && self.frame.as_deref() != frame => frame,
            _ => None,
        };
        match missing {
            Some(what) => Err(invalid(format!("write {what} before this record"))),
            None => Ok(()),
        }
    }

    /// Writes one record.
    ///
    /// # Errors
    ///
    /// When the sink fails, a text or name cannot stand in XML, or the record needs a delivery or frame
    /// that was not written before it. A record that is refused leaves no trace: the next one can follow.
    pub fn write(&mut self, record: &Record) -> io::Result<()> {
        self.record.text.clear();
        // Nothing of the document changes before the record is complete.
        match record {
            Record::Delivery(delivery) => {
                self.require(Level::Message, None)?;
                if !is_name(&delivery.name) || !delivery.name.ends_with("Delivery") {
                    return Err(invalid(format!("{:?} is not the name of a delivery", delivery.name)));
                }
                self.record.start(&delivery.name, &delivery.extra.attributes)?;
                write_children(delivery, &delivery.name, &mut self.record)?;
                self.close(Level::Message);
                self.delivery = Some(delivery.name.clone());
            }
            Record::Frame(frame) => {
                let delivery = match frame.name.as_str() {
                    "EstimatedJourneyVersionFrame" => "EstimatedTimetableDelivery",
                    "Situations" => "SituationExchangeDelivery",
                    name => return Err(invalid(format!("{name:?} is not the name of a frame"))),
                };
                // Other deliveries can carry the same frames.
                self.require(Level::Delivery, None)
                    .map_err(|_| invalid(format!("write {delivery} before this record")))?;
                self.record.start(&frame.name, &frame.extra.attributes)?;
                write_children(frame, &frame.name, &mut self.record)?;
                self.close(Level::Delivery);
                self.frame = Some(frame.name.clone());
            }
            Record::Journey(journey) => {
                self.require(Level::Frame, Some("EstimatedJourneyVersionFrame"))?;
                write_node(journey, "EstimatedVehicleJourney", &mut self.record)?;
            }
            Record::Vehicle(vehicle) => {
                self.require(Level::Delivery, None)?;
                write_node(vehicle, "VehicleActivity", &mut self.record)?;
                self.close(Level::Delivery);
            }
            Record::Situation(situation) => {
                self.require(Level::Frame, Some("Situations"))?;
                write_node(situation, "PtSituationElement", &mut self.record)?;
            }
            Record::Other(level, element) => {
                self.require(*level, None)?;
                self.record.element(element)?;
                self.close(*level);
            }
        }
        self.out.push_str(&self.record.text);
        if self.out.len() >= FLUSH {
            self.flush()?;
        }
        Ok(())
    }

    fn flush(&mut self) -> io::Result<()> {
        self.inner.write_all(self.out.as_bytes())?;
        self.out.clear();
        Ok(())
    }

    /// Ends the document and returns the sink.
    ///
    /// # Errors
    ///
    /// When the sink fails.
    pub fn finish(mut self) -> io::Result<W> {
        self.close(Level::Root);
        end(&mut self.out, "Siri");
        self.flush()?;
        self.inner.flush()?;
        Ok(self.inner)
    }
}
