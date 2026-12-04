//! XML reading with the checks a hostile file needs: no document type, a depth limit, and
//! entity text resolved without ever reading anything outside the file.

use quick_xml::Reader;
use quick_xml::escape::resolve_predefined_entity;
use quick_xml::events::{BytesRef, BytesStart, Event};

use crate::error::SlidesError;

/// Deepest element nesting we accept.
const MAX_XML_DEPTH: usize = 64;
/// Most attributes kept per element. The reader only looks for a few, by name.
const MAX_ATTRS: usize = 32;

/// One thing seen in the XML. Element names are local names; attribute keys keep their prefix.
pub(super) enum Item {
    Open {
        name: String,
        attrs: Vec<(String, String)>,
    },
    Close {
        name: String,
    },
    Text(String),
}

fn damaged() -> SlidesError {
    SlidesError::BadPptx("a part of the file is damaged")
}

/// Walks XML calling `f` for each item. An empty element `<x/>` gives an open then a close.
/// Stops with an error on a document type, on bad XML and on nesting past the limit.
pub(super) fn walk(xml: &[u8], mut f: impl FnMut(Item)) -> Result<(), SlidesError> {
    let mut reader = Reader::from_reader(xml);
    let mut depth = 0usize;
    loop {
        match reader.read_event().map_err(|_| damaged())? {
            Event::Eof => return Ok(()),
            Event::DocType(_) => {
                return Err(SlidesError::BadPptx("it contains a document type"));
            }
            Event::Start(e) => {
                depth += 1;
                if depth > MAX_XML_DEPTH {
                    return Err(SlidesError::BadPptx("a part is nested too deeply"));
                }
                f(open(&e));
            }
            Event::Empty(e) => {
                if depth + 1 > MAX_XML_DEPTH {
                    return Err(SlidesError::BadPptx("a part is nested too deeply"));
                }
                let name = local(e.name().as_ref());
                f(open(&e));
                f(Item::Close { name });
            }
            Event::End(e) => {
                depth = depth.saturating_sub(1);
                f(Item::Close {
                    name: local(e.name().as_ref()),
                });
            }
            Event::Text(t) => f(Item::Text(t.into_inner().into_owned())),
            Event::CData(t) => f(Item::Text(t.into_inner().into_owned())),
            Event::GeneralRef(r) => {
                if let Some(s) = entity_text(&r) {
                    f(Item::Text(s));
                }
            }
            _ => {}
        }
    }
}

fn entity_text(r: &BytesRef<'_>) -> Option<String> {
    if let Ok(Some(c)) = r.resolve_char_ref() {
        return Some(c.to_string());
    }
    resolve_predefined_entity(r).map(str::to_string)
}

fn open(e: &BytesStart<'_>) -> Item {
    let attrs = e
        .attributes()
        .filter_map(Result::ok)
        .take(MAX_ATTRS)
        .filter_map(|a| {
            let key = a.key.as_ref().to_string();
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
    }
}

fn local(name: &str) -> String {
    name.rsplit(':').next().unwrap_or("").to_string()
}

/// Attribute value by local name, whatever its prefix.
pub(super) fn attr<'a>(attrs: &'a [(String, String)], key: &str) -> Option<&'a str> {
    attrs
        .iter()
        .find(|(k, _)| k.rsplit(':').next() == Some(key))
        .map(|(_, v)| v.as_str())
}

/// Attribute value by local name, only when it has a prefix (such as `r:id`).
pub(super) fn prefixed_attr<'a>(attrs: &'a [(String, String)], key: &str) -> Option<&'a str> {
    attrs
        .iter()
        .find(|(k, _)| k.contains(':') && k.rsplit(':').next() == Some(key))
        .map(|(_, v)| v.as_str())
}

/// True for the XML spellings of yes.
pub(super) fn is_on(value: Option<&str>) -> bool {
    matches!(value, Some("1" | "true"))
}
