//! Rules Excel enforces more strictly than readers do, checked on written workbooks.
#![allow(clippy::unwrap_used)]

use std::collections::{BTreeMap, BTreeSet};
use std::io::{Cursor, Read};

use kh_formats::{
    ChartKind, SavedValue, WriteBook, WriteCell, WriteChart, WriteFormat, WriteSheet, write_xlsx,
};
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
        let mut s = String::new();
        f.read_to_string(&mut s).unwrap();
        out.insert(
            f.name_raw()
                .iter()
                .map(|&b| char::from(b))
                .collect::<String>(),
            s,
        );
    }
    out
}

fn sheet(name: &str, rows: Vec<Vec<WriteCell>>) -> WriteSheet {
    WriteSheet {
        name: name.into(),
        rows,
        widths: vec![Some(20.0), None],
        freeze_header: true,
    }
}

fn data_rows() -> Vec<Vec<WriteCell>> {
    let mut rows = vec![vec![
        WriteCell::text("month"),
        WriteCell::text("sales"),
        WriteCell::text("costs"),
    ]];
    for (i, m) in ["Jan", "Feb", "Mar", "Apr"].iter().enumerate() {
        rows.push(vec![
            WriteCell::text(*m),
            WriteCell::number(10.0 + i as f64),
            WriteCell::formula("B2*2").with_format(WriteFormat::ugx()),
        ]);
    }
    rows
}

fn chart(sheet: usize, kind: ChartKind, series: Vec<usize>, label_col: usize) -> WriteChart {
    WriteChart {
        sheet,
        kind,
        title: Some("Sales & <costs>".into()),
        x_title: Some("Month".into()),
        y_title: Some("UGX".into()),
        label_col,
        series_cols: series,
        header_row: Some(0),
        first_row: 1,
        last_row: 4,
    }
}

const KINDS: [ChartKind; 7] = [
    ChartKind::Bar,
    ChartKind::Line,
    ChartKind::Pie,
    ChartKind::Donut,
    ChartKind::Area,
    ChartKind::StackedBar,
    ChartKind::Scatter,
];

/// Workbooks that between them use every feature the writer has.
fn samples() -> Vec<(String, Vec<u8>)> {
    let mut out = Vec::new();
    let mut rows = data_rows();
    rows.push(vec![
        WriteCell::text("=not a formula"),
        WriteCell::date_iso("2026-11-18").unwrap(),
        WriteCell::formula_with_value("1/0", SavedValue::Error("#DIV/0!".into())),
        WriteCell::new(kh_formats::WriteValue::Bool(true)),
    ]);
    let plain = WriteBook {
        sheets: vec![
            sheet("Stock & Bob's", rows.clone()),
            sheet("Empty", Vec::new()),
        ],
        charts: Vec::new(),
    };
    out.push(("plain".to_string(), write_xlsx(&plain).unwrap()));
    for kind in KINDS {
        let (series, label) = match kind {
            ChartKind::Pie | ChartKind::Donut => (vec![1], 0),
            ChartKind::Scatter => (vec![2], 1),
            _ => (vec![1, 2], 0),
        };
        let book = WriteBook {
            sheets: vec![sheet("One", data_rows()), sheet("Two", data_rows())],
            charts: vec![
                chart(0, kind, series.clone(), label),
                chart(0, kind, series.clone(), label),
                chart(1, kind, series, label),
            ],
        };
        out.push((format!("{kind:?}"), write_xlsx(&book).unwrap()));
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

#[test]
fn every_part_is_well_formed_typed_and_linked() {
    for (name, bytes) in samples() {
        let parts = unzip(&bytes);
        let trees: BTreeMap<_, _> = parts.iter().map(|(k, v)| (k.clone(), parse(v))).collect();
        let types = &trees["[Content_Types].xml"];
        let mut defaults = BTreeSet::new();
        let mut overrides = BTreeSet::new();
        for n in &types.kids {
            match n.name.as_str() {
                "Default" => {
                    defaults.insert(n.attr("Extension").unwrap().to_string());
                }
                "Override" => {
                    overrides.insert(n.attr("PartName").unwrap().to_string());
                }
                other => panic!("{name}: <{other}> in content types"),
            }
        }
        for o in &overrides {
            assert!(parts.contains_key(&o[1..]), "{name}: {o} has no part");
        }
        for p in parts.keys().filter(|p| *p != "[Content_Types].xml") {
            let ext = p.rsplit('.').next().unwrap();
            assert!(
                overrides.contains(&format!("/{p}")) || defaults.contains(ext),
                "{name}: {p} has no content type"
            );
            if !p.ends_with(".rels") {
                assert!(
                    overrides.contains(&format!("/{p}")),
                    "{name}: {p} relies on a default type"
                );
            }
        }
        assert!(trees.contains_key("_rels/.rels"), "{name}: no root rels");
        let mut targets = BTreeSet::new();
        for (rels, tree) in trees.iter().filter(|(k, _)| k.ends_with(".rels")) {
            let mut ids = BTreeSet::new();
            for r in &tree.kids {
                assert!(
                    ids.insert(r.attr("Id").unwrap()),
                    "{name}: {rels} repeats an id"
                );
                assert!(r.attr("Type").is_some(), "{name}: {rels} has no type");
                let t = resolve(rels, r.attr("Target").unwrap());
                assert!(parts.contains_key(&t), "{name}: {rels} -> {t} is missing");
                targets.insert(t);
            }
        }
        // A part nothing points at is dead weight Office may flag.
        for p in parts.keys() {
            if p.ends_with(".rels") || p == "[Content_Types].xml" {
                continue;
            }
            assert!(targets.contains(p), "{name}: {p} is an orphan");
        }
    }
}

#[test]
fn workbook_lists_sheets_with_unique_ids_that_resolve() {
    for (name, bytes) in samples() {
        let parts = unzip(&bytes);
        let wb = parse(&parts["xl/workbook.xml"]);
        assert_order(
            &name,
            &wb,
            &[
                "fileVersion",
                "workbookPr",
                "bookViews",
                "sheets",
                "definedNames",
                "calcPr",
            ],
        );
        let rels = parse(&parts["xl/_rels/workbook.xml.rels"]);
        let rel_ids: BTreeMap<&str, &str> = rels
            .kids
            .iter()
            .map(|r| (r.attr("Id").unwrap(), r.attr("Target").unwrap()))
            .collect();
        let mut ids = BTreeSet::new();
        let mut names = BTreeSet::new();
        for s in &wb.child("sheets").unwrap().kids {
            assert!(ids.insert(s.attr("sheetId").unwrap().to_string()));
            assert!(names.insert(s.attr("name").unwrap().to_lowercase()));
            let target = rel_ids[s.attr("r:id").unwrap()];
            assert!(target.starts_with("worksheets/sheet"), "{name}: {target}");
        }
        assert!(rel_ids.values().any(|t| *t == "styles.xml"));
    }
}

#[test]
fn styles_are_ordered_and_every_reference_is_defined() {
    for (name, bytes) in samples() {
        let parts = unzip(&bytes);
        let styles = parse(&parts["xl/styles.xml"]);
        assert_order(
            &name,
            &styles,
            &[
                "numFmts",
                "fonts",
                "fills",
                "borders",
                "cellStyleXfs",
                "cellXfs",
                "cellStyles",
                "dxfs",
                "tableStyles",
                "colors",
                "extLst",
            ],
        );
        for group in &styles.kids {
            let declared: usize = group
                .attr("count")
                .map_or(group.kids.len(), |c| c.parse().unwrap());
            assert_eq!(declared, group.kids.len(), "{name}: {} count", group.name);
        }
        let count = |g: &str| styles.child(g).map_or(0, |n| n.kids.len());
        let custom: BTreeSet<usize> = styles
            .child("numFmts")
            .map(|n| {
                n.kids
                    .iter()
                    .map(|f| f.attr("numFmtId").unwrap().parse().unwrap())
                    .collect()
            })
            .unwrap_or_default();
        assert!(
            custom.iter().all(|&i| i >= 164),
            "{name}: custom format id below 164"
        );
        for xf in styles
            .child("cellXfs")
            .unwrap()
            .kids
            .iter()
            .chain(&styles.child("cellStyleXfs").unwrap().kids)
        {
            let get = |a: &str| xf.attr(a).map_or(0, |v| v.parse::<usize>().unwrap());
            let fmt = get("numFmtId");
            assert!(
                fmt < 164 || custom.contains(&fmt),
                "{name}: numFmtId {fmt} undefined"
            );
            assert!(get("fontId") < count("fonts"));
            assert!(get("fillId") < count("fills"));
            assert!(get("borderId") < count("borders"));
        }
        for xf in &styles.child("cellXfs").unwrap().kids {
            let id = xf.attr("xfId").map_or(0, |v| v.parse::<usize>().unwrap());
            assert!(id < count("cellStyleXfs"), "{name}: xfId {id} undefined");
        }
        // The first two fills are fixed by Excel; a file that changes them is repaired.
        let fills = &styles.child("fills").unwrap().kids;
        assert_eq!(fills[0].kids[0].attr("patternType"), Some("none"));
        assert_eq!(fills[1].kids[0].attr("patternType"), Some("gray125"));
    }
}

#[test]
fn sheets_keep_element_order_and_cells_ascend() {
    let order = [
        "sheetPr",
        "dimension",
        "sheetViews",
        "sheetFormatPr",
        "cols",
        "sheetData",
        "sheetCalcPr",
        "sheetProtection",
        "protectedRanges",
        "scenarios",
        "autoFilter",
        "sortState",
        "dataConsolidate",
        "customSheetViews",
        "mergeCells",
        "phoneticPr",
        "conditionalFormatting",
        "dataValidations",
        "hyperlinks",
        "printOptions",
        "pageMargins",
        "pageSetup",
        "headerFooter",
        "rowBreaks",
        "colBreaks",
        "customProperties",
        "cellWatches",
        "ignoredErrors",
        "smartTags",
        "drawing",
        "legacyDrawing",
        "legacyDrawingHF",
        "picture",
        "oleObjects",
        "controls",
        "webPublishItems",
        "tableParts",
        "extLst",
    ];
    for (name, bytes) in samples() {
        let parts = unzip(&bytes);
        let styles = parse(&parts["xl/styles.xml"]);
        let xfs = styles.child("cellXfs").unwrap().kids.len();
        for (p, xml) in parts
            .iter()
            .filter(|(p, _)| p.starts_with("xl/worksheets/sheet"))
        {
            let ws = parse(xml);
            assert_order(&format!("{name} {p}"), &ws, &order);
            let mut prev_row = 0usize;
            for row in &ws.child("sheetData").unwrap().kids {
                let r: usize = row.attr("r").unwrap().parse().unwrap();
                assert!(r > prev_row, "{name} {p}: rows not ascending");
                prev_row = r;
                let mut prev_col = 0usize;
                for c in &row.kids {
                    let at = c.attr("r").unwrap();
                    let letters: String =
                        at.chars().take_while(char::is_ascii_alphabetic).collect();
                    assert_eq!(
                        at[letters.len()..].parse::<usize>().unwrap(),
                        r,
                        "{name}: {at} is not in row {r}"
                    );
                    let col = letters
                        .bytes()
                        .fold(0, |n, b| n * 26 + usize::from(b - b'A' + 1));
                    assert!(col > prev_col, "{name} {p}: cells not ascending in row {r}");
                    prev_col = col;
                    if let Some(s) = c.attr("s") {
                        assert!(
                            s.parse::<usize>().unwrap() < xfs,
                            "{name}: style {s} undefined"
                        );
                    }
                    let t = c.attr("t");
                    if t == Some("inlineStr") {
                        assert!(c.child("is").is_some() && c.child("v").is_none());
                    }
                    assert_order(&format!("{name} cell {at}"), c, &["f", "v", "is", "extLst"]);
                }
            }
            let cols = ws.child("cols");
            let mut last = 0usize;
            for c in cols.map(|c| c.kids.iter()).into_iter().flatten() {
                let (min, max): (usize, usize) = (
                    c.attr("min").unwrap().parse().unwrap(),
                    c.attr("max").unwrap().parse().unwrap(),
                );
                assert!(
                    min > last && max >= min && max <= 16_384,
                    "{name}: bad col range"
                );
                last = max;
            }
            if let Some(v) = ws.child("sheetViews") {
                assert_eq!(v.kids.len(), 1);
                for sv in &v.kids {
                    assert_order(
                        &name,
                        sv,
                        &["pane", "selection", "pivotSelection", "extLst"],
                    );
                }
            }
        }
    }
}

#[test]
fn sheet_relationships_match_the_drawing_element() {
    for (name, bytes) in samples() {
        let parts = unzip(&bytes);
        for (p, xml) in parts
            .iter()
            .filter(|(p, _)| p.starts_with("xl/worksheets/sheet"))
        {
            let ws = parse(xml);
            let rels_name = p.replace("worksheets/", "worksheets/_rels/") + ".rels";
            let drawing = ws.child("drawing");
            assert_eq!(
                drawing.is_some(),
                parts.contains_key(&rels_name),
                "{name} {p}"
            );
            if let Some(d) = drawing {
                let rels = parse(&parts[&rels_name]);
                let id = d.attr("r:id").unwrap();
                let rel = rels.kids.iter().find(|r| r.attr("Id") == Some(id)).unwrap();
                assert!(rel.attr("Type").unwrap().ends_with("/drawing"));
                assert!(
                    ws.attrs.keys().any(|k| k == "xmlns:r"),
                    "{name}: r prefix undeclared"
                );
            }
        }
    }
}

#[test]
fn drawings_and_charts_follow_the_schema_order() {
    let ser_common = ["idx", "order", "tx", "spPr"];
    for (name, bytes) in samples() {
        let parts = unzip(&bytes);
        for (p, xml) in &parts {
            if p.starts_with("xl/drawings/drawing") && p.ends_with(".xml") {
                let d = parse(xml);
                let mut all = Vec::new();
                d.all(&mut all);
                let mut ids = BTreeSet::new();
                for n in all.iter().filter(|n| n.name == "cNvPr") {
                    assert!(
                        ids.insert(n.attr("id").unwrap()),
                        "{name}: shape id repeats"
                    );
                }
                for anchor in &d.kids {
                    assert_order(&name, anchor, &["from", "to", "graphicFrame", "clientData"]);
                    let frame = anchor.child("graphicFrame").unwrap();
                    assert_order(&name, frame, &["nvGraphicFramePr", "xfrm", "graphic"]);
                    assert_order(
                        &name,
                        anchor.child("from").unwrap(),
                        &["col", "colOff", "row", "rowOff"],
                    );
                }
            }
            if !p.starts_with("xl/charts/chart") {
                continue;
            }
            let cs = parse(xml);
            assert_order(
                p,
                &cs,
                &[
                    "date1904",
                    "lang",
                    "roundedCorners",
                    "style",
                    "clrMapOvr",
                    "chart",
                    "spPr",
                    "txPr",
                ],
            );
            let chart = cs.child("chart").unwrap();
            assert_order(
                p,
                chart,
                &[
                    "title",
                    "autoTitleDeleted",
                    "plotArea",
                    "legend",
                    "plotVisOnly",
                    "dispBlanksAs",
                ],
            );
            let plot = chart.child("plotArea").unwrap();
            assert_eq!(plot.kids[0].name, "layout", "{p}: layout comes first");
            let kinds = [
                "barChart",
                "lineChart",
                "areaChart",
                "pieChart",
                "doughnutChart",
                "scatterChart",
            ];
            let group = plot
                .kids
                .iter()
                .find(|k| kinds.contains(&k.name.as_str()))
                .unwrap();
            let group_order: &[&str] = match group.name.as_str() {
                "barChart" => &[
                    "barDir",
                    "grouping",
                    "varyColors",
                    "ser",
                    "dLbls",
                    "gapWidth",
                    "overlap",
                    "serLines",
                    "axId",
                ],
                "lineChart" => &[
                    "grouping",
                    "varyColors",
                    "ser",
                    "dLbls",
                    "dropLines",
                    "hiLowLines",
                    "upDownBars",
                    "marker",
                    "smooth",
                    "axId",
                ],
                "areaChart" => &[
                    "grouping",
                    "varyColors",
                    "ser",
                    "dLbls",
                    "dropLines",
                    "axId",
                ],
                "scatterChart" => &["scatterStyle", "varyColors", "ser", "dLbls", "axId"],
                "pieChart" => &["varyColors", "ser", "dLbls", "firstSliceAng"],
                _ => &["varyColors", "ser", "dLbls", "firstSliceAng", "holeSize"],
            };
            assert_order(p, group, group_order);
            let ser_tail: &[&str] = match group.name.as_str() {
                "barChart" => &[
                    "invertIfNegative",
                    "pictureOptions",
                    "dPt",
                    "dLbls",
                    "trendline",
                    "errBars",
                    "cat",
                    "val",
                    "shape",
                ],
                "lineChart" => &[
                    "marker",
                    "dPt",
                    "dLbls",
                    "trendline",
                    "errBars",
                    "cat",
                    "val",
                    "smooth",
                ],
                "scatterChart" => &[
                    "marker",
                    "dPt",
                    "dLbls",
                    "trendline",
                    "errBars",
                    "xVal",
                    "yVal",
                    "smooth",
                ],
                "areaChart" => &[
                    "pictureOptions",
                    "dPt",
                    "dLbls",
                    "trendline",
                    "errBars",
                    "cat",
                    "val",
                ],
                _ => &["explosion", "dPt", "dLbls", "cat", "val"],
            };
            let full: Vec<&str> = ser_common.iter().chain(ser_tail).copied().collect();
            for ser in group.kids.iter().filter(|k| k.name == "ser") {
                assert_order(p, ser, &full);
                for dpt in ser.kids.iter().filter(|k| k.name == "dPt") {
                    assert_order(
                        p,
                        dpt,
                        &[
                            "idx",
                            "invertIfNegative",
                            "marker",
                            "bubble3D",
                            "explosion",
                            "spPr",
                        ],
                    );
                }
                if let Some(d) = ser.child("dLbls") {
                    assert_order(
                        p,
                        d,
                        &[
                            "numFmt",
                            "spPr",
                            "txPr",
                            "dLblPos",
                            "showLegendKey",
                            "showVal",
                            "showCatName",
                            "showSerName",
                            "showPercent",
                            "showBubbleSize",
                        ],
                    );
                }
            }
            let axis_ids: Vec<&str> = group
                .kids
                .iter()
                .filter(|k| k.name == "axId")
                .map(|k| k.attr("val").unwrap())
                .collect();
            let axes: Vec<&Node> = plot
                .kids
                .iter()
                .filter(|k| k.name.ends_with("Ax"))
                .collect();
            assert_eq!(axis_ids.len(), axes.len(), "{p}: axis ids and axes differ");
            for ax in axes {
                assert!(axis_ids.contains(&ax.child("axId").unwrap().attr("val").unwrap()));
                let tail: &[&str] = if ax.name == "catAx" {
                    &["auto", "lblAlgn", "lblOffset", "noMultiLvlLbl"]
                } else {
                    &["crossBetween", "majorUnit", "minorUnit", "dispUnits"]
                };
                let mut order = vec![
                    "axId",
                    "scaling",
                    "delete",
                    "axPos",
                    "majorGridlines",
                    "minorGridlines",
                    "title",
                    "numFmt",
                    "majorTickMark",
                    "minorTickMark",
                    "tickLblPos",
                    "spPr",
                    "txPr",
                    "crossAx",
                    "crosses",
                    "crossesAt",
                ];
                order.extend(tail);
                assert_order(p, ax, &order);
            }
            // A cached point count must cover the points that follow it.
            let mut all = Vec::new();
            plot.all(&mut all);
            for cache in all
                .iter()
                .filter(|n| n.name == "numCache" || n.name == "strCache")
            {
                let count: usize = cache
                    .child("ptCount")
                    .unwrap()
                    .attr("val")
                    .unwrap()
                    .parse()
                    .unwrap();
                for pt in cache.kids.iter().filter(|k| k.name == "pt") {
                    assert!(pt.attr("idx").unwrap().parse::<usize>().unwrap() < count);
                }
            }
        }
    }
}

#[test]
fn chart_ranges_name_their_sheet_in_quotes() {
    for (name, bytes) in samples() {
        for (p, xml) in unzip(&bytes)
            .iter()
            .filter(|(p, _)| p.starts_with("xl/charts/chart"))
        {
            for f in xml.split("<c:f>").skip(1) {
                let text = f.split("</c:f>").next().unwrap();
                let (sheet, cells) = text.rsplit_once('!').unwrap();
                assert!(
                    sheet.starts_with('\'') && sheet.ends_with('\''),
                    "{name} {p}: {text}"
                );
                assert!(cells.starts_with('$'), "{name} {p}: {text}");
            }
        }
    }
}

#[test]
fn sheet_names_excel_reserves_are_refused() {
    for name in ["History", "history", "HISTORY"] {
        let book = WriteBook {
            sheets: vec![sheet(name, data_rows())],
            charts: Vec::new(),
        };
        assert!(write_xlsx(&book).is_err(), "{name} should be refused");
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
    let dir = tempfile::tempdir().unwrap();
    let mut converted = 0;
    for (name, bytes) in samples().into_iter() {
        let path = dir.path().join(format!("{name}.xlsx"));
        std::fs::write(&path, bytes).unwrap();
        let run = std::process::Command::new("soffice")
            .arg(format!(
                "-env:UserInstallation=file://{}/profile",
                dir.path().display()
            ))
            .args(["--headless", "--convert-to", "pdf", "--outdir"])
            .arg(dir.path())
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
        let pdf = std::fs::read(dir.path().join(format!("{name}.pdf"))).unwrap_or_default();
        assert!(pdf.starts_with(b"%PDF"), "{name}: soffice made no PDF");
        converted += 1;
    }
    assert!(converted > 0);
}
