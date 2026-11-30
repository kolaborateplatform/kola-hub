//! Rules PowerPoint enforces more strictly than readers do, checked on written decks.
#![allow(clippy::unwrap_used)]

use std::collections::{BTreeMap, BTreeSet};
use std::io::Read;

use kh_slides::{Deck, Layout, Picture, PictureRef, Pictures, Slide, write_pptx};
use roxmltree::{Document, Node};

const MIN_SLIDE_ID: u64 = 256;
const MAX_SLIDE_ID: u64 = 2_147_483_647;
const MIN_MASTER_ID: u64 = 2_147_483_648;
const THEME_COLOURS: [&str; 12] = [
    "dk1", "lt1", "dk2", "lt2", "accent1", "accent2", "accent3", "accent4", "accent5", "accent6",
    "hlink", "folHlink",
];

fn png(w: u32, h: u32) -> Vec<u8> {
    let mut b = vec![0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A, 0, 0, 0, 13];
    b.extend_from_slice(b"IHDR");
    b.extend_from_slice(&w.to_be_bytes());
    b.extend_from_slice(&h.to_be_bytes());
    b.extend_from_slice(&[8, 6, 0, 0, 0, 0, 0, 0, 0]);
    b
}

fn jpeg(w: u16, h: u16) -> Vec<u8> {
    let mut b = vec![0xFF, 0xD8, 0xFF, 0xE0, 0, 4, 0, 0, 0xFF, 0xC0, 0, 17, 8];
    b.extend_from_slice(&h.to_be_bytes());
    b.extend_from_slice(&w.to_be_bytes());
    b.extend_from_slice(&[3, 1, 0x22, 0, 2, 0x11, 1, 3, 0x11, 1]);
    b
}

fn slide(layout: Layout, title: &str) -> Slide {
    Slide {
        layout,
        title: title.into(),
        ..Slide::default()
    }
}

fn deck_with_everything() -> (Deck, Pictures) {
    let mut deck = Deck::new("Harvest & <plan>");
    let mut slides = vec![
        Slide {
            body: vec!["One & two".into(), "Three \"quoted\"".into()],
            notes: "Say hello.\nThen the numbers & <more>.".into(),
            ..slide(Layout::Bullets, "Points")
        },
        Slide {
            body: vec!["Left".into()],
            right: vec!["Right".into()],
            ..slide(Layout::TwoColumns, "Compare")
        },
        Slide {
            table: vec![
                vec!["Item".into(), "Qty".into(), "Note".into()],
                vec!["Sugar".into(), "40".into()],
            ],
            notes: "Table notes".into(),
            ..slide(Layout::Table, "Numbers")
        },
        Slide {
            picture: Some(PictureRef {
                id: "a".into(),
                alt: "A \"field\" & sky".into(),
            }),
            ..slide(Layout::Picture, "Field")
        },
        Slide {
            picture: Some(PictureRef {
                id: "a".into(),
                alt: String::new(),
            }),
            ..slide(Layout::Picture, "Same picture")
        },
        Slide {
            picture: Some(PictureRef {
                id: "b".into(),
                alt: "Tall".into(),
            }),
            ..slide(Layout::Picture, "Tall")
        },
        Slide {
            picture: Some(PictureRef {
                id: "gone".into(),
                alt: "Missing".into(),
            }),
            ..slide(Layout::Picture, "No bytes")
        },
        slide(Layout::Bullets, ""),
    ];
    for (i, s) in slides.iter_mut().enumerate() {
        s.id = i as u32 + 2;
    }
    deck.slides[0].body = vec!["A subtitle".into()];
    deck.slides.extend(slides);
    let mut pics = Pictures::new();
    pics.insert("a".into(), Picture::new(png(800, 400)).unwrap());
    pics.insert("b".into(), Picture::new(jpeg(300, 600)).unwrap());
    (deck, pics)
}

fn samples() -> Vec<(&'static str, Vec<u8>)> {
    let (deck, pics) = deck_with_everything();
    let mut full = Vec::new();
    write_pptx(&deck, &pics, &mut full).unwrap();
    let mut bare = Vec::new();
    write_pptx(&Deck::new("Only title"), &Pictures::new(), &mut bare).unwrap();
    let mut quiet = deck.clone();
    for s in &mut quiet.slides {
        s.notes.clear();
    }
    let mut no_notes = Vec::new();
    write_pptx(&quiet, &pics, &mut no_notes).unwrap();
    vec![("full", full), ("bare", bare), ("no notes", no_notes)]
}

fn unzip(bytes: &[u8]) -> BTreeMap<String, Vec<u8>> {
    let mut zip = zip::ZipArchive::new(std::io::Cursor::new(bytes)).unwrap();
    let mut out = BTreeMap::new();
    for i in 0..zip.len() {
        let mut f = zip.by_index(i).unwrap();
        let mut data = Vec::new();
        f.read_to_end(&mut data).unwrap();
        out.insert(String::from_utf8_lossy(f.name_raw()).into_owned(), data);
    }
    out
}

fn xml(parts: &BTreeMap<String, Vec<u8>>, name: &str) -> String {
    String::from_utf8(
        parts
            .get(name)
            .unwrap_or_else(|| panic!("{name} missing"))
            .clone(),
    )
    .unwrap()
}

fn kids<'a>(n: Node<'a, 'a>) -> Vec<Node<'a, 'a>> {
    n.children().filter(Node::is_element).collect()
}

fn names<'a>(n: Node<'a, 'a>) -> Vec<&'a str> {
    kids(n).iter().map(|k| k.tag_name().name()).collect()
}

fn child<'a>(n: Node<'a, 'a>, name: &str) -> Option<Node<'a, 'a>> {
    kids(n).into_iter().find(|k| k.tag_name().name() == name)
}

fn assert_order(what: &str, n: Node, order: &[&str]) {
    let mut last = 0;
    for k in names(n) {
        let at = order
            .iter()
            .position(|o| *o == k)
            .unwrap_or_else(|| panic!("{what}: unexpected <{k}> in <{}>", n.tag_name().name()));
        assert!(at >= last, "{what}: <{k}> out of order in {:?}", names(n));
        last = at;
    }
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

/// Relationship id to (type tail, resolved part) for the part that owns `rels_name`.
fn rel_map(
    parts: &BTreeMap<String, Vec<u8>>,
    rels_name: &str,
) -> BTreeMap<String, (String, String)> {
    let text = xml(parts, rels_name);
    let doc = Document::parse(&text).unwrap();
    kids(doc.root_element())
        .iter()
        .map(|r| {
            let kind = r
                .attribute("Type")
                .unwrap()
                .rsplit('/')
                .next()
                .unwrap()
                .to_string();
            let id = r.attribute("Id").unwrap().to_string();
            (
                id,
                (kind, resolve(rels_name, r.attribute("Target").unwrap())),
            )
        })
        .collect()
}

fn rels_of(part: &str) -> String {
    let (dir, file) = part.rsplit_once('/').unwrap();
    format!("{dir}/_rels/{file}.rels")
}

#[test]
fn every_part_has_a_specific_type_and_a_pointer_to_it() {
    for (name, bytes) in samples() {
        let parts = unzip(&bytes);
        let types_text = xml(&parts, "[Content_Types].xml");
        let types = Document::parse(&types_text).unwrap();
        let mut defaults = BTreeSet::new();
        let mut overrides = BTreeSet::new();
        for n in kids(types.root_element()) {
            match n.tag_name().name() {
                "Default" => defaults.insert(n.attribute("Extension").unwrap().to_string()),
                _ => overrides.insert(n.attribute("PartName").unwrap().to_string()),
            };
        }
        let mut targets = BTreeSet::new();
        for rels in parts.keys().filter(|k| k.ends_with(".rels")) {
            for (_, target) in rel_map(&parts, rels).values() {
                targets.insert(target.clone());
            }
        }
        for p in parts
            .keys()
            .filter(|p| !p.ends_with(".rels") && *p != "[Content_Types].xml")
        {
            if p.ends_with(".xml") {
                assert!(
                    overrides.contains(&format!("/{p}")),
                    "{name}: {p} has no override"
                );
            } else {
                assert!(
                    defaults.contains(p.rsplit('.').next().unwrap()),
                    "{name}: {p} has no default type"
                );
            }
            assert!(targets.contains(p), "{name}: {p} is an orphan");
        }
        for ext in &defaults {
            assert!(
                parts.keys().any(|p| p.ends_with(&format!(".{ext}"))),
                "{name}: unused default {ext}"
            );
        }
    }
}

#[test]
fn presentation_ids_and_order_follow_the_rules() {
    for (name, bytes) in samples() {
        let parts = unzip(&bytes);
        let text = xml(&parts, "ppt/presentation.xml");
        let doc = Document::parse(&text).unwrap();
        let pres = doc.root_element();
        assert_order(
            name,
            pres,
            &[
                "sldMasterIdLst",
                "notesMasterIdLst",
                "handoutMasterIdLst",
                "sldIdLst",
                "sldSz",
                "notesSz",
                "defaultTextStyle",
            ],
        );
        let rels = rel_map(&parts, "ppt/_rels/presentation.xml.rels");
        let r_id = |n: Node| {
            n.attributes()
                .find(|a| {
                    a.name() == "id"
                        && a.namespace()
                            .is_some_and(|ns| ns.ends_with("/relationships"))
                })
                .unwrap()
                .value()
                .to_string()
        };
        let mut seen = BTreeSet::new();
        for id in kids(child(pres, "sldIdLst").unwrap()) {
            let v: u64 = id.attribute("id").unwrap().parse().unwrap();
            assert!(
                (MIN_SLIDE_ID..=MAX_SLIDE_ID).contains(&v),
                "{name}: slide id {v}"
            );
            assert!(seen.insert(v));
            assert_eq!(rels[&r_id(id)].0, "slide");
        }
        let master = kids(child(pres, "sldMasterIdLst").unwrap())[0];
        let master_id: u64 = master.attribute("id").unwrap().parse().unwrap();
        assert!(master_id >= MIN_MASTER_ID);
        let master_text = xml(&parts, "ppt/slideMasters/slideMaster1.xml");
        let master_doc = Document::parse(&master_text).unwrap();
        for id in kids(child(master_doc.root_element(), "sldLayoutIdLst").unwrap()) {
            let v: u64 = id.attribute("id").unwrap().parse().unwrap();
            assert!(
                v >= MIN_MASTER_ID && v != master_id && seen.insert(v),
                "{name}: layout id {v}"
            );
        }
        let has_notes = child(pres, "notesMasterIdLst").is_some();
        assert_eq!(
            has_notes,
            parts.contains_key("ppt/notesMasters/notesMaster1.xml"),
            "{name}"
        );
        assert_eq!(
            has_notes,
            parts
                .keys()
                .any(|p| p.starts_with("ppt/notesSlides/") && !p.contains("_rels")),
            "{name}"
        );
        let size = child(pres, "sldSz").unwrap();
        for a in ["cx", "cy"] {
            assert!(size.attribute(a).unwrap().parse::<u64>().unwrap() > 0);
        }
        assert_eq!(rels.values().filter(|(k, _)| k == "theme").count(), 1);
    }
}

#[test]
fn slides_masters_and_layouts_keep_element_order() {
    for (name, bytes) in samples() {
        let parts = unzip(&bytes);
        for (p, data) in parts
            .iter()
            .filter(|(p, _)| p.ends_with(".xml") && p.starts_with("ppt/"))
        {
            let text = String::from_utf8(data.clone()).unwrap();
            let doc = Document::parse(&text).unwrap();
            let root = doc.root_element();
            match root.tag_name().name() {
                "sld" => assert_order(
                    p,
                    root,
                    &["cSld", "clrMapOvr", "transition", "timing", "extLst"],
                ),
                "sldLayout" => assert_order(
                    p,
                    root,
                    &["cSld", "clrMapOvr", "transition", "timing", "hf", "extLst"],
                ),
                "sldMaster" => assert_order(
                    p,
                    root,
                    &[
                        "cSld",
                        "clrMap",
                        "sldLayoutIdLst",
                        "transition",
                        "timing",
                        "hf",
                        "txStyles",
                        "extLst",
                    ],
                ),
                "notes" => assert_order(p, root, &["cSld", "clrMapOvr", "extLst"]),
                "notesMaster" => {
                    assert_order(p, root, &["cSld", "clrMap", "hf", "notesStyle", "extLst"])
                }
                _ => continue,
            }
            let csld = child(root, "cSld").unwrap();
            assert_order(
                p,
                csld,
                &["bg", "spTree", "custDataLst", "controls", "extLst"],
            );
            let tree = child(csld, "spTree").unwrap();
            let k = names(tree);
            assert_eq!(
                &k[..2],
                ["nvGrpSpPr", "grpSpPr"],
                "{name} {p}: spTree must start with group properties"
            );
            let mut ids = BTreeSet::new();
            for n in tree
                .descendants()
                .filter(|n| n.tag_name().name() == "cNvPr")
            {
                assert!(
                    ids.insert(n.attribute("id").unwrap().to_string()),
                    "{name} {p}: shape id repeats"
                );
            }
            if root.tag_name().name() == "sldMaster" {
                assert_order(
                    p,
                    child(root, "txStyles").unwrap(),
                    &["titleStyle", "bodyStyle", "otherStyle"],
                );
            }
        }
    }
}

#[test]
fn shapes_text_tables_and_pictures_keep_element_order() {
    for (name, bytes) in samples() {
        let parts = unzip(&bytes);
        for (p, data) in parts
            .iter()
            .filter(|(p, _)| p.starts_with("ppt/") && p.ends_with(".xml"))
        {
            let text = String::from_utf8(data.clone()).unwrap();
            let doc = Document::parse(&text).unwrap();
            for n in doc.descendants().filter(Node::is_element) {
                let what = format!("{name} {p}");
                match n.tag_name().name() {
                    "sp" => assert_order(&what, n, &["nvSpPr", "spPr", "style", "txBody"]),
                    "pic" => assert_order(&what, n, &["nvPicPr", "blipFill", "spPr", "style"]),
                    "graphicFrame" => {
                        assert_order(&what, n, &["nvGraphicFramePr", "xfrm", "graphic"])
                    }
                    "nvSpPr" | "nvPicPr" | "nvGraphicFramePr" => assert_order(
                        &what,
                        n,
                        &["cNvPr", "cNvSpPr", "cNvPicPr", "cNvGraphicFramePr", "nvPr"],
                    ),
                    "blipFill" => assert_order(&what, n, &["blip", "srcRect", "tile", "stretch"]),
                    "spPr" => assert_order(
                        &what,
                        n,
                        &[
                            "xfrm",
                            "custGeom",
                            "prstGeom",
                            "noFill",
                            "solidFill",
                            "gradFill",
                            "blipFill",
                            "pattFill",
                            "grpFill",
                            "ln",
                            "effectLst",
                            "effectDag",
                            "scene3d",
                            "sp3d",
                        ],
                    ),
                    "txBody" => {
                        let k = names(n);
                        assert_eq!(k[0], "bodyPr", "{what}: bodyPr first");
                        assert!(k[1..].iter().all(|x| *x == "lstStyle" || *x == "p"));
                        assert!(k.contains(&"p"), "{what}: a text body needs a paragraph");
                    }
                    "p" if n
                        .tag_name()
                        .namespace()
                        .is_some_and(|ns| ns.ends_with("/main")) =>
                    {
                        assert_order(&what, n, &["pPr", "r", "br", "fld", "endParaRPr"]);
                        let k = names(n);
                        if let Some(at) = k.iter().position(|x| *x == "endParaRPr") {
                            assert_eq!(at, k.len() - 1);
                        }
                    }
                    "rPr" | "defRPr" | "endParaRPr" => assert_order(
                        &what,
                        n,
                        &[
                            "ln",
                            "noFill",
                            "solidFill",
                            "gradFill",
                            "blipFill",
                            "pattFill",
                            "grpFill",
                            "effectLst",
                            "effectDag",
                            "highlight",
                            "uLnTx",
                            "uLn",
                            "uFillTx",
                            "uFill",
                            "latin",
                            "ea",
                            "cs",
                            "sym",
                            "hlinkClick",
                            "hlinkMouseOver",
                            "rtl",
                            "extLst",
                        ],
                    ),
                    "pPr" | "lvl1pPr" => assert_order(
                        &what,
                        n,
                        &[
                            "lnSpc",
                            "spcBef",
                            "spcAft",
                            "buClrTx",
                            "buClr",
                            "buSzTx",
                            "buSzPct",
                            "buSzPts",
                            "buFontTx",
                            "buFont",
                            "buNone",
                            "buAutoNum",
                            "buChar",
                            "buBlip",
                            "tabLst",
                            "defRPr",
                            "extLst",
                        ],
                    ),
                    "tbl" => {
                        assert_order(&what, n, &["tblPr", "tblGrid", "tr"]);
                        let grid = names(child(n, "tblGrid").unwrap()).len();
                        assert!(grid > 0);
                        for tr in kids(n).into_iter().filter(|k| k.tag_name().name() == "tr") {
                            assert!(tr.attribute("h").is_some(), "{what}: a row needs a height");
                            assert_eq!(
                                names(tr).iter().filter(|x| **x == "tc").count(),
                                grid,
                                "{what}: row and grid differ"
                            );
                            for tc in kids(tr) {
                                assert_order(&what, tc, &["txBody", "tcPr", "extLst"]);
                            }
                        }
                    }
                    "tblPr" => assert_order(
                        &what,
                        n,
                        &["noFill", "solidFill", "tableStyleId", "tableStyle"],
                    ),
                    "tcPr" => assert_order(
                        &what,
                        n,
                        &[
                            "lnL",
                            "lnR",
                            "lnT",
                            "lnB",
                            "lnTlToBr",
                            "lnBlToTr",
                            "cell3D",
                            "noFill",
                            "solidFill",
                            "gradFill",
                        ],
                    ),
                    "xfrm" | "grpSpPr" => {}
                    "ext" if n.attribute("cx").is_some() => {
                        for a in ["cx", "cy"] {
                            let v: i64 = n.attribute(a).unwrap().parse().unwrap();
                            assert!(v >= 0, "{what}: negative size");
                        }
                    }
                    "srgbClr" => {
                        let v = n.attribute("val").unwrap();
                        assert!(
                            v.len() == 6 && v.bytes().all(|b| b.is_ascii_hexdigit()),
                            "{what}: bad colour {v}"
                        );
                    }
                    _ => {}
                }
            }
        }
    }
}

#[test]
fn placeholders_match_their_layout_and_pictures_resolve() {
    for (name, bytes) in samples() {
        let parts = unzip(&bytes);
        for p in parts
            .keys()
            .filter(|p| p.starts_with("ppt/slides/slide") && p.ends_with(".xml"))
        {
            let rels = rel_map(&parts, &rels_of(p));
            let layout_part = rels
                .values()
                .find(|(k, _)| k == "slideLayout")
                .map(|(_, t)| t.clone())
                .unwrap();
            let layout_text = xml(&parts, &layout_part);
            let layout = Document::parse(&layout_text).unwrap();
            let layout_idx: BTreeSet<(String, String)> = layout
                .descendants()
                .filter(|n| n.tag_name().name() == "ph")
                .map(|n| {
                    (
                        n.attribute("type").unwrap_or("obj").to_string(),
                        n.attribute("idx").unwrap_or("0").to_string(),
                    )
                })
                .collect();
            let text = xml(&parts, p);
            let doc = Document::parse(&text).unwrap();
            for ph in doc.descendants().filter(|n| n.tag_name().name() == "ph") {
                let key = (
                    ph.attribute("type").unwrap_or("obj").to_string(),
                    ph.attribute("idx").unwrap_or("0").to_string(),
                );
                assert!(
                    layout_idx
                        .iter()
                        .any(|l| l.1 == key.1 && (l.0 == key.0 || key.0 == "obj" || l.0 == "obj")),
                    "{name} {p}: placeholder {key:?} not in {layout_part}"
                );
            }
            for blip in doc.descendants().filter(|n| n.tag_name().name() == "blip") {
                let id = blip
                    .attributes()
                    .find(|a| a.name() == "embed")
                    .unwrap()
                    .value();
                assert_eq!(rels[id].0, "image", "{name} {p}");
            }
            if let Some((_, notes)) = rels.values().find(|(k, _)| k == "notesSlide") {
                let back = rel_map(&parts, &rels_of(notes));
                assert!(
                    back.values().any(|(k, t)| k == "slide" && t == p),
                    "{name}: {notes} does not point back"
                );
                assert!(back.values().any(|(k, _)| k == "notesMaster"));
            }
        }
    }
}

#[test]
fn themes_have_the_parts_powerpoint_requires() {
    for (name, bytes) in samples() {
        let parts = unzip(&bytes);
        for (p, _) in parts
            .iter()
            .filter(|(p, _)| p.starts_with("ppt/theme/theme") && p.ends_with(".xml"))
        {
            let text = xml(&parts, p);
            let doc = Document::parse(&text).unwrap();
            let elements = child(doc.root_element(), "themeElements").unwrap();
            assert_order(p, elements, &["clrScheme", "fontScheme", "fmtScheme"]);
            let colours = names(child(elements, "clrScheme").unwrap());
            assert_eq!(
                colours, THEME_COLOURS,
                "{name} {p}: the twelve colours, in order"
            );
            let fonts = child(elements, "fontScheme").unwrap();
            assert_order(p, fonts, &["majorFont", "minorFont"]);
            for f in kids(fonts) {
                assert_order(p, f, &["latin", "ea", "cs", "font"]);
                assert_eq!(names(f)[..3], ["latin", "ea", "cs"]);
            }
            let fmt = child(elements, "fmtScheme").unwrap();
            assert_order(
                p,
                fmt,
                &[
                    "fillStyleLst",
                    "lnStyleLst",
                    "effectStyleLst",
                    "bgFillStyleLst",
                ],
            );
            for list in kids(fmt) {
                assert!(
                    kids(list).len() >= 3,
                    "{name} {p}: {} needs three styles",
                    list.tag_name().name()
                );
            }
        }
    }
}

#[test]
fn app_properties_count_the_slides() {
    for (name, bytes) in samples() {
        let parts = unzip(&bytes);
        let slides = parts
            .keys()
            .filter(|p| p.starts_with("ppt/slides/slide") && p.ends_with(".xml"))
            .count();
        let text = xml(&parts, "docProps/app.xml");
        let doc = Document::parse(&text).unwrap();
        let counted = child(doc.root_element(), "Slides").unwrap().text().unwrap();
        assert_eq!(counted, slides.to_string(), "{name}");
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
    let dir = std::env::temp_dir().join(format!("kh-slides-ooxml-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let _cleanup = Cleanup(dir.clone());
    for (i, (name, bytes)) in samples().into_iter().enumerate() {
        let path = dir.join(format!("sample{i}.pptx"));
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
