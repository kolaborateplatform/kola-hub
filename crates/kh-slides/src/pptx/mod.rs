//! The `.pptx` writer: package parts built by hand, no template and no external tool.

mod parts;
mod read;
mod read_slide;
mod read_xml;
mod read_zip;
mod slide;

use std::collections::{BTreeSet, HashMap};
use std::io::{Cursor, Write};

use zip::{CompressionMethod, ZipWriter, write::SimpleFileOptions};

use crate::error::SlidesError;
use crate::fit::{SLIDE_H, SLIDE_W, fit_slide};
use crate::model::{Deck, Layout};
use crate::picture::{MAX_TOTAL_PICTURE_BYTES, Picture};

use parts::{LAYOUTS, layout_part, master_part, notes_master_part, notes_slide, theme_part};
use slide::{Placed, slide_xml};

pub use read::{LeftOut, LeftOutKind, PptxImport, read_pptx};
pub use read_zip::MAX_PPTX_BYTES;

pub(crate) const NS_A: &str = "http://schemas.openxmlformats.org/drawingml/2006/main";
pub(crate) const NS_R: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
pub(crate) const NS_P: &str = "http://schemas.openxmlformats.org/presentationml/2006/main";
pub(crate) const XML: &str = "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n";

const PRES_TYPE: &str = "application/vnd.openxmlformats-officedocument.presentationml";
const NOTES_PAGE_W: i64 = 6_858_000;
const NOTES_PAGE_H: i64 = 9_144_000;

/// The pictures a deck uses, by the ids its slides name.
pub type Pictures = HashMap<String, Picture>;

/// What was written.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct WriteReport {
    /// Slides in the file.
    pub slides: usize,
    /// Picture slides that got their picture.
    pub pictures_placed: usize,
    /// Picture slides left empty because the picture was not supplied.
    pub pictures_missing: usize,
    /// Slide numbers (from 0) whose text is too long even at the smallest size.
    pub overflowing: Vec<usize>,
}

/// Escapes text for XML and drops characters XML 1.0 cannot hold. Line breaks become spaces,
/// because one paragraph is one line of a slide.
pub(crate) fn esc(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\t' | '\n' | '\r' => out.push(' '),
            c if (c as u32) < 0x20 || matches!(c, '\u{FFFE}' | '\u{FFFF}') => {}
            c => out.push(c),
        }
    }
    out
}

const CORE_PROPS_REL: &str =
    "http://schemas.openxmlformats.org/package/2006/relationships/metadata/core-properties";

fn rel_type(kind: &str) -> String {
    if kind.starts_with("http") {
        kind.to_string()
    } else {
        format!("{NS_R}/{kind}")
    }
}

fn rels(entries: &[(String, &str, String)]) -> String {
    let body: String = entries
        .iter()
        .map(|(id, kind, target)| {
            format!(
                "<Relationship Id=\"{id}\" Type=\"{}\" Target=\"{target}\"/>",
                rel_type(kind)
            )
        })
        .collect();
    format!(
        "{XML}<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\">{body}</Relationships>"
    )
}

fn rel(id: usize, kind: &'static str, target: String) -> (String, &'static str, String) {
    (format!("rId{id}"), kind, target)
}

/// The files of the package and the content type of each.
#[derive(Default)]
struct Package {
    files: Vec<(String, Vec<u8>)>,
    overrides: Vec<(String, String)>,
    media_extensions: BTreeSet<(&'static str, &'static str)>,
}

impl Package {
    fn xml(&mut self, name: &str, content_type: &str, xml: String) {
        self.overrides
            .push((format!("/{name}"), content_type.to_string()));
        self.files.push((name.to_string(), xml.into_bytes()));
    }

    fn plain(&mut self, name: &str, xml: String) {
        self.files.push((name.to_string(), xml.into_bytes()));
    }

    fn content_types(&self) -> String {
        let defaults: String = [
            (
                "rels",
                "application/vnd.openxmlformats-package.relationships+xml",
            ),
            ("xml", "application/xml"),
        ]
        .iter()
        .chain(self.media_extensions.iter())
        .map(|(e, t)| format!("<Default Extension=\"{e}\" ContentType=\"{t}\"/>"))
        .collect();
        let overrides: String = self
            .overrides
            .iter()
            .map(|(p, t)| format!("<Override PartName=\"{p}\" ContentType=\"{t}\"/>"))
            .collect();
        format!(
            "{XML}<Types xmlns=\"http://schemas.openxmlformats.org/package/2006/content-types\">{defaults}{overrides}</Types>"
        )
    }
}

/// Distinct supplied pictures in first-use order, and how many picture slides lack theirs.
fn collect_media<'a>(deck: &'a Deck, pictures: &'a Pictures) -> (Vec<&'a str>, usize) {
    let mut order: Vec<&str> = Vec::new();
    let mut missing = 0;
    for slide in deck.slides.iter().filter(|s| s.layout == Layout::Picture) {
        let Some(p) = &slide.picture else {
            missing += 1;
            continue;
        };
        if !pictures.contains_key(&p.id) {
            missing += 1;
        } else if !order.contains(&p.id.as_str()) {
            order.push(p.id.as_str());
        }
    }
    (order, missing)
}

fn core_props(title: &str) -> String {
    format!(
        "{XML}<cp:coreProperties xmlns:cp=\"http://schemas.openxmlformats.org/package/2006/metadata/core-properties\" xmlns:dc=\"http://purl.org/dc/elements/1.1/\"><dc:title>{}</dc:title></cp:coreProperties>",
        esc(title)
    )
}

/// Writes the deck as a `.pptx` to `out`. The deck is checked first; picture slides whose
/// picture is not in `pictures` are written without it and counted in the report.
pub fn write_pptx<W: Write>(
    deck: &Deck,
    pictures: &Pictures,
    mut out: W,
) -> Result<WriteReport, SlidesError> {
    deck.check()?;
    let (media, missing) = collect_media(deck, pictures);
    let media_bytes: usize = media
        .iter()
        .filter_map(|id| pictures.get(*id))
        .map(|p| p.bytes().len())
        .sum();
    if media_bytes > MAX_TOTAL_PICTURE_BYTES {
        return Err(SlidesError::OverLimit {
            what: "the total size of pictures in bytes",
            limit: MAX_TOTAL_PICTURE_BYTES,
        });
    }
    let n = deck.slides.len();
    let has_notes = deck.slides.iter().any(|s| !s.notes.trim().is_empty());
    let mut pkg = Package::default();
    let mut report = WriteReport {
        slides: n,
        pictures_missing: missing,
        ..WriteReport::default()
    };

    pkg.plain(
        "_rels/.rels",
        rels(&[
            rel(1, "officeDocument", "ppt/presentation.xml".into()),
            rel(2, CORE_PROPS_REL, "docProps/core.xml".into()),
            rel(3, "extended-properties", "docProps/app.xml".into()),
        ]),
    );
    pkg.xml(
        "docProps/core.xml",
        "application/vnd.openxmlformats-package.core-properties+xml",
        core_props(&deck.title),
    );
    pkg.xml(
        "docProps/app.xml",
        "application/vnd.openxmlformats-officedocument.extended-properties+xml",
        format!(
            "{XML}<Properties xmlns=\"http://schemas.openxmlformats.org/officeDocument/2006/extended-properties\"><Application>Kola Hub</Application><Slides>{n}</Slides></Properties>"
        ),
    );

    let slide_ids: String = (1..=n)
        .map(|i| format!("<p:sldId id=\"{}\" r:id=\"rId{}\"/>", 255 + i, i + 1))
        .collect();
    let notes_list = if has_notes {
        format!(
            "<p:notesMasterIdLst><p:notesMasterId r:id=\"rId{}\"/></p:notesMasterIdLst>",
            n + 3
        )
    } else {
        String::new()
    };
    pkg.xml(
        "ppt/presentation.xml",
        &format!("{PRES_TYPE}.presentation.main+xml"),
        format!(
            "{XML}<p:presentation xmlns:a=\"{NS_A}\" xmlns:r=\"{NS_R}\" xmlns:p=\"{NS_P}\" saveSubsetFonts=\"1\"><p:sldMasterIdLst><p:sldMasterId id=\"2147483648\" r:id=\"rId1\"/></p:sldMasterIdLst>{notes_list}<p:sldIdLst>{slide_ids}</p:sldIdLst><p:sldSz cx=\"{SLIDE_W}\" cy=\"{SLIDE_H}\"/><p:notesSz cx=\"{NOTES_PAGE_W}\" cy=\"{NOTES_PAGE_H}\"/></p:presentation>"
        ),
    );
    let mut pres_rels = vec![rel(
        1,
        "slideMaster",
        "slideMasters/slideMaster1.xml".into(),
    )];
    pres_rels.extend((1..=n).map(|i| rel(i + 1, "slide", format!("slides/slide{i}.xml"))));
    pres_rels.push(rel(n + 2, "theme", "theme/theme1.xml".into()));
    if has_notes {
        pres_rels.push(rel(
            n + 3,
            "notesMaster",
            "notesMasters/notesMaster1.xml".into(),
        ));
    }
    pkg.plain("ppt/_rels/presentation.xml.rels", rels(&pres_rels));

    pkg.xml(
        "ppt/slideMasters/slideMaster1.xml",
        &format!("{PRES_TYPE}.slideMaster+xml"),
        master_part(),
    );
    let mut master_rels: Vec<_> = (1..=LAYOUTS.len())
        .map(|i| {
            rel(
                i,
                "slideLayout",
                format!("../slideLayouts/slideLayout{i}.xml"),
            )
        })
        .collect();
    master_rels.push(rel(
        LAYOUTS.len() + 1,
        "theme",
        "../theme/theme1.xml".into(),
    ));
    pkg.plain(
        "ppt/slideMasters/_rels/slideMaster1.xml.rels",
        rels(&master_rels),
    );
    for (i, (name, kind, layout)) in LAYOUTS.iter().enumerate() {
        let num = i + 1;
        pkg.xml(
            &format!("ppt/slideLayouts/slideLayout{num}.xml"),
            &format!("{PRES_TYPE}.slideLayout+xml"),
            layout_part(name, kind, *layout),
        );
        pkg.plain(
            &format!("ppt/slideLayouts/_rels/slideLayout{num}.xml.rels"),
            rels(&[rel(
                1,
                "slideMaster",
                "../slideMasters/slideMaster1.xml".into(),
            )]),
        );
    }
    pkg.xml(
        "ppt/theme/theme1.xml",
        "application/vnd.openxmlformats-officedocument.theme+xml",
        theme_part(),
    );

    for (i, s) in deck.slides.iter().enumerate() {
        let num = i + 1;
        let layout_no = LAYOUTS
            .iter()
            .position(|(_, _, l)| *l == s.layout)
            .map_or(2, |p| p + 1);
        let mut entries = vec![rel(
            1,
            "slideLayout",
            format!("../slideLayouts/slideLayout{layout_no}.xml"),
        )];
        let picture = s
            .picture
            .as_ref()
            .filter(|_| s.layout == Layout::Picture)
            .and_then(|p| {
                let at = media.iter().position(|m| *m == p.id)?;
                Some((at, p, pictures.get(&p.id)?))
            });
        let rid = "rId2".to_string();
        let placed = picture.map(|(at, p, pic)| {
            let target = format!("../media/image{}.{}", at + 1, pic.kind().extension());
            entries.push(rel(2, "image", target));
            report.pictures_placed += 1;
            Placed {
                rid: &rid,
                alt: &p.alt,
                picture: pic,
            }
        });
        let fit = fit_slide(s);
        if fit.overflow {
            report.overflowing.push(i);
        }
        pkg.xml(
            &format!("ppt/slides/slide{num}.xml"),
            &format!("{PRES_TYPE}.slide+xml"),
            slide_xml(s, fit, placed),
        );
        if !s.notes.trim().is_empty() {
            let next = entries.len() + 1;
            entries.push(rel(
                next,
                "notesSlide",
                format!("../notesSlides/notesSlide{num}.xml"),
            ));
            pkg.xml(
                &format!("ppt/notesSlides/notesSlide{num}.xml"),
                &format!("{PRES_TYPE}.notesSlide+xml"),
                notes_slide(&s.notes, esc),
            );
            pkg.plain(
                &format!("ppt/notesSlides/_rels/notesSlide{num}.xml.rels"),
                rels(&[
                    rel(1, "notesMaster", "../notesMasters/notesMaster1.xml".into()),
                    rel(2, "slide", format!("../slides/slide{num}.xml")),
                ]),
            );
        }
        pkg.plain(
            &format!("ppt/slides/_rels/slide{num}.xml.rels"),
            rels(&entries),
        );
    }

    if has_notes {
        pkg.xml(
            "ppt/notesMasters/notesMaster1.xml",
            &format!("{PRES_TYPE}.notesMaster+xml"),
            notes_master_part(),
        );
        pkg.plain(
            "ppt/notesMasters/_rels/notesMaster1.xml.rels",
            rels(&[rel(1, "theme", "../theme/theme2.xml".into())]),
        );
        pkg.xml(
            "ppt/theme/theme2.xml",
            "application/vnd.openxmlformats-officedocument.theme+xml",
            theme_part(),
        );
    }

    for (at, id) in media.iter().enumerate() {
        if let Some(pic) = pictures.get(*id) {
            let kind = pic.kind();
            pkg.media_extensions
                .insert((kind.extension(), kind.content_type()));
            pkg.files.push((
                format!("ppt/media/image{}.{}", at + 1, kind.extension()),
                pic.bytes().to_vec(),
            ));
        }
    }

    let bytes = zip_package(&pkg)?;
    out.write_all(&bytes)
        .map_err(|e| SlidesError::Write(e.to_string()))?;
    Ok(report)
}

fn zip_package(pkg: &Package) -> Result<Vec<u8>, SlidesError> {
    let fail = |e: &dyn std::fmt::Display| SlidesError::Write(e.to_string());
    let mut zip = ZipWriter::new(Cursor::new(Vec::new()));
    let options = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
    zip.start_file("[Content_Types].xml", options)
        .map_err(|e| fail(&e))?;
    zip.write_all(pkg.content_types().as_bytes())
        .map_err(|e| fail(&e))?;
    for (name, bytes) in &pkg.files {
        zip.start_file(name, options).map_err(|e| fail(&e))?;
        zip.write_all(bytes).map_err(|e| fail(&e))?;
    }
    zip.finish().map(Cursor::into_inner).map_err(|e| fail(&e))
}
