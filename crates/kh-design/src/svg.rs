//! Opening an SVG file (a logo or an icon) as one group of editable paths.
//!
//! The file is hostile until proven otherwise. Everything here runs before a single item reaches the design:
//!
//! 1. The raw size is checked, compressed files are refused, and the XML is read with no document type and no
//!    entities, and with a limit on how many elements it may hold.
//! 2. Before `usvg` expands the document, one pass over the XML counts how big it would grow once every `use`,
//!    pattern, clip path, mask, filter and marker is copied out, and measures how deep it is.
//! 3. `usvg` converts the document. Both of its picture link readers are replaced by ones that return nothing, so
//!    no file on disk is ever read and no embedded picture is ever decoded.
//! 4. The converted tree is walked with its own depth limit. Every number must be finite, and every limit on items
//!    and points is checked while the shapes are made.
//!
//! Words, pictures and effects (clipping, masks, filters, patterns) cannot become shapes. They are left out and
//! counted in [`SvgSkipped`], so the person is told.

use std::collections::{HashMap, HashSet};

use serde::{Deserialize, Serialize};
use usvg::roxmltree::{self, Document, Node as XmlNode, NodeId};
use usvg::tiny_skia_path::PathSegment;
use usvg::{ImageHrefResolver, Node, Options, Transform, Tree};

use crate::error::DesignError;
use crate::model::{Item, ItemBody, MAX_NAME_CHARS};
use crate::paint::{Cap, Colour, FillRule, Gradient, Join, MAX_GRADIENT_STOPS, Paint, Stop};
use crate::path::{MAX_PATH_POINTS, MAX_SUBPATHS, Segment, Subpath};

/// Largest SVG file read, in bytes.
pub const MAX_SVG_FILE_BYTES: usize = 2 << 20;
/// Most XML nodes the reader accepts, counted by the XML reader before anything is built.
pub const MAX_SVG_NODES: u32 = 100_000;
/// Most elements the file may grow to once every `use`, pattern, clip path, mask, filter and marker is copied out.
pub const MAX_SVG_EXPANDED: u64 = 40_000;
/// Deepest nesting of elements, and of shapes after `use` is expanded.
pub const MAX_SVG_DEPTH: u32 = 64;
/// Path data this long weighs as one element, so copying a long path counts for what it costs.
const PATH_BYTES_PER_ELEMENT: usize = 64;
/// Longest other attribute, because values such as dash lists are copied into every shape that inherits them.
const MAX_SVG_ATTRIBUTE_BYTES: usize = 1024;
/// Most style sheet text, since every rule is tried against every element.
const MAX_SVG_STYLE_BYTES: usize = 16 << 10;
/// Most shapes one SVG file may become.
pub const MAX_SVG_SHAPES: usize = 400;
/// Most points all the shapes of one SVG file may have together.
pub const MAX_SVG_POINTS: usize = 20_000;
/// Longest side of the drawing, in the file's own units.
pub const MAX_SVG_SIDE: f32 = 1_000_000.0;
/// Shortest side of the drawing, in the file's own units.
pub const MIN_SVG_SIDE: f32 = 0.001;
/// How much of the page the drawing may fill, in percent.
const FIT_SHARE: f64 = 0.8;
/// Points are kept inside this window (hundredths of a millimetre) so one far away point cannot make a huge box.
const WINDOW: (f64, f64) = (-30_000.0, 70_000.0);
/// Most steps when following a `use` or a link from one element to the next.
const MAX_LINK_DEPTH: u32 = 192;

/// What was in the file but could not be made into shapes. Nothing is left out without being counted.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SvgSkipped {
    /// Pieces of text. Words are not read from SVG files.
    pub words: u32,
    /// Pictures inside the drawing.
    pub pictures: u32,
    /// Clipping, masks, filters and patterns, which were left out (the shapes are drawn without them).
    pub effects: u32,
    /// Anything else that was simplified: dashed lines drawn solid, repeating blends drawn plain, shapes with
    /// numbers that cannot be used.
    pub other: u32,
}

impl SvgSkipped {
    /// True when anything was left out or simplified.
    pub fn any(&self) -> bool {
        self.words + self.pictures + self.effects + self.other > 0
    }
}

/// An SVG file turned into one group of paths, placed on a page.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SvgImport {
    /// A group (id 0, to be numbered when it is added) holding one path for every shape.
    pub item: Item,
    /// What was left out.
    pub skipped: SvgSkipped,
}

fn bad(why: &'static str) -> DesignError {
    DesignError::BadSvg(why)
}

/// Parses SVG XML with no DTD, no entities, and a strict node limit.
pub(crate) fn parse_xml(text: &str) -> Result<Document<'_>, DesignError> {
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    let parsing = roxmltree::ParsingOptions {
        allow_dtd: false,
        nodes_limit: MAX_SVG_NODES,
        entity_resolver: None,
    };
    let doc = Document::parse_with_options(text, parsing).map_err(|e| match e {
        roxmltree::Error::DtdDetected => {
            bad("files with a document type or entities are not supported")
        }
        roxmltree::Error::NodesLimitReached => DesignError::OverLimit {
            what: "the number of parts in an SVG file",
            limit: MAX_SVG_NODES as usize,
        },
        _ => bad("the file is not a valid SVG drawing"),
    })?;
    let root = doc.root_element();
    if root.tag_name().name() != "svg" {
        return Err(bad("the file is not an SVG drawing"));
    }
    Ok(doc)
}

/// Turns SVG text into a group of paths scaled to fit a page of `page` (width, height) tenths of a millimetre.
///
/// Never panics, whatever the bytes. The group has id 0 and an empty name.
pub fn import_svg(bytes: &[u8], page: (i32, i32)) -> Result<SvgImport, DesignError> {
    if bytes.len() > MAX_SVG_FILE_BYTES {
        return Err(DesignError::OverLimit {
            what: "the size of an SVG file in bytes",
            limit: MAX_SVG_FILE_BYTES,
        });
    }
    if bytes.starts_with(&[0x1f, 0x8b]) {
        return Err(bad("compressed SVG files are not supported"));
    }
    let text = std::str::from_utf8(bytes).map_err(|_| bad("the file is not text"))?;
    let doc = parse_xml(text)?;
    let seen = scan_xml(&doc)?;

    let mut options = Options {
        image_href_resolver: ImageHrefResolver {
            resolve_data: Box::new(|_, _, _| None),
            resolve_string: Box::new(|_, _| None),
        },
        ..Options::default()
    };
    options.resources_dir = None;
    let tree = Tree::from_xmltree(&doc, &options).map_err(|e| match e {
        usvg::Error::ElementsLimitReached => DesignError::OverLimit {
            what: "the number of parts in an SVG file",
            limit: MAX_SVG_NODES as usize,
        },
        usvg::Error::InvalidSize => bad("the drawing has no usable size"),
        _ => bad("the file cannot be read as a drawing"),
    })?;
    drop(doc);

    let (width, height) = (tree.size().width(), tree.size().height());
    if !(MIN_SVG_SIDE..=MAX_SVG_SIDE).contains(&width)
        || !(MIN_SVG_SIDE..=MAX_SVG_SIDE).contains(&height)
    {
        return Err(bad("the drawing is far too big or too small"));
    }
    let (page_w, page_h) = (f64::from(page.0.max(1)), f64::from(page.1.max(1)));
    let (width, height) = (f64::from(width), f64::from(height));
    // Tenths of a millimetre per unit of the file.
    let scale = (FIT_SHARE * page_w / width).min(FIT_SHARE * page_h / height);
    let mut walk = Walk {
        // Hundredths of a millimetre per unit of the file, and where the corner of the drawing sits.
        k: scale * 10.0,
        ox: (page_w - width * scale) / 2.0 * 10.0,
        oy: (page_h - height * scale) / 2.0 * 10.0,
        shapes: Vec::new(),
        points: 0,
        skipped: SvgSkipped {
            words: seen.words,
            pictures: seen.pictures,
            ..SvgSkipped::default()
        },
    };
    if !(walk.k.is_finite() && walk.k > 0.0 && walk.ox.is_finite() && walk.oy.is_finite()) {
        return Err(bad("the drawing is far too big or too small"));
    }
    walk.group(tree.root(), 1.0, 0)?;
    if walk.shapes.is_empty() {
        return Err(bad("nothing in this file can be drawn as a shape"));
    }
    let item = Item::new(
        0,
        [0, 0, 1, 1],
        ItemBody::Group {
            children: walk.shapes,
        },
    );
    Ok(SvgImport {
        item,
        skipped: walk.skipped,
    })
}

/// What the pass over the XML found.
pub(crate) struct Seen {
    pub(crate) words: u32,
    pub(crate) pictures: u32,
}

/// Elements whose content is copied once for every place that points at them.
fn copied_when_used(tag: &str) -> bool {
    matches!(tag, "pattern" | "clipPath" | "mask" | "filter")
}

/// The ids named by `url(#id)` in a value, in order.
fn url_ids(value: &str) -> Vec<&str> {
    let mut out = Vec::new();
    let mut rest = value;
    while let Some(at) = rest.find("url(") {
        rest = &rest[at + 4..];
        let end = rest.find(')').unwrap_or(rest.len());
        let inside = rest[..end].trim().trim_matches(['\'', '"']).trim();
        if let Some(id) = inside.strip_prefix('#') {
            out.push(id);
        }
        rest = &rest[end..];
    }
    out
}

struct Sizer<'a, 'i> {
    ids: HashMap<&'a str, XmlNode<'a, 'i>>,
    weight: HashMap<NodeId, u64>,
    active: HashSet<NodeId>,
}

impl<'a, 'i> Sizer<'a, 'i> {
    /// How many elements this one grows to once everything it points at is copied in.
    fn grown(&mut self, node: XmlNode<'a, 'i>, steps: u32) -> Result<u64, DesignError> {
        if let Some(&known) = self.weight.get(&node.id()) {
            return Ok(known);
        }
        if steps > MAX_LINK_DEPTH {
            return Err(bad("the drawing is nested too deeply"));
        }
        if !self.active.insert(node.id()) {
            return Err(bad("a shape in the drawing refers to itself"));
        }
        let outline = ["d", "points"]
            .iter()
            .filter_map(|name| node.attribute(*name))
            .map(str::len)
            .sum::<usize>();
        let mut total = 1 + (outline / PATH_BYTES_PER_ELEMENT) as u64;
        let mut targets: Vec<XmlNode<'a, 'i>> = Vec::new();
        let tag = node.tag_name().name();
        for attribute in node.attributes() {
            let value = attribute.value();
            if tag == "use" && attribute.name() == "href" {
                if let Some(target) = value
                    .trim()
                    .strip_prefix('#')
                    .and_then(|id| self.ids.get(id))
                {
                    targets.push(*target);
                }
            } else if value.contains("url(") {
                for id in url_ids(value) {
                    if let Some(target) = self.ids.get(id)
                        && copied_when_used(target.tag_name().name())
                    {
                        targets.push(*target);
                    }
                }
            }
        }
        for child in node.children().filter(XmlNode::is_element) {
            targets.push(child);
        }
        for target in targets {
            total = total.saturating_add(self.grown(target, steps + 1)?);
            if total > MAX_SVG_EXPANDED {
                return Err(DesignError::OverLimit {
                    what: "the size of an SVG file once its copies are counted",
                    limit: MAX_SVG_EXPANDED as usize,
                });
            }
        }
        self.active.remove(&node.id());
        self.weight.insert(node.id(), total);
        Ok(total)
    }
}

/// Measures the document before `usvg` builds anything from it: depth, text and picture counts, and how big it
/// grows once copies are made. Refuses what is too deep or too big.
pub(crate) fn scan_xml(doc: &Document<'_>) -> Result<Seen, DesignError> {
    let mut seen = Seen {
        words: 0,
        pictures: 0,
    };
    let mut ids: HashMap<&str, XmlNode<'_, '_>> = HashMap::new();
    let mut elements: u64 = 0;
    let (mut gradients, mut stops) = (0u64, 0u64);
    let mut style_bytes = 0;
    let mut style_urls: Vec<&str> = Vec::new();
    // Iterative, so a file nested a million deep cannot use up the stack.
    let mut stack = vec![(doc.root_element(), 1u32)];
    while let Some((node, depth)) = stack.pop() {
        if depth > MAX_SVG_DEPTH {
            return Err(bad("the drawing is nested too deeply"));
        }
        let tag = node.tag_name().name();
        let in_defs = node.ancestors().any(|a| a.tag_name().name() == "defs");
        let in_text = node
            .ancestors()
            .skip(1)
            .any(|a| a.tag_name().name() == "text");
        let long = node.attributes().any(|a| {
            a.namespace().is_none()
                && !matches!(a.name(), "d" | "points" | "href")
                && a.value().len() > MAX_SVG_ATTRIBUTE_BYTES
        });
        if long {
            return Err(bad("a setting in the drawing is too long"));
        }
        match tag {
            // usvg copies a marker onto every point of a path, which no count made here can bound cheaply.
            "linearGradient" | "radialGradient" => gradients += 1,
            "stop" => stops += 1,
            "marker" => return Err(bad("files with line markers are not supported")),
            "text" if !in_defs && !in_text => seen.words = seen.words.saturating_add(1),
            "image" if !in_defs => seen.pictures = seen.pictures.saturating_add(1),
            "style" => {
                for text in node.children().filter_map(|c| c.text()) {
                    style_bytes += text.len();
                    style_urls.extend(url_ids(text));
                }
            }
            _ => {}
        }
        if style_bytes > MAX_SVG_STYLE_BYTES {
            return Err(bad("the style sheet in the drawing is too long"));
        }
        elements += 1;
        if let Some(id) = node.attribute("id") {
            ids.entry(id).or_insert(node);
        }
        for child in node.children().filter(XmlNode::is_element) {
            stack.push((child, depth + 1));
        }
    }
    let mut sizer = Sizer {
        ids,
        weight: HashMap::new(),
        active: HashSet::new(),
    };
    let mut total = sizer.grown(doc.root_element(), 0)?;
    // A style sheet can point every element at a clip path or pattern. Count the worst case.
    for id in style_urls {
        if let Some(target) = sizer.ids.get(id).copied()
            && copied_when_used(target.tag_name().name())
        {
            let one = sizer.grown(target, 0)?;
            total = total.saturating_add(one.saturating_mul(elements));
        }
    }
    // A gradient can borrow another's stops, and every borrower gets its own copy of them.
    total = total.saturating_add(gradients.saturating_mul(stops));
    if total > MAX_SVG_EXPANDED {
        return Err(DesignError::OverLimit {
            what: "the size of an SVG file once its copies are counted",
            limit: MAX_SVG_EXPANDED as usize,
        });
    }
    Ok(seen)
}

/// Turns the converted tree into paths.
struct Walk {
    k: f64,
    ox: f64,
    oy: f64,
    shapes: Vec<Item>,
    points: usize,
    skipped: SvgSkipped,
}

fn map(ts: Transform, x: f64, y: f64) -> (f64, f64) {
    (
        f64::from(ts.sx) * x + f64::from(ts.kx) * y + f64::from(ts.tx),
        f64::from(ts.ky) * x + f64::from(ts.sy) * y + f64::from(ts.ty),
    )
}

fn alpha(opacity: f32) -> u8 {
    (f64::from(opacity.clamp(0.0, 1.0)) * 255.0).round() as u8
}

fn colour(color: usvg::Color, opacity: f32) -> Colour {
    Colour::Rgba {
        r: color.red,
        g: color.green,
        b: color.blue,
        a: alpha(opacity),
    }
}

impl Walk {
    fn group(&mut self, group: &usvg::Group, opacity: f32, depth: u32) -> Result<(), DesignError> {
        if depth > MAX_SVG_DEPTH {
            return Err(bad("the drawing is nested too deeply"));
        }
        if group.clip_path().is_some() || group.mask().is_some() || !group.filters().is_empty() {
            self.skipped.effects = self.skipped.effects.saturating_add(1);
        }
        let opacity = opacity * group.opacity().get();
        for node in group.children() {
            match node {
                Node::Group(inner) => self.group(inner, opacity, depth + 1)?,
                Node::Path(path) => self.path(path, opacity)?,
                Node::Image(_) => self.skipped.pictures = self.skipped.pictures.saturating_add(1),
                Node::Text(_) => self.skipped.words = self.skipped.words.saturating_add(1),
            }
        }
        Ok(())
    }

    /// A point in hundredths of a millimetre on the page, or none when it is not a usable number.
    fn point(&self, ts: Transform, x: f32, y: f32) -> Option<(f64, f64)> {
        let (x, y) = map(ts, f64::from(x), f64::from(y));
        let (px, py) = (self.ox + x * self.k, self.oy + y * self.k);
        (px.is_finite() && py.is_finite()).then_some((px, py))
    }

    fn path(&mut self, path: &usvg::Path, opacity: f32) -> Result<(), DesignError> {
        if !path.is_visible() {
            return Ok(());
        }
        let ts = path.abs_transform();
        if !ts.is_finite() {
            self.skipped.other = self.skipped.other.saturating_add(1);
            return Ok(());
        }
        let Some(drawn) = self.subpaths(path, ts) else {
            self.skipped.other = self.skipped.other.saturating_add(1);
            return Ok(());
        };
        let (subpaths, count, hull) = drawn;
        if subpaths.len() > MAX_SUBPATHS {
            return Err(DesignError::OverLimit {
                what: "the number of pieces in one shape",
                limit: MAX_SUBPATHS,
            });
        }
        if count > MAX_PATH_POINTS {
            return Err(DesignError::OverLimit {
                what: "the number of points in one shape",
                limit: MAX_PATH_POINTS,
            });
        }
        if subpaths.is_empty() {
            return Ok(());
        }
        self.points += count;
        if self.points > MAX_SVG_POINTS {
            return Err(DesignError::OverLimit {
                what: "the number of points in an SVG file",
                limit: MAX_SVG_POINTS,
            });
        }
        let fill = path
            .fill()
            .and_then(|f| self.paint(f.paint(), f.opacity().get() * opacity, ts, hull));
        let (stroke, stroke_width, cap, join) = match path.stroke() {
            Some(s) => {
                if s.dasharray().is_some() {
                    self.skipped.other = self.skipped.other.saturating_add(1);
                }
                let paint = self.paint(s.paint(), s.opacity().get() * opacity, ts, hull);
                let det = (f64::from(ts.sx) * f64::from(ts.sy)
                    - f64::from(ts.kx) * f64::from(ts.ky))
                .abs();
                let tenths = f64::from(s.width().get()) * det.sqrt() * self.k / 10.0;
                let width = if tenths.is_finite() {
                    (tenths.round() as i64).clamp(0, 200) as i32
                } else {
                    0
                };
                // A line too thin to count as a whole tenth is still drawn, as the thinnest one.
                let width = if width == 0 && tenths > 0.0 { 1 } else { width };
                let cap = match s.linecap() {
                    usvg::LineCap::Butt => Cap::Butt,
                    usvg::LineCap::Round => Cap::Round,
                    usvg::LineCap::Square => Cap::Square,
                };
                let join = match s.linejoin() {
                    usvg::LineJoin::Miter | usvg::LineJoin::MiterClip => Join::Miter,
                    usvg::LineJoin::Round => Join::Round,
                    usvg::LineJoin::Bevel => Join::Bevel,
                };
                (if width == 0 { None } else { paint }, width, cap, join)
            }
            None => (None, 0, Cap::Butt, Join::Miter),
        };
        if fill.is_none() && stroke.is_none() {
            return Ok(());
        }
        if self.shapes.len() >= MAX_SVG_SHAPES {
            return Err(DesignError::OverLimit {
                what: "the number of shapes in an SVG file",
                limit: MAX_SVG_SHAPES,
            });
        }
        let fill_rule = match path.fill().map(usvg::Fill::rule) {
            Some(usvg::FillRule::EvenOdd) => FillRule::Evenodd,
            _ => FillRule::Nonzero,
        };
        let mut item = Item::new(
            0,
            [0, 0, 1, 1],
            ItemBody::Path {
                fill,
                stroke,
                stroke_width,
                cap,
                join,
                fill_rule,
                subpaths,
            },
        );
        item.name = path.id().chars().take(MAX_NAME_CHARS).collect();
        self.shapes.push(item);
        Ok(())
    }

    /// The pieces of a shape in hundredths of a millimetre on the page, the number of points, and the box that
    /// holds them `[left, top, right, bottom]` before they were pulled inside the window. None when a number
    /// cannot be used.
    fn subpaths(
        &self,
        path: &usvg::Path,
        ts: Transform,
    ) -> Option<(Vec<Subpath>, usize, [f64; 4])> {
        let mut out: Vec<Subpath> = Vec::new();
        let mut current: Option<Subpath> = None;
        let mut start = [0, 0];
        let mut last = [0, 0];
        let mut count = 0usize;
        let mut hull = [f64::MAX, f64::MAX, f64::MIN, f64::MIN];
        let mut take = |x: f32, y: f32| -> Option<[i32; 2]> {
            let (px, py) = self.point(ts, x, y)?;
            hull = [
                hull[0].min(px),
                hull[1].min(py),
                hull[2].max(px),
                hull[3].max(py),
            ];
            Some([
                px.clamp(WINDOW.0, WINDOW.1).round() as i32,
                py.clamp(WINDOW.0, WINDOW.1).round() as i32,
            ])
        };
        let finish = |sub: Option<Subpath>, out: &mut Vec<Subpath>| {
            if let Some(sub) = sub
                && !sub.segments.is_empty()
            {
                out.push(sub);
            }
        };
        for segment in path.data().segments() {
            match segment {
                PathSegment::MoveTo(p) => {
                    finish(current.take(), &mut out);
                    start = take(p.x, p.y)?;
                    last = start;
                    count += 1;
                    current = Some(Subpath {
                        closed: false,
                        start,
                        segments: Vec::new(),
                    });
                }
                PathSegment::LineTo(p) => {
                    let to = take(p.x, p.y)?;
                    let sub = current.get_or_insert_with(|| Subpath {
                        closed: false,
                        start,
                        segments: Vec::new(),
                    });
                    sub.segments.push(Segment::Line(to));
                    last = to;
                    count += 1;
                }
                PathSegment::QuadTo(q, p) => {
                    let (q, to) = (take(q.x, q.y)?, take(p.x, p.y)?);
                    let from = last;
                    // A curve with one handle is a curve with two handles, each two thirds of the way.
                    let third = |a: i32, b: i32| {
                        (f64::from(a) + (f64::from(b) - f64::from(a)) * 2.0 / 3.0).round() as i32
                    };
                    let seg = Segment::Cubic([
                        third(from[0], q[0]),
                        third(from[1], q[1]),
                        third(to[0], q[0]),
                        third(to[1], q[1]),
                        to[0],
                        to[1],
                    ]);
                    let sub = current.get_or_insert_with(|| Subpath {
                        closed: false,
                        start,
                        segments: Vec::new(),
                    });
                    sub.segments.push(seg);
                    last = to;
                    count += 1;
                }
                PathSegment::CubicTo(a, b, p) => {
                    let (a, b, to) = (take(a.x, a.y)?, take(b.x, b.y)?, take(p.x, p.y)?);
                    let sub = current.get_or_insert_with(|| Subpath {
                        closed: false,
                        start,
                        segments: Vec::new(),
                    });
                    sub.segments
                        .push(Segment::Cubic([a[0], a[1], b[0], b[1], to[0], to[1]]));
                    last = to;
                    count += 1;
                }
                PathSegment::Close => {
                    if let Some(sub) = current.as_mut() {
                        sub.closed = true;
                    }
                    finish(current.take(), &mut out);
                    last = start;
                }
            }
            if out.len() > MAX_SUBPATHS || count > MAX_PATH_POINTS {
                // Too big either way. The caller refuses the file with the exact reason.
                return Some((out, count.max(MAX_PATH_POINTS + 1), hull));
            }
        }
        finish(current.take(), &mut out);
        Some((out, count, hull))
    }

    /// The paint for a fill or a stroke. Patterns cannot be kept, so they are counted and left out.
    fn paint(
        &mut self,
        paint: &usvg::Paint,
        opacity: f32,
        ts: Transform,
        hull: [f64; 4],
    ) -> Option<Paint> {
        match paint {
            usvg::Paint::Color(c) => Some(Paint::Solid(colour(*c, opacity))),
            usvg::Paint::LinearGradient(g) => self.linear(g, opacity, ts, hull),
            usvg::Paint::RadialGradient(g) => self.radial(g, opacity, ts, hull),
            usvg::Paint::Pattern(_) => {
                self.skipped.effects = self.skipped.effects.saturating_add(1);
                None
            }
        }
    }

    fn stops(&mut self, stops: &[usvg::Stop], opacity: f32, map: impl Fn(f64) -> f64) -> Vec<Stop> {
        let mut out: Vec<Stop> = Vec::new();
        let mut last = 0;
        for stop in stops {
            let offset = ((map(f64::from(stop.offset().get())) * 1000.0)
                .round()
                .clamp(0.0, 1000.0) as i32)
                .max(last);
            last = offset;
            out.push(Stop {
                offset,
                color: colour(stop.color(), stop.opacity().get() * opacity),
            });
        }
        if let (Some(first), Some(end)) = (out.first().copied(), out.last().copied()) {
            if first.offset > 0 {
                out.insert(
                    0,
                    Stop {
                        offset: 0,
                        color: first.color,
                    },
                );
            }
            if end.offset < 1000 {
                out.push(Stop {
                    offset: 1000,
                    color: end.color,
                });
            }
        }
        if out.len() > MAX_GRADIENT_STOPS {
            // Keep the first and the last and spread the rest evenly.
            self.skipped.other = self.skipped.other.saturating_add(1);
            let n = out.len();
            out = (0..MAX_GRADIENT_STOPS)
                .map(|i| out[i * (n - 1) / (MAX_GRADIENT_STOPS - 1)])
                .collect();
        }
        out
    }

    /// A plain colour for a blend that cannot be drawn: its last stop.
    fn flat(stops: &[usvg::Stop], opacity: f32) -> Option<Paint> {
        stops
            .last()
            .map(|s| Paint::Solid(colour(s.color(), s.opacity().get() * opacity)))
    }

    /// A point of a blend, in hundredths of a millimetre on the page. The blend's own turn is applied first.
    fn blend_point(&self, ts: Transform, blend: Transform, x: f32, y: f32) -> (f64, f64) {
        let (bx, by) = map(blend, f64::from(x), f64::from(y));
        let (fx, fy) = map(ts, bx, by);
        (self.ox + fx * self.k, self.oy + fy * self.k)
    }

    fn linear(
        &mut self,
        g: &usvg::LinearGradient,
        opacity: f32,
        ts: Transform,
        hull: [f64; 4],
    ) -> Option<Paint> {
        let (width, height) = (hull[2] - hull[0], hull[3] - hull[1]);
        let stops = g.stops();
        if stops.len() < 2
            || !(width > 0.0 && height > 0.0 && width.is_finite() && height.is_finite())
        {
            return Self::flat(stops, opacity);
        }
        if g.spread_method() != usvg::SpreadMethod::Pad {
            self.skipped.other = self.skipped.other.saturating_add(1);
        }
        let blend = g.transform();
        let (sx, sy) = self.blend_point(ts, blend, g.x1(), g.y1());
        let (ex, ey) = self.blend_point(ts, blend, g.x2(), g.y2());
        // Both ends as shares of the box: (0, 0) is its top left corner and (1, 1) the bottom right.
        let (s0, s1) = ((sx - hull[0]) / width, (sy - hull[1]) / height);
        let (dx, dy) = ((ex - hull[0]) / width - s0, (ey - hull[1]) / height - s1);
        let length = (dx * dx + dy * dy).sqrt();
        if !(length.is_finite() && length > 1e-9) {
            return Self::flat(stops, opacity);
        }
        let (ux, uy) = (dx / length, dy / length);
        // The editor always runs a blend through the middle of the box and one box long, so move and stretch the
        // stops to give the same look.
        let shift = 0.5 - ((0.5 - s0) * ux + (0.5 - s1) * uy);
        let angle = (uy.atan2(ux).to_degrees() * 10.0)
            .round()
            .rem_euclid(3600.0) as i32
            % 3600;
        let stops = self.stops(stops, opacity, |t| shift + length * t);
        Some(Paint::Gradient(Gradient::Linear { angle, stops }))
    }

    fn radial(
        &mut self,
        g: &usvg::RadialGradient,
        opacity: f32,
        ts: Transform,
        hull: [f64; 4],
    ) -> Option<Paint> {
        let (width, height) = (hull[2] - hull[0], hull[3] - hull[1]);
        let stops = g.stops();
        if stops.len() < 2
            || !(width > 0.0 && height > 0.0 && width.is_finite() && height.is_finite())
        {
            return Self::flat(stops, opacity);
        }
        if g.spread_method() != usvg::SpreadMethod::Pad {
            self.skipped.other = self.skipped.other.saturating_add(1);
        }
        let blend = g.transform();
        let (cx, cy) = self.blend_point(ts, blend, g.cx(), g.cy());
        let (rx, ry) = self.blend_point(ts, blend, g.cx() + g.r().get(), g.cy());
        let radius = ((rx - cx).powi(2) + (ry - cy).powi(2)).sqrt();
        let share = |v: f64| {
            if v.is_finite() {
                (v * 1000.0).round().clamp(-1000.0, 2000.0) as i32
            } else {
                500
            }
        };
        let radius = if radius.is_finite() {
            (radius / width * 1000.0).round().clamp(1.0, 2000.0) as i32
        } else {
            500
        };
        let stops = self.stops(stops, opacity, |t| t);
        Some(Paint::Gradient(Gradient::Radial {
            cx: share((cx - hull[0]) / width),
            cy: share((cy - hull[1]) / height),
            radius,
            stops,
        }))
    }
}
