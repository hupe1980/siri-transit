/// Content without a typed place, as it was sent.
///
/// ```
/// # let xml = r#"<Siri xmlns="http://www.siri.org.uk/siri"><ServiceDelivery><ResponseTimestamp>2026-12-29T08:00:00Z</ResponseTimestamp>
/// #  <Extensions><Depot xmlns="urn:x"><Name>North</Name></Depot></Extensions></ServiceDelivery></Siri>"#;
/// let feed = siri_transit::read(xml.as_bytes())?;
/// let depot = feed.header().extra.get("Extensions").and_then(|e| e.get("Depot")).unwrap();
/// assert_eq!(depot.namespace.as_deref(), Some("urn:x"));
/// assert_eq!(depot.get("Name").unwrap().text(), "North");
/// # Ok::<(), siri_transit::Error>(())
/// ```
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Element {
    /// Name without prefix.
    pub name: String,
    /// Namespace; `None` is the namespace of SIRI, an empty text is no namespace.
    pub namespace: Option<String>,
    /// Attributes, without namespace declarations. Only the one that `xsi:type` needs is kept, as an
    /// attribute in the namespace `http://www.w3.org/2000/xmlns/`.
    pub attributes: Vec<Attribute>,
    /// Content in order. Blank text between elements is left out.
    pub children: Vec<Node>,
}

/// One piece of the content of an [`Element`].
#[derive(Clone, Debug, PartialEq)]
pub enum Node {
    /// An element.
    Element(Element),
    /// Text, with references resolved.
    Text(String),
}

/// An attribute of an element.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Attribute {
    /// Name without prefix.
    pub name: String,
    /// Namespace; `None` is no namespace.
    pub namespace: Option<String>,
    /// Value, with references resolved.
    pub value: String,
}

impl Element {
    /// An element of SIRI with a text.
    pub fn with_text(name: impl Into<String>, text: impl Into<String>) -> Self {
        Self { name: name.into(), children: vec![Node::Text(text.into())], ..Self::default() }
    }

    /// The first child with this name, in any namespace.
    pub fn get(&self, name: &str) -> Option<&Element> {
        self.elements().find(|e| e.name == name)
    }

    /// The children that are elements.
    pub fn elements(&self) -> impl Iterator<Item = &Element> {
        self.children.iter().filter_map(|n| match n {
            Node::Element(e) => Some(e),
            Node::Text(_) => None,
        })
    }

    /// The text of this element, without the text of its children.
    pub fn text(&self) -> String {
        self.children
            .iter()
            .filter_map(|n| match n {
                Node::Text(t) => Some(t.as_str()),
                Node::Element(_) => None,
            })
            .collect()
    }
}

/// What a typed element held besides its fields: elements without a field, values that could not be read,
/// and attributes. It is written back.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Extra {
    /// Elements in the order in which they came.
    pub elements: Vec<Element>,
    /// Attributes.
    pub attributes: Vec<Attribute>,
}

impl Extra {
    /// Whether there is nothing.
    pub fn is_empty(&self) -> bool {
        self.elements.is_empty() && self.attributes.is_empty()
    }

    /// The first element with this name, in any namespace.
    pub fn get(&self, name: &str) -> Option<&Element> {
        self.elements.iter().find(|e| e.name == name)
    }
}
