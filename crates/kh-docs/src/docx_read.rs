//! Word (.docx) reader. Reads text, headings, lists, tables and pictures, and says what it left out.
//!
//! The file is untrusted: see [`crate::docx_zip`] for size limits, [`crate::docx_xml`] for XML
//! limits. Nothing is ever fetched, executed or written to disk. Relationships that point outside
//! the file are never opened.

use std::collections::HashMap;
use std::io::Read;

use serde::Serialize;

use crate::docx_body::{Env, LeftOut, LeftOutKind, read_body};
use crate::docx_parts::{Numbering, Rel, Styles, parse_rels};
use crate::docx_zip::{MAX_DOCX_BYTES, MAX_IMAGE_BYTES, MAX_XML_BYTES, Package, resolve_target};
use crate::error::{DocsError, Result};
use crate::model::Document;
use crate::picture::sniff;

/// Most pictures taken from one file.
pub const MAX_PICTURES: usize = 1000;

const DEFAULT_MAIN_PART: &str = "word/document.xml";

/// A picture found in the file. Save it in the project under `name` and the document will show it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ImportedPicture {
    /// The name the document uses for this picture.
    pub name: String,
    /// The picture file. Not sent to the interface.
    #[serde(skip)]
    pub bytes: Vec<u8>,
}

/// The result of opening a Word file.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DocxImport {
    /// The text and structure.
    pub document: Document,
    /// Pictures to save into the project.
    pub pictures: Vec<ImportedPicture>,
    /// What the file had that Docs does not keep.
    pub left_out: Vec<LeftOut>,
}

/// Read a Word file from any reader.
pub fn read_docx<R: Read>(reader: R) -> Result<DocxImport> {
    let mut bytes = Vec::new();
    reader
        .take(MAX_DOCX_BYTES as u64 + 1)
        .read_to_end(&mut bytes)?;
    read_docx_bytes(bytes)
}

/// Read a Word file held in memory.
pub fn read_docx_bytes(bytes: Vec<u8>) -> Result<DocxImport> {
    let mut pkg = Package::open(bytes)?;
    let main = main_part(&mut pkg)?;
    let dir = main.rsplit_once('/').map_or("", |(d, _)| d).to_string();
    let file = main.rsplit('/').next().unwrap_or("").to_string();
    let rels = optional_rels(&mut pkg, &format!("{dir}/_rels/{file}.rels"))?;
    let styles = match part_for(&mut pkg, &rels, "styles", &dir)? {
        Some(xml) => Styles::parse(&xml)?,
        None => Styles::default(),
    };
    let numbering = match part_for(&mut pkg, &rels, "numbering", &dir)? {
        Some(xml) => Numbering::parse(&xml)?,
        None => Numbering::default(),
    };
    let body_xml = pkg
        .read(&main, MAX_XML_BYTES)?
        .ok_or(DocsError::NotAWordFile)?;
    let had_macros = pkg.has("word/vbaProject.bin");

    let env = Env {
        rels: rels.iter().map(|r| (r.id.clone(), r.clone())).collect(),
        styles: &styles,
        numbering: &numbering,
    };
    let mut pictures: Vec<ImportedPicture> = Vec::new();
    let mut names: HashMap<String, Option<String>> = HashMap::new();
    // Kept by the part named, because any number of relationship ids can point at one picture.
    let mut resolve = |rid: &str, _alt: &str| -> Result<Option<String>> {
        let Some(path) = picture_path(&env.rels, rid, &dir) else {
            return Ok(None);
        };
        if let Some(known) = names.get(&path) {
            return Ok(known.clone());
        }
        let found = load_picture(&mut pkg, &path, &mut pictures)?;
        names.insert(path, found.clone());
        Ok(found)
    };
    let (blocks, mut left) = read_body(&body_xml, &env, &mut resolve)?;
    if had_macros {
        *left.entry(LeftOutKind::Macros).or_insert(0) += 1;
    }
    let mut document = Document { blocks };
    document.normalize();
    let left_out = left
        .into_iter()
        .map(|(kind, count)| LeftOut { kind, count })
        .collect();
    Ok(DocxImport {
        document,
        pictures,
        left_out,
    })
}

fn main_part(pkg: &mut Package) -> Result<String> {
    let root = optional_rels(pkg, "_rels/.rels")?;
    let found = root
        .iter()
        .find(|r| r.kind == "officeDocument" && !r.external)
        .and_then(|r| resolve_target("", &r.target))
        .filter(|p| pkg.has(p));
    match found {
        Some(p) => Ok(p),
        None if pkg.has(DEFAULT_MAIN_PART) => Ok(DEFAULT_MAIN_PART.to_string()),
        None => Err(DocsError::NotAWordFile),
    }
}

fn optional_rels(pkg: &mut Package, path: &str) -> Result<Vec<Rel>> {
    match pkg.read(path.trim_start_matches('/'), MAX_XML_BYTES)? {
        Some(xml) => parse_rels(&xml),
        None => Ok(Vec::new()),
    }
}

fn part_for(pkg: &mut Package, rels: &[Rel], kind: &str, dir: &str) -> Result<Option<Vec<u8>>> {
    let Some(path) = rels
        .iter()
        .find(|r| r.kind == kind && !r.external)
        .and_then(|r| resolve_target(dir, &r.target))
    else {
        return Ok(None);
    };
    pkg.read(&path, MAX_XML_BYTES)
}

/// The part inside the file that a picture relationship names.
fn picture_path(rels: &HashMap<String, Rel>, rid: &str, dir: &str) -> Option<String> {
    let rel = rels.get(rid).filter(|r| r.kind == "image" && !r.external)?;
    resolve_target(dir, &rel.target)
}

fn load_picture(
    pkg: &mut Package,
    path: &str,
    pictures: &mut Vec<ImportedPicture>,
) -> Result<Option<String>> {
    if pictures.len() >= MAX_PICTURES {
        return Ok(None);
    }
    let bytes = match pkg.read(path, MAX_IMAGE_BYTES) {
        Ok(Some(b)) => b,
        Ok(None) | Err(DocsError::TooLarge) => return Ok(None),
        Err(e) => return Err(e),
    };
    let Some((kind, _, _)) = sniff(&bytes) else {
        return Ok(None);
    };
    let name = format!("image-{}.{}", pictures.len() + 1, kind.extension());
    pictures.push(ImportedPicture {
        name: name.clone(),
        bytes,
    });
    Ok(Some(name))
}
