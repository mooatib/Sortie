mod merge;
mod walk;

#[cfg(test)]
mod tests;

use std::ffi::OsString;
use std::path::{Path, PathBuf};

use crate::tags::{Label, Rating};

pub(crate) const XMP_NS: &str = "http://ns.adobe.com/xap/1.0/";
pub(crate) const DC_NS: &str = "http://purl.org/dc/elements/1.1/";

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct XmpMetadata {
    pub rating: Rating,
    pub label: Label,
    pub keywords: Vec<String>,
}

impl XmpMetadata {
    pub fn is_empty(&self) -> bool {
        self.rating.stars() == 0 && self.label == Label::None && self.keywords.is_empty()
    }
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum XmpError {
    #[error("the sidecar is not well-formed XML: {0}")]
    Malformed(String),
    #[error("the sidecar has no rdf:RDF element")]
    NotXmp,
}

pub fn sidecar_path(media: &Path) -> PathBuf {
    media.with_extension("xmp")
}

pub fn existing_sidecar_path(media: &Path) -> PathBuf {
    let canonical = sidecar_path(media);
    let (Some(parent), Some(name)) = (canonical.parent(), canonical.file_name()) else {
        return canonical;
    };
    let wanted = name.to_string_lossy().to_lowercase();
    let Ok(entries) = std::fs::read_dir(parent) else {
        return canonical;
    };
    let mut matches: Vec<OsString> = entries
        .filter_map(Result::ok)
        .map(|entry| entry.file_name())
        .filter(|found| found.to_string_lossy().to_lowercase() == wanted)
        .collect();
    if matches.iter().any(|found| found == name) {
        return canonical;
    }
    matches.sort();
    match matches.into_iter().next() {
        Some(found) => parent.join(found),
        None => canonical,
    }
}

pub fn render_sidecar(existing: Option<&[u8]>, meta: &XmpMetadata) -> Result<Vec<u8>, XmpError> {
    merge::render(existing.unwrap_or(merge::SKELETON.as_bytes()), meta)
}

pub(crate) fn label_text(label: Label) -> Option<&'static str> {
    match label {
        Label::None => None,
        Label::Red => Some("Red"),
        Label::Yellow => Some("Yellow"),
        Label::Green => Some("Green"),
        Label::Blue => Some("Blue"),
        Label::Purple => Some("Purple"),
    }
}
