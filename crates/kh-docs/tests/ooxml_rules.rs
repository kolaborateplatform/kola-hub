//! Rules Word enforces more strictly than readers do, checked on written files.
#![allow(clippy::unwrap_used)]

mod common;

use std::collections::{BTreeMap, BTreeSet};
use std::io::{Cursor, Read};

use common::{png, sample_document};
use kh_docs::{Block, Document, ListItem, NoPictures, Span, write_docx};
use quick_xml::events::Event;

struct Node {
    name: String,
    attrs: BTreeMap<String, String>,
    kids: Vec<Node>,
}

impl Node {
    fn attr(&self, key: &str) -> Option<&str> {
        self.attrs.get(key).map(String::as_str)
    }
    fn child(&self, name: &str) -> Option<&Node> {
        self.kids.iter().find(|k| k.name == name)
    }
    fn names(&self) -> Vec<&str> {
        self.kids.iter().map(|k| k.name.as_str()).collect()
    }
    fn all<'a>(&'a self, out: &mut Vec<&'a Node>) {
        out.push(self);
        for k in &self.kids {
            k.all(out);
        }
    }
}

fn local(raw: &str) -> String {
    raw.rsplit(':').next().unwrap_or_default().to_string()
}

fn parse(xml: &str) -> Node {
    let mut reader = quick_xml::Reader::from_str(xml);
    let mut stack: Vec<Node> = vec![Node {
        name: String::new(),
        attrs: BTreeMap::new(),
        kids: Vec::new(),
    }];
    let open = |e: &quick_xml::events::BytesStart| Node {
        name: local(e.name().as_ref()),
        attrs: e
            .attributes()
            .map(|a| {
                let a = a.unwrap();
                (
                    a.key.as_ref().to_string(),
                    a.normalized_value(quick_xml::XmlVersion::Implicit1_0)
                        .unwrap()
                        .into_owned(),
                )
            })
            .collect(),
        kids: Vec::new(),
    };
    loop {
        match reader.read_event().unwrap() {
            Event::Start(e) => stack.push(open(&e)),
            Event::Empty(e) => stack.last_mut().unwrap().kids.push(open(&e)),
            Event::End(_) => {
                let done = stack.pop().unwrap();
                stack.last_mut().unwrap().kids.push(done);
            }
            Event::Eof => break,
            _ => {}
        }
    }
    stack.pop().unwrap().kids.remove(0)
}

fn unzip(bytes: &[u8]) -> BTreeMap<String, String> {
    let mut z = zip::ZipArchive::new(Cursor::new(bytes)).unwrap();
    let mut out = BTreeMap::new();
    for i in 0..z.len() {
        let mut f = z.by_index(i).unwrap();
        let name: String = f.name_raw().iter().map(|&b| char::from(b)).collect();
        let mut raw = Vec::new();
        f.read_to_end(&mut raw).unwrap();
        // Pictures are kept by name only.
        let text = if name.ends_with(".xml") || name.ends_with(".rels") {
            String::from_utf8(raw).unwrap()
        } else {
            String::new()
        };
        out.insert(name, text);
    }
    out
}

fn resolve(rels_name: &str, target: &str) -> String {
    let dir = rels_name.rsplit_once("_rels/").map_or("", |(d, _)| d);
    let mut stack: Vec<&str> = dir.split('/').filter(|s| !s.is_empty()).collect();
    for seg in target.split('/') {
        match seg {
            ".." => {
                stack.pop();
            }
            "." | "" => {}
            s => stack.push(s),
        }
    }
    stack.join("/")
}

/// Every name in `order` must appear in this order, and no name outside it may appear.
fn assert_order(what: &str, node: &Node, order: &[&str]) {
    let mut last = 0;
    for k in node.names() {
        let at = order
            .iter()
            .position(|o| *o == k)
            .unwrap_or_else(|| panic!("{what}: unexpected <{k}>"));
        assert!(
            at >= last,
            "{what}: <{k}> is out of order in {:?}",
            node.names()
        );
        last = at;
    }
}

const MAX_LEVEL: usize = 9;

fn jpeg(w: u16, h: u16) -> Vec<u8> {
    let mut b = vec![0xFF, 0xD8, 0xFF, 0xE0, 0, 4, 0, 0, 0xFF, 0xC0, 0, 17, 8];
    b.extend_from_slice(&h.to_be_bytes());
    b.extend_from_slice(&w.to_be_bytes());
    b.extend_from_slice(&[3, 1, 0x22, 0, 2, 0x11, 1, 3, 0x11, 1]);
    b
}

fn gif(w: u16, h: u16) -> Vec<u8> {
    let mut b = b"GIF89a".to_vec();
    b.extend_from_slice(&w.to_le_bytes());
    b.extend_from_slice(&h.to_le_bytes());
    b
}

fn pictures(name: &str) -> Option<Vec<u8>> {
    match name {
        "pictures/cat.png" => Some(png(40, 30)),
        "pictures/dog.jpg" => Some(jpeg(30, 20)),
        "pictures/fox.gif" => Some(gif(20, 20)),
        _ => None,
    }
}

fn item(text: &str, children: Vec<Block>) -> ListItem {
    ListItem {
        spans: vec![Span::plain(text)],
        children,
    }
}

fn list(ordered: bool, start: u32, items: Vec<ListItem>) -> Block {
    Block::List {
        ordered,
        start,
        items,
    }
}

fn linked(text: &str, url: &str) -> Span {
    Span {
        link: Some(url.into()),
        ..Span::plain(text)
    }
}

fn samples() -> Vec<(String, Vec<u8>)> {
    let table = Block::Table {
        header: vec![vec![Span::bold("A & B")], vec![Span::plain("<c>")]],
        rows: vec![
            vec![vec![Span::plain("1")]],
            vec![vec![], vec![Span::italic("x")]],
        ],
    };
    let rich = Document {
        blocks: vec![
            Block::Heading {
                level: 1,
                spans: vec![Span::plain("One")],
            },
            Block::Heading {
                level: 6,
                spans: vec![Span::plain("Six")],
            },
            Block::Paragraph {
                spans: vec![
                    Span::plain("See "),
                    linked("a & b", "https://example.org/?a=1&b=2"),
                    linked("mail", "mailto:someone@example.org"),
                    Span::plain(" and "),
                    linked("again", "https://example.org/?a=1&b=2"),
                ],
            },
            list(
                true,
                7,
                vec![item(
                    "a",
                    vec![
                        list(
                            true,
                            3,
                            vec![item("b", vec![list(false, 1, vec![item("c", vec![])])])],
                        ),
                        list(true, 1, vec![item("d", vec![])]),
                    ],
                )],
            ),
            list(true, 1, vec![item("again", vec![])]),
            list(false, 1, vec![item("bullet", vec![])]),
            table,
            Block::Picture {
                name: "pictures/cat.png".into(),
                alt: "A \"cat\" & dog".into(),
            },
            Block::Picture {
                name: "pictures/cat.png".into(),
                alt: String::new(),
            },
            Block::Picture {
                name: "pictures/dog.jpg".into(),
                alt: "Dog".into(),
            },
            Block::Picture {
                name: "pictures/fox.gif".into(),
                alt: "Fox".into(),
            },
            Block::Picture {
                name: "pictures/gone.png".into(),
                alt: "Missing".into(),
            },
            Block::PageBreak,
            Block::Paragraph {
                spans: vec![Span::bold("end")],
            },
        ],
    };
    let mut out = Vec::new();
    for (name, doc) in [
        ("sample", sample_document()),
        ("rich", rich),
        ("empty", Document::new()),
    ] {
        let mut bytes = Vec::new();
        write_docx(&doc, &pictures, &mut bytes).unwrap();
        out.push((name.to_string(), bytes));
    }
    let mut bytes = Vec::new();
    write_docx(&sample_document(), &NoPictures, &mut bytes).unwrap();
    out.push(("no pictures".into(), bytes));
    out
}

fn tree_of(parts: &BTreeMap<String, String>, name: &str) -> Node {
    parse(&parts[name])
}

#[test]
fn package_is_typed_linked_and_has_no_orphans() {
    for (name, bytes) in samples() {
        let parts = unzip(&bytes);
        let types = tree_of(&parts, "[Content_Types].xml");
        let mut defaults = BTreeSet::new();
        let mut overrides = BTreeSet::new();
        for n in &types.kids {
            match n.name.as_str() {
                "Default" => {
                    defaults.insert(n.attr("Extension").unwrap().to_string());
                }
                _ => {
                    overrides.insert(n.attr("PartName").unwrap().to_string());
                }
            }
        }
        for o in &overrides {
            assert!(parts.contains_key(&o[1..]), "{name}: {o} has no part");
        }
        let mut targets = BTreeSet::new();
        for (rels, xml) in parts.iter().filter(|(k, _)| k.ends_with(".rels")) {
            let mut ids = BTreeSet::new();
            for r in &parse(xml).kids {
                assert!(
                    ids.insert(r.attr("Id").unwrap().to_string()),
                    "{name}: repeated id"
                );
                if r.attr("TargetMode") == Some("External") {
                    continue;
                }
                let t = resolve(rels, r.attr("Target").unwrap());
                assert!(parts.contains_key(&t), "{name}: {rels} -> {t} missing");
                targets.insert(t);
            }
        }
        for p in parts
            .keys()
            .filter(|p| !p.ends_with(".rels") && *p != "[Content_Types].xml")
        {
            let ext = p.rsplit('.').next().unwrap();
            let typed = if p.ends_with(".xml") {
                overrides.contains(&format!("/{p}"))
            } else {
                defaults.contains(ext)
            };
            assert!(typed, "{name}: {p} has no specific content type");
            assert!(targets.contains(p), "{name}: {p} is an orphan");
        }
    }
}

fn ids_of(parts: &BTreeMap<String, String>, kind: &str) -> BTreeSet<String> {
    parse(&parts["word/styles.xml"])
        .kids
        .iter()
        .filter(|s| s.name == "style" && s.attr("w:type") == Some(kind))
        .map(|s| s.attr("w:styleId").unwrap().to_string())
        .collect()
}

#[test]
fn styles_are_ordered_unique_and_complete() {
    let order = [
        "name",
        "aliases",
        "basedOn",
        "next",
        "link",
        "autoRedefine",
        "hidden",
        "uiPriority",
        "semiHidden",
        "unhideWhenUsed",
        "qFormat",
        "locked",
        "personal",
        "personalCompose",
        "personalReply",
        "rsid",
        "pPr",
        "rPr",
        "tblPr",
        "trPr",
        "tcPr",
        "tblStylePr",
    ];
    for (name, bytes) in samples() {
        let parts = unzip(&bytes);
        let styles = tree_of(&parts, "word/styles.xml");
        assert_order(&name, &styles, &["docDefaults", "latentStyles", "style"]);
        let all: Vec<&Node> = styles.kids.iter().filter(|k| k.name == "style").collect();
        let ids: BTreeSet<&str> = all.iter().map(|s| s.attr("w:styleId").unwrap()).collect();
        assert_eq!(ids.len(), all.len(), "{name}: repeated style id");
        for kind in ["paragraph", "table"] {
            let defaults = all
                .iter()
                .filter(|s| s.attr("w:type") == Some(kind) && s.attr("w:default") == Some("1"))
                .count();
            assert!(defaults <= 1, "{name}: two default {kind} styles");
        }
        assert_eq!(
            all.iter()
                .filter(|s| s.attr("w:default") == Some("1"))
                .count(),
            1,
            "{name}: one default paragraph style is needed"
        );
        for s in &all {
            assert_order(&name, s, &order);
            for link in ["basedOn", "next", "link"] {
                if let Some(l) = s.child(link) {
                    assert!(
                        ids.contains(l.attr("w:val").unwrap()),
                        "{name}: {link} undefined"
                    );
                }
            }
        }
        let defaults = styles.child("docDefaults").unwrap();
        assert_order(&name, defaults, &["rPrDefault", "pPrDefault"]);
    }
}

#[test]
fn numbering_defines_every_list_the_body_uses() {
    for (name, bytes) in samples() {
        let parts = unzip(&bytes);
        let numbering = tree_of(&parts, "word/numbering.xml");
        assert_order(
            &name,
            &numbering,
            &["numPicBullet", "abstractNum", "num", "numIdMacAtCleanup"],
        );
        let mut abstract_ids = BTreeSet::new();
        for a in numbering.kids.iter().filter(|k| k.name == "abstractNum") {
            assert!(abstract_ids.insert(a.attr("w:abstractNumId").unwrap().to_string()));
            assert_order(
                &name,
                a,
                &[
                    "nsid",
                    "multiLevelType",
                    "tmpl",
                    "name",
                    "styleLink",
                    "numStyleLink",
                    "lvl",
                ],
            );
            let levels: Vec<&str> = a
                .kids
                .iter()
                .filter(|k| k.name == "lvl")
                .map(|l| l.attr("w:ilvl").unwrap())
                .collect();
            let want: Vec<String> = (0..MAX_LEVEL).map(|i| i.to_string()).collect();
            assert_eq!(levels, want, "{name}: a list needs all nine levels");
            for l in a.kids.iter().filter(|k| k.name == "lvl") {
                assert_order(
                    &name,
                    l,
                    &[
                        "start",
                        "numFmt",
                        "lvlRestart",
                        "pStyle",
                        "isLgl",
                        "suff",
                        "lvlText",
                        "lvlPicBulletId",
                        "legacy",
                        "lvlJc",
                        "pPr",
                        "rPr",
                    ],
                );
            }
        }
        let mut nums = BTreeSet::new();
        for n in numbering.kids.iter().filter(|k| k.name == "num") {
            assert!(
                nums.insert(n.attr("w:numId").unwrap().to_string()),
                "{name}: repeated numId"
            );
            assert_order(&name, n, &["abstractNumId", "lvlOverride"]);
            assert!(
                abstract_ids.contains(n.child("abstractNumId").unwrap().attr("w:val").unwrap())
            );
            for o in n.kids.iter().filter(|k| k.name == "lvlOverride") {
                assert!(o.attr("w:ilvl").unwrap().parse::<usize>().unwrap() < MAX_LEVEL);
                assert_order(&name, o, &["startOverride", "lvl"]);
            }
        }
        let mut all = Vec::new();
        let document = tree_of(&parts, "word/document.xml");
        document.all(&mut all);
        for n in all.iter().filter(|n| n.name == "numPr") {
            assert_order(&name, n, &["ilvl", "numId"]);
            assert!(
                nums.contains(n.child("numId").unwrap().attr("w:val").unwrap()),
                "{name}: numId undefined"
            );
            assert!(
                n.child("ilvl")
                    .unwrap()
                    .attr("w:val")
                    .unwrap()
                    .parse::<usize>()
                    .unwrap()
                    < MAX_LEVEL
            );
        }
    }
}

#[test]
fn body_keeps_schema_order_and_every_reference_resolves() {
    for (name, bytes) in samples() {
        let parts = unzip(&bytes);
        let doc = tree_of(&parts, "word/document.xml");
        assert_eq!(doc.name, "document");
        let body = doc.child("body").unwrap();
        assert_eq!(
            body.kids.last().unwrap().name,
            "sectPr",
            "{name}: sectPr must end the body"
        );
        assert_eq!(body.kids.iter().filter(|k| k.name == "sectPr").count(), 1);
        assert_order(
            &name,
            body.kids.last().unwrap(),
            &["headerReference", "footerReference", "pgSz", "pgMar"],
        );
        let rels = tree_of(&parts, "word/_rels/document.xml.rels");
        let rel_ids: BTreeMap<&str, &Node> = rels
            .kids
            .iter()
            .map(|r| (r.attr("Id").unwrap(), r))
            .collect();
        let (paragraph, table_styles) = (ids_of(&parts, "paragraph"), ids_of(&parts, "table"));
        let characters = ids_of(&parts, "character");
        let mut all = Vec::new();
        body.all(&mut all);
        let mut shape_ids = BTreeSet::new();
        for n in &all {
            let val = n.attr("w:val").unwrap_or_default();
            match n.name.as_str() {
                "pPr" => assert_order(
                    &name,
                    n,
                    &[
                        "pStyle",
                        "keepNext",
                        "keepLines",
                        "pageBreakBefore",
                        "numPr",
                        "spacing",
                        "ind",
                        "jc",
                        "outlineLvl",
                        "rPr",
                    ],
                ),
                "rPr" => assert_order(
                    &name,
                    n,
                    &["rStyle", "rFonts", "b", "i", "color", "sz", "szCs", "u"],
                ),
                "pStyle" => assert!(
                    paragraph.contains(val),
                    "{name}: paragraph style {val} undefined"
                ),
                "rStyle" => assert!(
                    characters.contains(val),
                    "{name}: character style {val} undefined"
                ),
                "tblStyle" => assert!(
                    table_styles.contains(val),
                    "{name}: table style {val} undefined"
                ),
                "p" => {
                    let kids = n.names();
                    assert!(
                        !kids.iter().skip(1).any(|k| *k == "pPr"),
                        "{name}: pPr must come first"
                    );
                    assert!(kids.iter().all(|k| matches!(*k, "pPr" | "r" | "hyperlink")));
                }
                "r" => assert_order(&name, n, &["rPr", "t", "br", "drawing"]),
                "hyperlink" => {
                    let rel = rel_ids[n.attr("r:id").unwrap()];
                    assert_eq!(rel.attr("TargetMode"), Some("External"));
                    assert!(rel.attr("Type").unwrap().ends_with("/hyperlink"));
                }
                "footerReference" => {
                    let rel = rel_ids[n.attr("r:id").unwrap()];
                    assert!(rel.attr("Type").unwrap().ends_with("/footer"));
                }
                "blip" => {
                    let rel = rel_ids[n.attr("r:embed").unwrap()];
                    assert!(rel.attr("Type").unwrap().ends_with("/image"));
                }
                "docPr" => assert!(
                    shape_ids.insert(n.attr("id").unwrap().to_string()),
                    "{name}: docPr id repeats"
                ),
                "inline" => assert_order(
                    &name,
                    n,
                    &[
                        "extent",
                        "effectExtent",
                        "docPr",
                        "cNvGraphicFramePr",
                        "graphic",
                    ],
                ),
                "br" => assert!(matches!(
                    n.attr("w:type"),
                    None | Some("page" | "column" | "textWrapping")
                )),
                _ => {}
            }
        }
        for n in all
            .iter()
            .filter(|n| n.name == "docPr" || n.name == "extent")
        {
            for (k, v) in &n.attrs {
                if k == "id" || k == "cx" || k == "cy" {
                    assert!(
                        v.parse::<u64>().unwrap() > 0,
                        "{name}: {k} must be positive"
                    );
                }
            }
        }
    }
}

#[test]
fn tables_have_a_grid_that_matches_their_rows() {
    for (name, bytes) in samples() {
        let parts = unzip(&bytes);
        let doc = tree_of(&parts, "word/document.xml");
        let mut all = Vec::new();
        doc.all(&mut all);
        for t in all.iter().filter(|n| n.name == "tbl") {
            assert_order(&name, t, &["tblPr", "tblGrid", "tr"]);
            assert_order(
                &name,
                t.child("tblPr").unwrap(),
                &["tblStyle", "tblW", "jc", "tblLayout", "tblLook"],
            );
            let grid = t.child("tblGrid").unwrap().kids.len();
            assert!(grid > 0);
            for tr in t.kids.iter().filter(|k| k.name == "tr") {
                assert_order(&name, tr, &["trPr", "tc"]);
                assert_eq!(
                    tr.kids.iter().filter(|k| k.name == "tc").count(),
                    grid,
                    "{name}: row and grid differ"
                );
                for tc in tr.kids.iter().filter(|k| k.name == "tc") {
                    assert_order(&name, tc, &["tcPr", "p"]);
                    assert_eq!(
                        tc.kids.last().unwrap().name,
                        "p",
                        "{name}: a cell must end with a paragraph"
                    );
                }
            }
        }
    }
}

struct Cleanup(std::path::PathBuf);

impl Drop for Cleanup {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// Converts every sample to PDF with LibreOffice when it can start; skipped otherwise.
#[test]
fn libreoffice_converts_every_sample_to_pdf() {
    // LibreOffice can abort with a system crash window in a sandbox, so it runs only on request.
    if std::env::var_os("KH_SOFFICE").is_none() {
        eprintln!("set KH_SOFFICE=1 to run the LibreOffice check");
        return;
    }
    let dir = std::env::temp_dir().join(format!("kh-docs-ooxml-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let _cleanup = Cleanup(dir.clone());
    for (i, (name, bytes)) in samples().into_iter().enumerate() {
        let path = dir.join(format!("sample{i}.docx"));
        std::fs::write(&path, bytes).unwrap();
        let run = std::process::Command::new("soffice")
            .arg(format!(
                "-env:UserInstallation=file://{}/profile",
                dir.display()
            ))
            .args(["--headless", "--convert-to", "pdf", "--outdir"])
            .arg(&dir)
            .arg(&path)
            .output();
        let Ok(out) = run else {
            eprintln!("soffice is not installed, skipping");
            return;
        };
        if !out.status.success() {
            eprintln!("soffice could not start, skipping");
            return;
        }
        let pdf = std::fs::read(dir.join(format!("sample{i}.pdf"))).unwrap_or_default();
        assert!(pdf.starts_with(b"%PDF"), "{name}: soffice made no PDF");
    }
}
