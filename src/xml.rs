//! A cursor over the parser: names with their namespace, limits, references, and the path for findings.

use std::{
    io::{self, BufRead, Read},
    sync::Arc,
};

use quick_xml::{
    Reader, XmlVersion,
    events::{BytesStart, Event},
};

use crate::{
    Error, Limits,
    element::{Attribute, Element, Node},
    finding::{Findings, Kind, cut},
    value::{XML_NAMESPACE, XMLNS_NAMESPACE, blank},
};

pub(crate) const SIRI: &str = "http://www.siri.org.uk/siri";
const XSI: &str = "http://www.w3.org/2001/XMLSchema-instance";

const CUT_OFF: &str = "the document is cut off";

/// Hands out at most `left` bytes. The parser buffers a whole tag or text before it returns, so a limit
/// that is checked afterwards would come too late.
struct Guard<R> {
    inner: R,
    left: usize,
    stopped: bool,
    /// Whether the source had nothing more to give.
    ended: bool,
}

impl<R: BufRead> Read for Guard<R> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        let n = self.fill_buf()?.read(buf)?;
        self.consume(n);
        Ok(n)
    }
}

impl<R: BufRead> BufRead for Guard<R> {
    fn fill_buf(&mut self) -> io::Result<&[u8]> {
        let available = self.inner.fill_buf()?;
        self.ended = available.is_empty();
        if self.left == 0 && !available.is_empty() {
            self.stopped = true;
            return Err(io::Error::other("limit"));
        }
        Ok(&available[..available.len().min(self.left)])
    }
    fn consume(&mut self, n: usize) {
        self.left -= n;
        self.inner.consume(n);
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Token {
    /// An element starts; name and attributes are in the cursor.
    Start,
    /// The current element ends.
    End,
    /// Text was appended to `text`.
    Text,
    /// The root element has ended.
    Eof,
}

struct Binding {
    depth: usize,
    prefix: String,
    uri: Arc<str>,
}

pub(crate) struct Xml<R> {
    reader: Reader<Guard<R>>,
    buf: Vec<u8>,
    limits: Limits,
    elements: usize,
    bindings: Vec<Binding>,
    /// Namespace of names without prefix.
    default: Option<Arc<str>>,
    /// Whether `default` is the namespace of SIRI.
    default_siri: bool,
    /// Whether the document has no namespace and is read as SIRI.
    bare: bool,
    encoding: Option<String>,
    /// Names of the open elements, joined by `/`, and where each begins.
    path: String,
    open: Vec<usize>,
    /// How many open elements are above the record.
    base: usize,
    peeked: bool,
    /// Whether the current element belongs to SIRI.
    pub siri: bool,
    namespace: Option<String>,
    pub attributes: Vec<Attribute>,
    pub text: String,
    pub findings: Findings,
}

/// Whether the text has a character that XML 1.0 forbids.
pub(crate) fn forbidden(text: &str) -> bool {
    // U+FFFE and U+FFFF are EF BF BE and EF BF BF. Without a way out of the loop it runs on many bytes at once.
    text.bytes()
        .fold(false, |found, b| found | (b < 0x20) & (b != b'\t') & (b != b'\n') & (b != b'\r') | (b == 0xEF))
        && text.chars().any(|c| (c < ' ' && !blank(c)) || matches!(c, '\u{FFFE}' | '\u{FFFF}'))
}

/// Whether the text is an XML name without a colon.
pub(crate) fn is_name(text: &str) -> bool {
    let start = |c: char| {
        c.is_ascii_alphabetic()
            || c == '_'
            || matches!(c, '\u{C0}'..='\u{D6}' | '\u{D8}'..='\u{F6}' | '\u{F8}'..='\u{2FF}' | '\u{370}'..='\u{37D}'
                | '\u{37F}'..='\u{1FFF}' | '\u{200C}'..='\u{200D}' | '\u{2070}'..='\u{218F}' | '\u{2C00}'..='\u{2FEF}'
                | '\u{3001}'..='\u{D7FF}' | '\u{F900}'..='\u{FDCF}' | '\u{FDF0}'..='\u{FFFD}' | '\u{10000}'..='\u{EFFFF}')
    };
    let more = |c: char| {
        start(c)
            || c.is_ascii_digit()
            || matches!(c, '-' | '.' | '\u{B7}' | '\u{300}'..='\u{36F}' | '\u{203F}'..='\u{2040}')
    };
    text.starts_with(start) && text.chars().all(more)
}

impl<R: BufRead> Xml<R> {
    pub fn new(input: R, limits: Limits) -> Self {
        let guard = Guard { inner: input, left: limits.record_bytes, stopped: false, ended: false };
        let mut reader = Reader::from_reader(guard);
        reader.config_mut().expand_empty_elements = true;
        Self {
            reader,
            buf: Vec::new(),
            limits,
            elements: limits.record_elements,
            bindings: Vec::new(),
            default: None,
            default_siri: false,
            bare: false,
            encoding: None,
            path: String::new(),
            open: Vec::new(),
            base: 0,
            peeked: false,
            siri: false,
            namespace: None,
            attributes: Vec::new(),
            text: String::new(),
            findings: Findings::new(limits.findings),
        }
    }

    /// Refills the budget. Called before each record.
    pub fn refill(&mut self) {
        self.reader.get_mut().left = self.limits.record_bytes;
        self.elements = self.limits.record_elements;
    }

    pub fn position(&self) -> u64 {
        self.reader.buffer_position()
    }

    /// The message may quote the document, so it is cut.
    pub fn fail(&self, message: impl AsRef<str>) -> Error {
        Error::Xml { message: cut(message.as_ref()), position: self.position() }
    }

    fn limit(&self, limit: &'static str, value: usize) -> Error {
        Error::Limit { limit, value, position: self.position() }
    }

    fn parser_error(&mut self, error: quick_xml::Error) -> Error {
        match error {
            quick_xml::Error::Io(_) if self.reader.get_mut().stopped => {
                self.limit("record_bytes", self.limits.record_bytes)
            }
            quick_xml::Error::Io(e) => Error::Io(io::Error::new(e.kind(), e)),
            quick_xml::Error::Encoding(_) => self.fail(match &self.encoding {
                Some(declared) => format!("only UTF-8 is read, the document declares {declared}"),
                None => "not UTF-8".to_owned(),
            }),
            _ if self.reader.get_mut().ended => self.fail(CUT_OFF),
            // The error itself says only "ill-formed"; its source says what is wrong and quotes the document.
            e => self.fail(std::error::Error::source(&e).unwrap_or(&e).to_string()),
        }
    }

    /// Name of the current element. After `Start` only.
    pub fn name(&self) -> &str {
        &self.path[self.open.last().copied().unwrap_or(0)..]
    }

    /// The next `next` returns the current `Start` again.
    pub fn unread(&mut self) {
        self.peeked = true;
    }

    pub fn next(&mut self) -> Result<Token, Error> {
        if std::mem::take(&mut self.peeked) {
            return Ok(Token::Start);
        }
        loop {
            self.buf.clear();
            // The event borrows the buffer, so its content is handled before anything else of `self`.
            let event = match self.reader.read_event_into(&mut self.buf) {
                Ok(event) => event,
                Err(e) => return Err(self.parser_error(e)),
            };
            match event {
                Event::Start(start) => {
                    if self.open.is_empty() && !self.path.is_empty() {
                        return Err(self.fail("a second root element"));
                    }
                    if self.open.len() >= self.limits.depth {
                        return Err(self.limit("depth", self.limits.depth));
                    }
                    if self.elements == 0 {
                        return Err(self.limit("record_elements", self.limits.record_elements));
                    }
                    self.elements -= 1;
                    let name = start.name();
                    let name: &str = name.as_ref();
                    self.attributes.clear();
                    let depth = self.open.len() + 1;
                    let mut prefix = "";
                    let mut local = name;
                    if !start.attributes_raw().is_empty() || name.bytes().any(|b| b == b':') {
                        if let Some((p, l)) = name.split_once(':') {
                            (prefix, local) = (p, l);
                        }
                        let read = Scope {
                            bindings: &mut self.bindings,
                            attributes: &mut self.attributes,
                            depth,
                            max: self.limits.attributes,
                            left: &mut self.reader.get_mut().left,
                        };
                        match read.attributes(&start) {
                            Ok(true) => {
                                self.default = lookup(&self.bindings, "");
                                self.default_siri = self.default.as_deref() == Some(SIRI);
                            }
                            Ok(false) => {}
                            Err(Fault::Attributes) => {
                                return Err(self.limit("attributes", self.limits.attributes));
                            }
                            Err(Fault::Bytes) => {
                                return Err(self.limit("record_bytes", self.limits.record_bytes));
                            }
                            Err(Fault::Xml(message)) => return Err(self.fail(message)),
                        }
                    }
                    let bound;
                    let uri = if prefix.is_empty() {
                        self.siri = self.default_siri || self.bare && self.default.is_none();
                        self.default.as_deref().unwrap_or("")
                    } else {
                        let Some(uri) = lookup(&self.bindings, prefix) else {
                            let message = format!("the prefix {prefix} is not bound");
                            return Err(self.fail(message));
                        };
                        bound = uri;
                        self.siri = &*bound == SIRI;
                        &bound
                    };
                    if !self.siri {
                        if !charge(&mut self.reader.get_mut().left, uri) {
                            return Err(self.limit("record_bytes", self.limits.record_bytes));
                        }
                        self.namespace = Some(uri.to_owned());
                    }
                    if !self.open.is_empty() {
                        self.path.push('/');
                    }
                    self.open.push(self.path.len());
                    self.path.push_str(local);
                    return Ok(Token::Start);
                }
                Event::End(_) => {
                    while self.bindings.last().is_some_and(|b| b.depth >= self.open.len()) {
                        self.bindings.pop();
                        self.default = lookup(&self.bindings, "");
                        self.default_siri = self.default.as_deref() == Some(SIRI);
                    }
                    if let Some(start) = self.open.pop() {
                        // The name of the root stays, so that a second root is noticed.
                        self.path.truncate(
                            start.saturating_sub(1).max(usize::from(self.open.is_empty()) * self.path.len()),
                        );
                    }
                    return Ok(Token::End);
                }
                Event::Text(text) => {
                    let raw: &str = &text;
                    // Most texts are plain; one pass over them says so.
                    let plain = !raw.bytes().fold(false, |f, b| f | (b < 0x20) | (b == b'>') | (b == 0xEF));
                    let content = if plain { raw.into() } else { text.xml10_content() };
                    if !plain && forbidden(&content) {
                        return Err(self.fail("a character that XML forbids"));
                    }
                    if !plain && content.contains("]]>") {
                        return Err(self.fail("the end of a CDATA section in a text"));
                    }
                    if self.open.is_empty() {
                        if content.chars().all(blank) {
                            continue;
                        }
                        return Err(self.fail("text outside the root element"));
                    }
                    self.text.push_str(&content);
                    return Ok(Token::Text);
                }
                Event::CData(text) => {
                    let content = text.xml10_content();
                    if self.open.is_empty() || forbidden(&content) {
                        return Err(self.fail("a CDATA section that XML forbids"));
                    }
                    self.text.push_str(&content);
                    return Ok(Token::Text);
                }
                Event::GeneralRef(reference) => {
                    let c = if reference.is_char_ref() {
                        reference.resolve_char_ref().ok().flatten()
                    } else {
                        let name: &str = reference.as_ref();
                        match name {
                            "lt" => Some('<'),
                            "gt" => Some('>'),
                            "amp" => Some('&'),
                            "apos" => Some('\''),
                            "quot" => Some('"'),
                            _ => None,
                        }
                    };
                    match c {
                        Some(c) if !self.open.is_empty() && !forbidden(c.encode_utf8(&mut [0; 4])) => {
                            self.text.push(c)
                        }
                        _ => return Err(self.fail("a reference that is not allowed")),
                    }
                    return Ok(Token::Text);
                }
                Event::Decl(declaration) => {
                    self.encoding = declaration.encoding().and_then(Result::ok).map(|e| e.into_owned());
                }
                Event::DocType(_) => return Err(self.fail("document type declarations are not accepted")),
                Event::Eof if !self.open.is_empty() => return Err(self.fail(CUT_OFF)),
                Event::Eof if self.path.is_empty() => return Err(self.fail("no element")),
                Event::Eof => return Ok(Token::Eof),
                Event::Comment(_) | Event::PI(_) | Event::Empty(_) => {}
            }
        }
    }

    /// Reads the document as SIRI although it has no namespace.
    pub fn accept_bare(&mut self) -> bool {
        self.bare = !self.siri && self.namespace.as_deref() == Some("");
        self.siri |= self.bare;
        self.bare
    }

    /// Reads the rest of an element that should hold only text into `text`. Returns its content when it
    /// holds elements.
    pub fn leaf(&mut self) -> Result<Option<Vec<Node>>, Error> {
        self.text.clear();
        loop {
            match self.next()? {
                Token::Text => {}
                Token::Start => {
                    let mut children = Vec::new();
                    self.keep_text(&mut children);
                    children.push(Node::Element(self.element()?));
                    self.content(&mut children)?;
                    return Ok(Some(children));
                }
                Token::End | Token::Eof => return Ok(None),
            }
        }
    }

    fn keep_text(&mut self, children: &mut Vec<Node>) {
        if !self.text.is_empty() {
            children.push(Node::Text(self.text.clone()));
            self.text.clear();
        }
    }

    /// The name of the current element as XML allows it. The parser takes any text for a name.
    pub fn checked_name(&self) -> Result<String, Error> {
        if is_name(self.name()) {
            Ok(self.name().to_owned())
        } else {
            Err(self.fail("an element name that XML forbids"))
        }
    }

    /// Reads the current element with everything in it.
    pub fn element(&mut self) -> Result<Element, Error> {
        let mut element = Element {
            name: self.checked_name()?,
            namespace: if self.siri { None } else { self.namespace.take() },
            attributes: std::mem::take(&mut self.attributes),
            children: Vec::new(),
        };
        self.text.clear();
        self.content(&mut element.children)?;
        Ok(element)
    }

    fn content(&mut self, children: &mut Vec<Node>) -> Result<(), Error> {
        loop {
            match self.next()? {
                Token::Text => {}
                Token::Start => {
                    self.keep_text(children);
                    children.push(Node::Element(self.element()?));
                }
                Token::End | Token::Eof => {
                    self.keep_text(children);
                    break;
                }
            }
        }
        // Between elements, blank text is layout; beside other text it is content.
        let layout = |n: &Node| matches!(n, Node::Text(t) if t.chars().all(blank));
        if children.len() > 1 && children.iter().all(|n| matches!(n, Node::Element(_)) || layout(n)) {
            children.retain(|n| !layout(n));
        }
        Ok(())
    }

    /// Findings from here on name their path below the elements that are open now.
    pub fn start_record(&mut self) {
        self.base = self.open.len();
    }

    /// Reports a fault at the child `name` of the innermost open element, or at that element itself.
    pub fn report(&mut self, kind: Kind, name: &str, text: &str, expected: &'static str) {
        let position = self.position();
        let (path, start) = (&self.path, self.open.get(self.base).copied());
        self.findings.add(
            kind,
            || {
                let above = start.map_or("", |s| &path[s..]);
                let slash = if above.is_empty() || name.is_empty() { "" } else { "/" };
                format!("{above}{slash}{name}")
            },
            text,
            expected,
            position,
        );
    }
}

fn lookup(bindings: &[Binding], prefix: &str) -> Option<Arc<str>> {
    let found = bindings.iter().rev().find(|b| b.prefix == prefix);
    found.filter(|b| !b.uri.is_empty()).map(|b| b.uri.clone())
}

/// Takes a copy of a namespace out of the budget: declared once, a long one could be used by every element.
fn charge(left: &mut usize, uri: &str) -> bool {
    let rest = left.checked_sub(uri.len());
    *left = rest.unwrap_or(0);
    rest.is_some()
}

/// What can be wrong with the attributes of an element.
enum Fault {
    /// More than the limit.
    Attributes,
    /// The budget of the record is used up.
    Bytes,
    Xml(String),
}

impl From<&str> for Fault {
    fn from(message: &str) -> Self {
        Self::Xml(message.to_owned())
    }
}

struct Scope<'a> {
    bindings: &'a mut Vec<Binding>,
    attributes: &'a mut Vec<Attribute>,
    depth: usize,
    max: usize,
    left: &'a mut usize,
}

impl Scope<'_> {
    /// Reads attributes and namespace declarations. Returns whether there were declarations.
    fn attributes(self, start: &BytesStart<'_>) -> Result<bool, Fault> {
        let before = self.bindings.len();
        let mut attributes = start.attributes();
        // Counted before they are compared; the check below also sees two prefixes of one namespace.
        for (n, attribute) in attributes.with_checks(false).enumerate() {
            if n >= self.max {
                return Err(Fault::Attributes);
            }
            let attribute = attribute.map_err(|e| Fault::Xml(e.to_string()))?;
            let key: &str = attribute.key.as_ref();
            let value =
                attribute.normalized_value(XmlVersion::Implicit1_0).map_err(|e| Fault::Xml(e.to_string()))?;
            if forbidden(&value) || value.contains('<') && attribute.value.contains('<') {
                return Err("a character that XML forbids in an attribute".into());
            }
            let prefix = if key == "xmlns" { Some("") } else { key.strip_prefix("xmlns:") };
            if let Some(prefix) = prefix {
                if self.bindings[before..].iter().any(|b| b.prefix == prefix) {
                    return Err("an attribute given twice".into());
                }
                if !prefix.is_empty() && value.is_empty() {
                    return Err("a prefix bound to nothing".into());
                }
                self.bindings.push(Binding {
                    depth: self.depth,
                    prefix: prefix.into(),
                    uri: (&*value).into(),
                });
            } else {
                self.attributes.push(Attribute {
                    name: key.into(),
                    namespace: None,
                    value: value.into_owned(),
                });
            }
        }
        for attribute in self.attributes.iter_mut() {
            if let Some((prefix, local)) = attribute.name.split_once(':') {
                attribute.namespace = Some(match prefix {
                    "xml" => XML_NAMESPACE.to_owned(),
                    _ => match lookup(self.bindings, prefix) {
                        Some(uri) if charge(self.left, &uri) => uri.to_string(),
                        Some(_) => return Err(Fault::Bytes),
                        None => return Err(Fault::Xml(format!("the prefix {prefix} is not bound"))),
                    },
                });
                attribute.name = local.to_owned();
            }
            if !is_name(&attribute.name) {
                return Err("an attribute name that XML forbids".into());
            }
        }
        for (i, a) in self.attributes.iter().enumerate() {
            if self.attributes[..i].iter().any(|b| a.name == b.name && a.namespace == b.namespace) {
                return Err("an attribute given twice".into());
            }
        }
        // The value of `xsi:type` uses a prefix, so its declaration has to stay.
        let of_type = |a: &&Attribute| a.name == "type" && a.namespace.as_deref() == Some(XSI);
        if let Some((prefix, _)) =
            self.attributes.iter().find(of_type).and_then(|a| a.value.trim_matches(blank).split_once(':'))
        {
            if let Some(uri) = lookup(self.bindings, prefix) {
                if !charge(self.left, &uri) {
                    return Err(Fault::Bytes);
                }
                self.attributes.push(Attribute {
                    name: prefix.to_owned(),
                    namespace: Some(XMLNS_NAMESPACE.to_owned()),
                    value: uri.to_string(),
                });
            }
        }
        Ok(self.bindings.len() > before)
    }
}
