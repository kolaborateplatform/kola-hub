//! Word (.docx) writer.
//!
//! Writes a plain, standard file: headings, lists with real numbering, tables, pictures, links and
//! page breaks. Fonts and colours are fixed. The same input always gives the same bytes.

use std::collections::HashMap;
use std::fmt::Write as _;
use std::io::{Cursor, Write};

use zip::CompressionMethod;
use zip::ZipWriter;
use zip::write::SimpleFileOptions;

use crate::error::{DocsError, Result};
use crate::model::{Block, Document, ListItem, MAX_LIST_DEPTH, Span};
use crate::picture::sniff;

/// Largest picture we embed, in bytes. Bigger ones are left out and reported.
pub const MAX_PICTURE_BYTES: usize = 25 * 1024 * 1024;

/// Where the writer gets the bytes of a picture, by the name the document uses.
pub trait PictureSource {
    /// The bytes, or None when the picture is missing.
    fn picture(&self, name: &str) -> Option<Vec<u8>>;
}

impl<F: Fn(&str) -> Option<Vec<u8>>> PictureSource for F {
    fn picture(&self, name: &str) -> Option<Vec<u8>> {
        self(name)
    }
}

/// A source with no pictures.
pub struct NoPictures;

impl PictureSource for NoPictures {
    fn picture(&self, _name: &str) -> Option<Vec<u8>> {
        None
    }
}

/// What the writer could not do.
#[derive(Debug, Clone, Default, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DocxWriteReport {
    /// Names of pictures that were missing, too big or not PNG, JPEG or GIF. Their description is written instead.
    pub skipped_pictures: Vec<String>,
}

const NS: &str = "xmlns:w=\"http://schemas.openxmlformats.org/wordprocessingml/2006/main\" \
xmlns:r=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships\" \
xmlns:wp=\"http://schemas.openxmlformats.org/drawingml/2006/wordprocessingDrawing\" \
xmlns:a=\"http://schemas.openxmlformats.org/drawingml/2006/main\" \
xmlns:pic=\"http://schemas.openxmlformats.org/drawingml/2006/picture\"";
const XML_HEAD: &str = "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n";
const REL_NS: &str = "http://schemas.openxmlformats.org/package/2006/relationships";
const REL_BASE: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";

/// A4 text width with 2.54 cm margins, in twips (1/20 point).
const TEXT_WIDTH_TWIPS: u32 = 9026;
const EMU_PER_TWIP: u64 = 635;
const EMU_PER_PIXEL: u64 = 9525;
const MAX_PICTURE_WIDTH_EMU: u64 = TEXT_WIDTH_TWIPS as u64 * EMU_PER_TWIP;
const MAX_PICTURE_HEIGHT_EMU: u64 = 8_000_000;
const LIST_INDENT_TWIPS: u32 = 360;
const LIST_LEVELS: usize = 9;

/// Write a document as a Word file.
pub fn write_docx<W: Write>(
    doc: &Document,
    pictures: &dyn PictureSource,
    out: &mut W,
) -> Result<DocxWriteReport> {
    let doc = doc.normalized();
    let mut ctx = Context::default();
    let mut body = String::new();
    for block in &doc.blocks {
        ctx.block(&mut body, block, pictures, 0);
    }
    let document = format!(
        "{XML_HEAD}<w:document {NS}><w:body>{body}<w:sectPr><w:footerReference w:type=\"default\" r:id=\"rId3\"/>\
<w:pgSz w:w=\"11906\" w:h=\"16838\"/>\
<w:pgMar w:top=\"1440\" w:right=\"1440\" w:bottom=\"1440\" w:left=\"1440\" w:header=\"708\" w:footer=\"708\" w:gutter=\"0\"/>\
</w:sectPr></w:body></w:document>"
    );
    let bytes = ctx.package(&document)?;
    out.write_all(&bytes)?;
    Ok(DocxWriteReport {
        skipped_pictures: ctx.skipped,
    })
}

struct Media {
    file: String,
    data: Vec<u8>,
}

#[derive(Default)]
struct Context {
    /// Relationship ids start at 4: 1 is styles, 2 is numbering, 3 is the page-number footer.
    rels: Vec<(String, String, String, bool)>,
    links: HashMap<String, String>,
    pics: HashMap<String, Option<(String, u32, u32)>>,
    media: Vec<Media>,
    ordered_lists: Vec<(u32, usize)>,
    next_num: u32,
    next_shape: u32,
    skipped: Vec<String>,
}

impl Context {
    fn block(&mut self, out: &mut String, block: &Block, pics: &dyn PictureSource, depth: usize) {
        match block {
            Block::Heading { level, spans } => {
                let _ = write!(
                    out,
                    "<w:p><w:pPr><w:pStyle w:val=\"Heading{level}\"/></w:pPr>{}</w:p>",
                    self.runs(spans)
                );
            }
            Block::Paragraph { spans } => {
                let _ = write!(out, "<w:p>{}</w:p>", self.runs(spans));
            }
            Block::List {
                ordered,
                start,
                items,
            } => self.list(out, *ordered, *start, items, pics, depth),
            Block::Table { header, rows } => self.table(out, header, rows),
            Block::Picture { name, alt } => self.picture(out, name, alt, pics),
            Block::PageBreak => out.push_str("<w:p><w:r><w:br w:type=\"page\"/></w:r></w:p>"),
        }
    }

    fn list(
        &mut self,
        out: &mut String,
        ordered: bool,
        start: u32,
        items: &[ListItem],
        pics: &dyn PictureSource,
        depth: usize,
    ) {
        let num_id = if ordered {
            self.next_num += 1;
            let id = self.next_num + 1;
            self.ordered_lists.push((start, depth));
            id
        } else {
            1
        };
        for item in items {
            let _ = write!(
                out,
                "<w:p><w:pPr><w:pStyle w:val=\"ListParagraph\"/><w:numPr><w:ilvl w:val=\"{depth}\"/><w:numId w:val=\"{num_id}\"/></w:numPr></w:pPr>{}</w:p>",
                self.runs(&item.spans)
            );
            if depth + 1 < MAX_LIST_DEPTH {
                for child in &item.children {
                    self.block(out, child, pics, depth + 1);
                }
            }
        }
    }

    fn table(&mut self, out: &mut String, header: &[Vec<Span>], rows: &[Vec<Vec<Span>>]) {
        let cols = header.len().max(1);
        let width = TEXT_WIDTH_TWIPS / u32::try_from(cols).unwrap_or(1).max(1);
        out.push_str("<w:tbl><w:tblPr><w:tblStyle w:val=\"TableGrid\"/><w:tblW w:w=\"0\" w:type=\"auto\"/><w:tblLook w:val=\"0420\" w:firstRow=\"1\" w:lastRow=\"0\" w:firstColumn=\"0\" w:lastColumn=\"0\" w:noHBand=\"0\" w:noVBand=\"1\"/></w:tblPr><w:tblGrid>");
        for _ in 0..cols {
            let _ = write!(out, "<w:gridCol w:w=\"{width}\"/>");
        }
        out.push_str("</w:tblGrid>");
        self.row(out, header, width, true);
        for row in rows {
            self.row(out, row, width, false);
        }
        out.push_str("</w:tbl><w:p/>");
    }

    fn row(&mut self, out: &mut String, cells: &[Vec<Span>], width: u32, head: bool) {
        out.push_str("<w:tr>");
        if head {
            out.push_str("<w:trPr><w:tblHeader/></w:trPr>");
        }
        for cell in cells {
            let _ = write!(
                out,
                "<w:tc><w:tcPr><w:tcW w:w=\"{width}\" w:type=\"dxa\"/></w:tcPr><w:p>{}</w:p></w:tc>",
                self.runs(cell)
            );
        }
        out.push_str("</w:tr>");
    }

    fn runs(&mut self, spans: &[Span]) -> String {
        let mut out = String::new();
        let mut i = 0;
        while i < spans.len() {
            let link = spans[i].link.clone();
            let end = i + spans[i..].iter().take_while(|s| s.link == link).count();
            let target = link.as_deref().filter(|u| is_linkable(u));
            let inner: String = spans[i..end]
                .iter()
                .map(|s| run(s, target.is_some()))
                .collect();
            match target {
                Some(url) => {
                    let id = self.link_rel(url);
                    let _ = write!(
                        out,
                        "<w:hyperlink r:id=\"{id}\" w:history=\"1\">{inner}</w:hyperlink>"
                    );
                }
                None => out.push_str(&inner),
            }
            i = end;
        }
        out
    }

    fn link_rel(&mut self, url: &str) -> String {
        if let Some(id) = self.links.get(url) {
            return id.clone();
        }
        let id = format!("rId{}", self.rels.len() + 4);
        self.rels.push((
            id.clone(),
            format!("{REL_BASE}/hyperlink"),
            url.to_string(),
            true,
        ));
        self.links.insert(url.to_string(), id.clone());
        id
    }

    fn picture(&mut self, out: &mut String, name: &str, alt: &str, pics: &dyn PictureSource) {
        let Some((rid, w, h)) = self.picture_rel(name, pics) else {
            self.skipped.push(name.to_string());
            if !alt.is_empty() {
                let _ = write!(out, "<w:p>{}</w:p>", run(&Span::italic(alt), false));
            }
            return;
        };
        let (cx, cy) = fit(w, h);
        self.next_shape += 1;
        let id = self.next_shape;
        let descr = esc(alt);
        let _ = write!(
            out,
            "<w:p><w:r><w:drawing><wp:inline distT=\"0\" distB=\"0\" distL=\"0\" distR=\"0\"><wp:extent cx=\"{cx}\" cy=\"{cy}\"/>\
<wp:docPr id=\"{id}\" name=\"Picture {id}\" descr=\"{descr}\"/><wp:cNvGraphicFramePr><a:graphicFrameLocks noChangeAspect=\"1\"/></wp:cNvGraphicFramePr>\
<a:graphic><a:graphicData uri=\"http://schemas.openxmlformats.org/drawingml/2006/picture\"><pic:pic>\
<pic:nvPicPr><pic:cNvPr id=\"{id}\" name=\"Picture {id}\" descr=\"{descr}\"/><pic:cNvPicPr/></pic:nvPicPr>\
<pic:blipFill><a:blip r:embed=\"{rid}\"/><a:stretch><a:fillRect/></a:stretch></pic:blipFill>\
<pic:spPr><a:xfrm><a:off x=\"0\" y=\"0\"/><a:ext cx=\"{cx}\" cy=\"{cy}\"/></a:xfrm><a:prstGeom prst=\"rect\"><a:avLst/></a:prstGeom></pic:spPr>\
</pic:pic></a:graphicData></a:graphic></wp:inline></w:drawing></w:r></w:p>"
        );
    }

    fn picture_rel(&mut self, name: &str, pics: &dyn PictureSource) -> Option<(String, u32, u32)> {
        if let Some(known) = self.pics.get(name) {
            return known.clone();
        }
        let found = self.load_picture(name, pics);
        self.pics.insert(name.to_string(), found.clone());
        found
    }

    fn load_picture(&mut self, name: &str, pics: &dyn PictureSource) -> Option<(String, u32, u32)> {
        let data = pics
            .picture(name)
            .filter(|d| d.len() <= MAX_PICTURE_BYTES)?;
        let (kind, w, h) = sniff(&data)?;
        let file = format!("image{}.{}", self.media.len() + 1, kind.extension());
        let id = format!("rId{}", self.rels.len() + 4);
        self.rels.push((
            id.clone(),
            format!("{REL_BASE}/image"),
            format!("media/{file}"),
            false,
        ));
        self.media.push(Media { file, data });
        Some((id, w, h))
    }

    fn package(&self, document: &str) -> Result<Vec<u8>> {
        let mut zip = ZipWriter::new(Cursor::new(Vec::new()));
        let opts = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
        let mut put = |name: &str, data: &[u8]| -> Result<()> {
            zip.start_file(name, opts)
                .map_err(|_| DocsError::Malformed)?;
            zip.write_all(data)?;
            Ok(())
        };
        put("[Content_Types].xml", content_types().as_bytes())?;
        put("_rels/.rels", root_rels().as_bytes())?;
        put("word/document.xml", document.as_bytes())?;
        put(
            "word/_rels/document.xml.rels",
            self.document_rels().as_bytes(),
        )?;
        put("word/styles.xml", styles().as_bytes())?;
        put("word/numbering.xml", self.numbering().as_bytes())?;
        put("word/footer1.xml", page_number_footer().as_bytes())?;
        for m in &self.media {
            put(&format!("word/media/{}", m.file), &m.data)?;
        }
        let cursor = zip.finish().map_err(|_| DocsError::Malformed)?;
        Ok(cursor.into_inner())
    }

    fn document_rels(&self) -> String {
        let mut s = format!(
            "{XML_HEAD}<Relationships xmlns=\"{REL_NS}\">\
<Relationship Id=\"rId1\" Type=\"{REL_BASE}/styles\" Target=\"styles.xml\"/>\
<Relationship Id=\"rId2\" Type=\"{REL_BASE}/numbering\" Target=\"numbering.xml\"/>\
<Relationship Id=\"rId3\" Type=\"{REL_BASE}/footer\" Target=\"footer1.xml\"/>"
        );
        for (id, kind, target, external) in &self.rels {
            let mode = if *external {
                " TargetMode=\"External\""
            } else {
                ""
            };
            let _ = write!(
                s,
                "<Relationship Id=\"{id}\" Type=\"{kind}\" Target=\"{}\"{mode}/>",
                esc(target)
            );
        }
        s.push_str("</Relationships>");
        s
    }

    fn numbering(&self) -> String {
        let mut s = format!("{XML_HEAD}<w:numbering {NS}>");
        s.push_str(&abstract_num(0, true));
        s.push_str(&abstract_num(1, false));
        s.push_str("<w:num w:numId=\"1\"><w:abstractNumId w:val=\"0\"/></w:num>");
        for (i, (start, level)) in self.ordered_lists.iter().enumerate() {
            let _ = write!(
                s,
                "<w:num w:numId=\"{}\"><w:abstractNumId w:val=\"1\"/><w:lvlOverride w:ilvl=\"{level}\"><w:startOverride w:val=\"{start}\"/></w:lvlOverride></w:num>",
                i + 2
            );
        }
        s.push_str("</w:numbering>");
        s
    }
}

fn is_linkable(url: &str) -> bool {
    let lower = url.to_ascii_lowercase();
    lower.starts_with("http://") || lower.starts_with("https://") || lower.starts_with("mailto:")
}

fn run(span: &Span, linked: bool) -> String {
    let mut props = String::new();
    if linked {
        props.push_str("<w:rStyle w:val=\"Hyperlink\"/>");
    }
    if span.bold {
        props.push_str("<w:b/>");
    }
    if span.italic {
        props.push_str("<w:i/>");
    }
    let rpr = if props.is_empty() {
        String::new()
    } else {
        format!("<w:rPr>{props}</w:rPr>")
    };
    format!(
        "<w:r>{rpr}<w:t xml:space=\"preserve\">{}</w:t></w:r>",
        esc(&span.text)
    )
}

/// Size in EMU that fits the page, from pixels at 96 per inch.
fn fit(w: u32, h: u32) -> (u64, u64) {
    let (mut cx, mut cy) = (u64::from(w) * EMU_PER_PIXEL, u64::from(h) * EMU_PER_PIXEL);
    if cx > MAX_PICTURE_WIDTH_EMU {
        cy = cy * MAX_PICTURE_WIDTH_EMU / cx;
        cx = MAX_PICTURE_WIDTH_EMU;
    }
    if cy > MAX_PICTURE_HEIGHT_EMU {
        cx = cx * MAX_PICTURE_HEIGHT_EMU / cy;
        cy = MAX_PICTURE_HEIGHT_EMU;
    }
    (cx.max(1), cy.max(1))
}

/// Escape for XML text and attributes, dropping characters XML cannot hold.
fn esc(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\t' | '\n' | '\r' => out.push(' '),
            c if c.is_control() || c == '\u{FFFE}' || c == '\u{FFFF}' => {}
            c => out.push(c),
        }
    }
    out
}

fn content_types() -> String {
    format!(
        "{XML_HEAD}<Types xmlns=\"http://schemas.openxmlformats.org/package/2006/content-types\">\
<Default Extension=\"rels\" ContentType=\"application/vnd.openxmlformats-package.relationships+xml\"/>\
<Default Extension=\"xml\" ContentType=\"application/xml\"/>\
<Default Extension=\"png\" ContentType=\"image/png\"/><Default Extension=\"jpeg\" ContentType=\"image/jpeg\"/><Default Extension=\"gif\" ContentType=\"image/gif\"/>\
<Override PartName=\"/word/document.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml\"/>\
<Override PartName=\"/word/styles.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.wordprocessingml.styles+xml\"/>\
<Override PartName=\"/word/numbering.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.wordprocessingml.numbering+xml\"/>\
<Override PartName=\"/word/footer1.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.wordprocessingml.footer+xml\"/>\
</Types>"
    )
}

fn root_rels() -> String {
    format!(
        "{XML_HEAD}<Relationships xmlns=\"{REL_NS}\"><Relationship Id=\"rId1\" Type=\"{REL_BASE}/officeDocument\" Target=\"word/document.xml\"/></Relationships>"
    )
}

fn page_number_footer() -> String {
    format!(
        "{XML_HEAD}<w:ftr {NS}><w:p><w:pPr><w:jc w:val=\"center\"/></w:pPr>\
<w:r><w:fldChar w:fldCharType=\"begin\"/></w:r>\
<w:r><w:instrText xml:space=\"preserve\"> PAGE </w:instrText></w:r>\
<w:r><w:fldChar w:fldCharType=\"separate\"/></w:r>\
<w:r><w:t>1</w:t></w:r>\
<w:r><w:fldChar w:fldCharType=\"end\"/></w:r>\
</w:p></w:ftr>"
    )
}

fn abstract_num(id: u32, bullet: bool) -> String {
    let mut s = format!(
        "<w:abstractNum w:abstractNumId=\"{id}\"><w:multiLevelType w:val=\"hybridMultilevel\"/>"
    );
    for lvl in 0..LIST_LEVELS {
        let left = LIST_INDENT_TWIPS * 2 * (lvl as u32 + 1);
        let (fmt, text) = if bullet {
            ("bullet", "\u{2022}".to_string())
        } else {
            ("decimal", format!("%{}.", lvl + 1))
        };
        let _ = write!(
            s,
            "<w:lvl w:ilvl=\"{lvl}\"><w:start w:val=\"1\"/><w:numFmt w:val=\"{fmt}\"/><w:lvlText w:val=\"{text}\"/><w:lvlJc w:val=\"left\"/>\
<w:pPr><w:ind w:left=\"{left}\" w:hanging=\"{LIST_INDENT_TWIPS}\"/></w:pPr></w:lvl>"
        );
    }
    s.push_str("</w:abstractNum>");
    s
}

fn styles() -> String {
    let mut s = format!(
        "{XML_HEAD}<w:styles {NS}><w:docDefaults><w:rPrDefault><w:rPr><w:rFonts w:ascii=\"Calibri\" w:hAnsi=\"Calibri\" w:cs=\"Calibri\"/>\
<w:sz w:val=\"22\"/><w:szCs w:val=\"22\"/><w:lang w:val=\"en-GB\"/></w:rPr></w:rPrDefault>\
<w:pPrDefault><w:pPr><w:spacing w:after=\"120\" w:line=\"264\" w:lineRule=\"auto\"/></w:pPr></w:pPrDefault></w:docDefaults>\
<w:style w:type=\"paragraph\" w:default=\"1\" w:styleId=\"Normal\"><w:name w:val=\"Normal\"/><w:qFormat/></w:style>\
<w:style w:type=\"paragraph\" w:styleId=\"ListParagraph\"><w:name w:val=\"List Paragraph\"/><w:basedOn w:val=\"Normal\"/><w:qFormat/>\
<w:pPr><w:spacing w:after=\"40\"/></w:pPr></w:style>"
    );
    let sizes = [40, 32, 28, 26, 24, 22];
    for (i, size) in sizes.iter().enumerate() {
        let n = i + 1;
        let _ = write!(
            s,
            "<w:style w:type=\"paragraph\" w:styleId=\"Heading{n}\"><w:name w:val=\"heading {n}\"/><w:basedOn w:val=\"Normal\"/><w:next w:val=\"Normal\"/><w:qFormat/>\
<w:pPr><w:keepNext/><w:spacing w:before=\"240\" w:after=\"80\"/><w:outlineLvl w:val=\"{i}\"/></w:pPr><w:rPr><w:b/><w:sz w:val=\"{size}\"/><w:szCs w:val=\"{size}\"/></w:rPr></w:style>"
        );
    }
    s.push_str(
        "<w:style w:type=\"character\" w:styleId=\"Hyperlink\"><w:name w:val=\"Hyperlink\"/><w:rPr><w:color w:val=\"0563C1\"/><w:u w:val=\"single\"/></w:rPr></w:style>\
<w:style w:type=\"table\" w:styleId=\"TableGrid\"><w:name w:val=\"Table Grid\"/><w:basedOn w:val=\"Normal\"/><w:tblPr><w:tblBorders>\
<w:top w:val=\"single\" w:sz=\"4\" w:space=\"0\" w:color=\"808080\"/><w:left w:val=\"single\" w:sz=\"4\" w:space=\"0\" w:color=\"808080\"/>\
<w:bottom w:val=\"single\" w:sz=\"4\" w:space=\"0\" w:color=\"808080\"/><w:right w:val=\"single\" w:sz=\"4\" w:space=\"0\" w:color=\"808080\"/>\
<w:insideH w:val=\"single\" w:sz=\"4\" w:space=\"0\" w:color=\"808080\"/><w:insideV w:val=\"single\" w:sz=\"4\" w:space=\"0\" w:color=\"808080\"/>\
</w:tblBorders><w:tblCellMar><w:left w:w=\"100\" w:type=\"dxa\"/><w:right w:w=\"100\" w:type=\"dxa\"/></w:tblCellMar></w:tblPr><w:tblStylePr w:type=\"firstRow\"><w:rPr><w:b/></w:rPr></w:tblStylePr></w:style></w:styles>",
    );
    s
}
