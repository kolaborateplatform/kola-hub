//! One slide as XML.

use super::{NS_A, NS_P, NS_R, XML, esc};
use crate::brand::{GREEN, INK, PALE_GREEN};
use crate::fit::{Fit, Rect, body_rects, table_row_heights, title_rect};
use crate::model::{Layout, Slide};
use crate::picture::Picture;

const INDENT: i64 = 342_900;
const BORDER_WIDTH: u32 = 12_700;
const ACCENT_BAR_H: i64 = 45_720;
const ACCENT_BAR_W: i64 = 1_828_800;
const COVER_BAR_W: i64 = 304_800;
/// First shape id after the title and the accent bar.
const FIRST_BODY_ID: u32 = 4;

fn fill(hex: &str) -> String {
    format!("<a:solidFill><a:srgbClr val=\"{hex}\"/></a:solidFill>")
}

fn paragraph(text: &str, size_pt: u32, bold: bool, bullet: bool) -> String {
    let ppr = if bullet {
        format!(
            "<a:pPr marL=\"{INDENT}\" indent=\"-{INDENT}\"><a:buFont typeface=\"Arial\"/><a:buChar char=\"&#8226;\"/></a:pPr>"
        )
    } else {
        "<a:pPr marL=\"0\" indent=\"0\"><a:buNone/></a:pPr>".to_string()
    };
    let b = if bold { " b=\"1\"" } else { "" };
    format!(
        "<a:p>{ppr}<a:r><a:rPr lang=\"en-US\" sz=\"{}\"{b} dirty=\"0\">{}</a:rPr><a:t>{}</a:t></a:r></a:p>",
        size_pt * 100,
        fill(INK),
        esc(text)
    )
}

fn paragraphs(lines: &[String], size_pt: u32, bullet: bool) -> String {
    if lines.is_empty() {
        return "<a:p><a:endParaRPr lang=\"en-US\"/></a:p>".to_string();
    }
    lines
        .iter()
        .map(|l| paragraph(l, size_pt, false, bullet))
        .collect()
}

fn placeholder(id: u32, name: &str, ph: &str, r: Rect, body: &str, anchor: &str) -> String {
    format!(
        "<p:sp><p:nvSpPr><p:cNvPr id=\"{id}\" name=\"{name}\"/><p:cNvSpPr><a:spLocks noGrp=\"1\"/></p:cNvSpPr><p:nvPr><p:ph {ph}/></p:nvPr></p:nvSpPr><p:spPr><a:xfrm><a:off x=\"{}\" y=\"{}\"/><a:ext cx=\"{}\" cy=\"{}\"/></a:xfrm></p:spPr><p:txBody><a:bodyPr{anchor}><a:normAutofit/></a:bodyPr><a:lstStyle/>{body}</p:txBody></p:sp>",
        r.x, r.y, r.w, r.h
    )
}

fn bar(id: u32, r: Rect, hex: &str) -> String {
    format!(
        "<p:sp><p:nvSpPr><p:cNvPr id=\"{id}\" name=\"Accent {id}\"/><p:cNvSpPr/><p:nvPr/></p:nvSpPr><p:spPr><a:xfrm><a:off x=\"{}\" y=\"{}\"/><a:ext cx=\"{}\" cy=\"{}\"/></a:xfrm><a:prstGeom prst=\"rect\"><a:avLst/></a:prstGeom>{}<a:ln><a:noFill/></a:ln></p:spPr></p:sp>",
        r.x,
        r.y,
        r.w,
        r.h,
        fill(hex)
    )
}

fn border(side: &str) -> String {
    format!(
        "<a:{side} w=\"{BORDER_WIDTH}\" cap=\"flat\" cmpd=\"sng\" algn=\"ctr\">{}<a:prstDash val=\"solid\"/></a:{side}>",
        fill(GREEN)
    )
}

fn table_frame(id: u32, rows: &[Vec<String>], r: Rect, size_pt: u32) -> String {
    let cols = rows.iter().map(Vec::len).max().unwrap_or(1).max(1);
    let col_w = r.w / cols as i64;
    let grid: String = (0..cols)
        .map(|_| format!("<a:gridCol w=\"{col_w}\"/>"))
        .collect();
    let borders = ["lnL", "lnR", "lnT", "lnB"].map(border).concat();
    let heights = table_row_heights(rows, r.w, size_pt);
    let body: String = rows
        .iter()
        .zip(&heights)
        .enumerate()
        .map(|(n, (row, h))| {
            let cells: String = (0..cols)
                .map(|c| {
                    let text = row.get(c).map_or("", String::as_str);
                    let shade = if n == 0 {
                        fill(PALE_GREEN)
                    } else {
                        String::new()
                    };
                    format!(
                        "<a:tc><a:txBody><a:bodyPr/><a:lstStyle/>{}</a:txBody><a:tcPr>{borders}{shade}</a:tcPr></a:tc>",
                        paragraph(text, size_pt, n == 0, false)
                    )
                })
                .collect();
            format!("<a:tr h=\"{h}\">{cells}</a:tr>")
        })
        .collect();
    let total: i64 = heights.iter().sum();
    format!(
        "<p:graphicFrame><p:nvGraphicFramePr><p:cNvPr id=\"{id}\" name=\"Table {id}\"/><p:cNvGraphicFramePr><a:graphicFrameLocks noGrp=\"1\"/></p:cNvGraphicFramePr><p:nvPr/></p:nvGraphicFramePr><p:xfrm><a:off x=\"{}\" y=\"{}\"/><a:ext cx=\"{}\" cy=\"{total}\"/></p:xfrm><a:graphic><a:graphicData uri=\"http://schemas.openxmlformats.org/drawingml/2006/table\"><a:tbl><a:tblPr firstRow=\"1\"/><a:tblGrid>{grid}</a:tblGrid>{body}</a:tbl></a:graphicData></a:graphic></p:graphicFrame>",
        r.x,
        r.y,
        col_w * cols as i64
    )
}

/// The picture scaled to sit inside `r`, centred, keeping its proportions.
fn picture_frame(id: u32, rid: &str, alt: &str, pic: &Picture, r: Rect) -> String {
    let (pw, ph) = (f64::from(pic.width()), f64::from(pic.height()));
    let scale = (r.w as f64 / pw).min(r.h as f64 / ph);
    let (w, h) = ((pw * scale) as i64, (ph * scale) as i64);
    let (x, y) = (r.x + (r.w - w) / 2, r.y + (r.h - h) / 2);
    format!(
        "<p:pic><p:nvPicPr><p:cNvPr id=\"{id}\" name=\"Picture {id}\" descr=\"{}\"/><p:cNvPicPr><a:picLocks noChangeAspect=\"1\"/></p:cNvPicPr><p:nvPr/></p:nvPicPr><p:blipFill><a:blip r:embed=\"{rid}\"/><a:stretch><a:fillRect/></a:stretch></p:blipFill><p:spPr><a:xfrm><a:off x=\"{x}\" y=\"{y}\"/><a:ext cx=\"{w}\" cy=\"{h}\"/></a:xfrm><a:prstGeom prst=\"rect\"><a:avLst/></a:prstGeom></p:spPr></p:pic>",
        esc(alt)
    )
}

/// A picture ready to place: the relationship id to its file, and its description.
pub(super) struct Placed<'a> {
    pub rid: &'a str,
    pub alt: &'a str,
    pub picture: &'a Picture,
}

pub(super) fn slide_xml(slide: &Slide, fit: Fit, placed: Option<Placed<'_>>) -> String {
    let layout = slide.layout;
    let t = title_rect(layout);
    let boxes = body_rects(layout);
    let cover = layout == Layout::Title;
    let title_body = paragraph(&slide.title, fit.title_pt, true, false);
    let ph = if cover {
        "type=\"ctrTitle\""
    } else {
        "type=\"title\""
    };
    let mut shapes = placeholder(2, "Title 1", ph, t, &title_body, " anchor=\"ctr\"");
    let accent = if cover {
        Rect {
            x: 0,
            y: t.y,
            w: COVER_BAR_W,
            h: t.h,
        }
    } else {
        Rect {
            x: t.x,
            y: t.y + t.h,
            w: ACCENT_BAR_W,
            h: ACCENT_BAR_H,
        }
    };
    shapes.push_str(&bar(3, accent, GREEN));
    let id = FIRST_BODY_ID;
    match (layout, boxes.as_slice()) {
        (Layout::Title, [b]) => {
            let sub = paragraphs(&slide.body, fit.body_pt, false);
            shapes.push_str(&placeholder(id, "Subtitle 2", "idx=\"1\"", *b, &sub, ""));
        }
        (Layout::Bullets, [b]) => {
            let body = paragraphs(&slide.body, fit.body_pt, true);
            shapes.push_str(&placeholder(id, "Content 2", "idx=\"1\"", *b, &body, ""));
        }
        (Layout::TwoColumns, [l, r]) => {
            let left = paragraphs(&slide.body, fit.body_pt, true);
            let right = paragraphs(&slide.right, fit.body_pt, true);
            shapes.push_str(&placeholder(id, "Content 2", "idx=\"1\"", *l, &left, ""));
            shapes.push_str(&placeholder(
                id + 1,
                "Content 3",
                "idx=\"2\"",
                *r,
                &right,
                "",
            ));
        }
        (Layout::Table, [b]) if !slide.table.is_empty() => {
            shapes.push_str(&table_frame(id, &slide.table, *b, fit.body_pt));
        }
        (Layout::Picture, [b]) => {
            if let Some(p) = placed {
                shapes.push_str(&picture_frame(id, p.rid, p.alt, p.picture, *b));
            }
        }
        _ => {}
    }
    let bg = if cover {
        format!(
            "<p:bg><p:bgPr>{}<a:effectLst/></p:bgPr></p:bg>",
            fill(PALE_GREEN)
        )
    } else {
        String::new()
    };
    format!(
        "{XML}<p:sld xmlns:a=\"{NS_A}\" xmlns:r=\"{NS_R}\" xmlns:p=\"{NS_P}\"><p:cSld>{bg}<p:spTree><p:nvGrpSpPr><p:cNvPr id=\"1\" name=\"\"/><p:cNvGrpSpPr/><p:nvPr/></p:nvGrpSpPr><p:grpSpPr><a:xfrm><a:off x=\"0\" y=\"0\"/><a:ext cx=\"0\" cy=\"0\"/><a:chOff x=\"0\" y=\"0\"/><a:chExt cx=\"0\" cy=\"0\"/></a:xfrm></p:grpSpPr>{shapes}</p:spTree></p:cSld><p:clrMapOvr><a:masterClrMapping/></p:clrMapOvr></p:sld>"
    )
}
