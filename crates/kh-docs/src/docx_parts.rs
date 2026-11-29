//! The small supporting parts of a Word file: relationships, styles and list numbering.

use std::collections::HashMap;

use crate::docx_xml::{Item, attr, walk};
use crate::error::Result;

/// One relationship from a `.rels` part.
#[derive(Debug, Clone)]
pub(crate) struct Rel {
    pub id: String,
    /// Last path segment of the relationship type, such as `image` or `hyperlink`.
    pub kind: String,
    pub target: String,
    pub external: bool,
}

pub(crate) fn parse_rels(xml: &[u8]) -> Result<Vec<Rel>> {
    let mut rels = Vec::new();
    walk(xml, |item| {
        if let Item::Open { name, attrs, .. } = item
            && name == "Relationship"
        {
            let kind = attr(&attrs, "Type")
                .unwrap_or("")
                .rsplit('/')
                .next()
                .unwrap_or("")
                .to_string();
            rels.push(Rel {
                id: attr(&attrs, "Id").unwrap_or("").to_string(),
                kind,
                target: attr(&attrs, "Target").unwrap_or("").to_string(),
                external: attr(&attrs, "TargetMode")
                    .is_some_and(|m| m.eq_ignore_ascii_case("External")),
            });
        }
        true
    })?;
    Ok(rels)
}

/// What a paragraph style means to us.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum StyleKind {
    Heading(u8),
    Bullet,
    Numbered,
    Plain,
}

#[derive(Default)]
pub(crate) struct Styles {
    names: HashMap<String, String>,
}

impl Styles {
    pub(crate) fn parse(xml: &[u8]) -> Result<Self> {
        let mut names = HashMap::new();
        let mut current: Option<String> = None;
        walk(xml, |item| {
            match item {
                Item::Open { name, attrs, .. } if name == "style" => {
                    current = attr(&attrs, "styleId").map(str::to_string)
                }
                Item::Open { name, attrs, .. } if name == "name" => {
                    if let (Some(id), Some(val)) = (current.as_ref(), attr(&attrs, "val")) {
                        names.insert(id.clone(), val.to_string());
                    }
                }
                Item::Close { name } if name == "style" => current = None,
                _ => {}
            }
            true
        })?;
        Ok(Self { names })
    }

    pub(crate) fn kind(&self, style_id: &str) -> StyleKind {
        let name = self
            .names
            .get(style_id)
            .map_or(style_id, String::as_str)
            .to_ascii_lowercase();
        let squeezed: String = name.chars().filter(|c| !c.is_whitespace()).collect();
        if squeezed == "title" {
            return StyleKind::Heading(1);
        }
        if let Some(n) = squeezed
            .strip_prefix("heading")
            .and_then(|n| n.parse::<u8>().ok())
        {
            return StyleKind::Heading(n.clamp(1, 6));
        }
        if squeezed.starts_with("listbullet") {
            StyleKind::Bullet
        } else if squeezed.starts_with("listnumber") {
            StyleKind::Numbered
        } else {
            StyleKind::Plain
        }
    }
}

#[derive(Default)]
pub(crate) struct Numbering {
    /// numId to (abstract id, start overrides by level)
    nums: HashMap<String, (String, HashMap<u8, u32>)>,
    /// abstract id to (level to (ordered, start))
    abstracts: HashMap<String, HashMap<u8, (bool, u32)>>,
}

#[derive(Default)]
struct NumState {
    abstract_id: Option<String>,
    lvl: Option<(u8, bool, u32)>,
    num: Option<String>,
    override_lvl: Option<u8>,
}

impl Numbering {
    pub(crate) fn parse(xml: &[u8]) -> Result<Self> {
        let mut out = Self::default();
        let mut st = NumState::default();
        walk(xml, |item| {
            out.numbering_item(&mut st, item);
            true
        })?;
        Ok(out)
    }

    fn numbering_item(&mut self, st: &mut NumState, item: Item) {
        match item {
            Item::Open { name, attrs, .. } => self.open(st, &name, &attrs),
            Item::Close { name } => match name.as_str() {
                "abstractNum" => st.abstract_id = None,
                "lvl" => {
                    if let (Some(id), Some((level, ordered, start))) =
                        (st.abstract_id.as_ref(), st.lvl.take())
                    {
                        self.abstracts
                            .entry(id.clone())
                            .or_default()
                            .insert(level, (ordered, start));
                    }
                }
                "num" => st.num = None,
                "lvlOverride" => st.override_lvl = None,
                _ => {}
            },
            Item::Text(_) => {}
        }
    }

    fn open(&mut self, st: &mut NumState, name: &str, attrs: &[(String, String)]) {
        let val = attr(attrs, "val");
        match name {
            "abstractNum" => st.abstract_id = attr(attrs, "abstractNumId").map(str::to_string),
            "lvl" if st.abstract_id.is_some() => st.lvl = Some((level_of(attrs), true, 1)),
            "start" => {
                if let (Some(l), Some(n)) = (st.lvl.as_mut(), val.and_then(|v| v.parse().ok())) {
                    l.2 = n;
                }
            }
            "numFmt" => {
                if let Some(l) = st.lvl.as_mut() {
                    l.1 = !matches!(val, Some("bullet" | "none"));
                }
            }
            "num" => {
                st.num = attr(attrs, "numId").map(str::to_string);
                if let Some(id) = st.num.as_ref() {
                    self.nums
                        .insert(id.clone(), (String::new(), HashMap::new()));
                }
            }
            "abstractNumId" => {
                if let (Some(id), Some(v)) = (st.num.as_ref(), val)
                    && let Some(entry) = self.nums.get_mut(id)
                {
                    entry.0 = v.to_string();
                }
            }
            "lvlOverride" => st.override_lvl = Some(level_of(attrs)),
            "startOverride" => {
                if let (Some(id), Some(l), Some(n)) = (
                    st.num.as_ref(),
                    st.override_lvl,
                    val.and_then(|v| v.parse().ok()),
                ) && let Some(entry) = self.nums.get_mut(id)
                {
                    entry.1.insert(l, n);
                }
            }
            _ => {}
        }
    }

    /// (ordered, start) for a list paragraph. Unknown lists are bulleted.
    pub(crate) fn level(&self, num_id: &str, ilvl: u8) -> (bool, u32) {
        let Some((abstract_id, overrides)) = self.nums.get(num_id) else {
            return (false, 1);
        };
        let (ordered, start) = self
            .abstracts
            .get(abstract_id)
            .and_then(|l| l.get(&ilvl))
            .copied()
            .unwrap_or((false, 1));
        (ordered, overrides.get(&ilvl).copied().unwrap_or(start))
    }
}

fn level_of(attrs: &[(String, String)]) -> u8 {
    attr(attrs, "ilvl")
        .and_then(|v| v.parse().ok())
        .unwrap_or(0)
}
