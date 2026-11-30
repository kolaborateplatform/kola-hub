//! XML reading with the safety checks Word files need: no document type, a depth limit, and
//! entity text resolved without ever reading anything outside the file.

use quick_xml::Reader;
use quick_xml::escape::resolve_predefined_entity;
use quick_xml::events::{BytesStart, Event};

use crate::error::{DocsError, Result};

/// Deepest element nesting we accept.
pub const MAX_XML_DEPTH: usize = 64;

/// Most attributes kept per element. The reader only looks for a few, by name.
const MAX_ATTRS: usize = 32;

/// One thing seen in the XML, reduced to what the Word reader needs.
pub(crate) enum Item {
    /// Element opened. `empty` is true for `<x/>`.
    Open {
        name: String,
        attrs: Vec<(String, String)>,
        empty: bool,
    },
    /// Element closed.
    Close { name: String },
    /// Character data.
    Text(String),
}

/// Walk XML calling `f` for each item, local names only. Stops with an error on a document type,
/// on bad XML and on nesting past [`MAX_XML_DEPTH`]. `f` returns false to stop early.
pub(crate) fn walk(xml: &[u8], mut f: impl FnMut(Item) -> bool) -> Result<()> {
    let mut reader = Reader::from_reader(xml);
    let mut depth = 0usize;
    loop {
        let event = reader.read_event().map_err(|_| DocsError::Malformed)?;
        let item = match event {
            Event::Eof => return Ok(()),
            Event::DocType(_) => return Err(DocsError::Dtd),
            Event::Start(e) => {
                depth += 1;
                if depth > MAX_XML_DEPTH {
                    return Err(DocsError::TooDeep);
                }
                open(&e, false)
            }
            Event::Empty(e) => {
                if depth + 1 > MAX_XML_DEPTH {
                    return Err(DocsError::TooDeep);
                }
                open(&e, true)
            }
            Event::End(e) => {
                depth = depth.saturating_sub(1);
                Item::Close {
                    name: local(e.name().as_ref()),
                }
            }
            Event::Text(t) => Item::Text(t.into_inner().into_owned()),
            Event::CData(t) => Item::Text(t.into_inner().into_owned()),
            Event::GeneralRef(r) => match entity_text(&r) {
                Some(s) => Item::Text(s),
                None => continue,
            },
            _ => continue,
        };
        if !f(item) {
            return Ok(());
        }
    }
}

fn entity_text(r: &quick_xml::events::BytesRef<'_>) -> Option<String> {
    if let Ok(Some(c)) = r.resolve_char_ref() {
        return Some(c.to_string());
    }
    resolve_predefined_entity(r).map(str::to_string)
}

fn open(e: &BytesStart<'_>, empty: bool) -> Item {
    let attrs = e
        .attributes()
        .filter_map(std::result::Result::ok)
        .take(MAX_ATTRS)
        .filter_map(|a| {
            let key = local(a.key.as_ref());
            let value = a
                .normalized_value(quick_xml::XmlVersion::Implicit1_0)
                .ok()?
                .into_owned();
            Some((key, value))
        })
        .collect();
    Item::Open {
        name: local(e.name().as_ref()),
        attrs,
        empty,
    }
}

fn local(name: &str) -> String {
    name.rsplit(':').next().unwrap_or("").to_string()
}

/// Attribute value by local name.
pub(crate) fn attr<'a>(attrs: &'a [(String, String)], key: &str) -> Option<&'a str> {
    attrs
        .iter()
        .find(|(k, _)| k == key)
        .map(|(_, v)| v.as_str())
}
