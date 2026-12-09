use std::collections::HashSet;

use quick_xml::XmlVersion;
use quick_xml::escape::resolve_predefined_entity;
use quick_xml::events::{BytesEnd, BytesStart, Event};
use quick_xml::name::QName;

use super::{DC_NS, XMP_NS, XmpError};

pub(super) fn malformed(err: impl std::fmt::Display) -> XmpError {
    XmpError::Malformed(err.to_string())
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Managed {
    Rating,
    Label,
    Subject,
}

#[derive(Debug, Default)]
pub(super) struct Prefixes {
    xmp: Vec<String>,
    dc: Vec<String>,
    bound: HashSet<String>,
    xmp_default: bool,
    dc_default: bool,
    xmp_write: String,
    dc_write: String,
}

fn free_prefix(wanted: &str, bound: &HashSet<String>) -> String {
    if !bound.contains(wanted) {
        return wanted.to_string();
    }
    let mut n: u32 = 1;
    loop {
        let candidate = format!("{wanted}{n}");
        if !bound.contains(&candidate) {
            return candidate;
        }
        n += 1;
    }
}

impl Prefixes {
    pub(super) fn collect(events: &[Event<'static>]) -> Result<Self, XmpError> {
        let mut prefixes = Self::default();
        for event in events {
            let (Event::Start(start) | Event::Empty(start)) = event else {
                continue;
            };
            for attr in start.attributes() {
                let attr = attr.map_err(malformed)?;
                let key = attr.key.as_ref();
                let prefix = match key.strip_prefix(b"xmlns:") {
                    Some(prefix) => Some(String::from_utf8_lossy(prefix).into_owned()),
                    None if key == b"xmlns" => None,
                    None => continue,
                };
                let uri = attr
                    .normalized_value(XmlVersion::Implicit1_0)
                    .map_err(malformed)?;
                prefixes.bind(prefix, &uri);
            }
        }
        prefixes.xmp_write = match prefixes.xmp.first() {
            Some(prefix) => prefix.clone(),
            None => free_prefix("xmp", &prefixes.bound),
        };
        prefixes.dc_write = match prefixes.dc.first() {
            Some(prefix) => prefix.clone(),
            None => free_prefix("dc", &prefixes.bound),
        };
        Ok(prefixes)
    }

    fn bind(&mut self, prefix: Option<String>, uri: &str) {
        match prefix {
            Some(prefix) => {
                if uri == XMP_NS {
                    self.xmp.push(prefix.clone());
                } else if uri == DC_NS {
                    self.dc.push(prefix.clone());
                }
                self.bound.insert(prefix);
            }
            None => {
                self.xmp_default |= uri == XMP_NS;
                self.dc_default |= uri == DC_NS;
            }
        }
    }

    pub(super) fn xmp_prefix(&self) -> &str {
        &self.xmp_write
    }

    pub(super) fn dc_prefix(&self) -> &str {
        &self.dc_write
    }

    fn kind_of(&self, name: QName<'_>, attribute: bool) -> Option<Managed> {
        let (in_xmp, in_dc) = match name.prefix() {
            Some(raw) => {
                let prefix = std::str::from_utf8(raw.as_ref()).ok()?;
                (
                    self.xmp.iter().any(|known| known == prefix),
                    self.dc.iter().any(|known| known == prefix),
                )
            }
            None if attribute => return None,
            None => (self.xmp_default, self.dc_default),
        };
        match name.local_name().as_ref() {
            b"Rating" if in_xmp => Some(Managed::Rating),
            b"Label" if in_xmp => Some(Managed::Label),
            b"subject" if in_dc => Some(Managed::Subject),
            _ => None,
        }
    }
}

#[derive(Debug, Default)]
pub(super) struct Found {
    pub(super) rating: Option<String>,
    pub(super) label: Option<String>,
    pub(super) keywords: Vec<String>,
}

#[derive(Debug, Clone, Copy)]
pub(super) enum Target {
    Description { index: usize, empty: bool },
    EmptyRdf { index: usize },
    BeforeRdfEnd { index: usize },
}

pub(super) struct Walked {
    pub(super) events: Vec<Event<'static>>,
    pub(super) found: Found,
    pub(super) target: Target,
    pub(super) rdf_prefix: Option<String>,
}

struct Skip {
    kind: Managed,
    end_depth: usize,
    text: String,
    saw_item: bool,
}

struct Walker<'p> {
    prefixes: &'p Prefixes,
    out: Vec<Event<'static>>,
    found: Found,
    target: Option<Target>,
    depth: usize,
    in_description: Option<usize>,
    skip: Option<Skip>,
    rdf_prefix: Option<String>,
    rdf_seen: bool,
}

pub(super) fn walk(events: Vec<Event<'static>>, prefixes: &Prefixes) -> Result<Walked, XmpError> {
    let mut walker = Walker {
        prefixes,
        out: Vec::with_capacity(events.len()),
        found: Found::default(),
        target: None,
        depth: 0,
        in_description: None,
        skip: None,
        rdf_prefix: None,
        rdf_seen: false,
    };
    for event in events {
        walker.step(event)?;
    }
    match (walker.target, walker.rdf_seen) {
        (Some(target), true) => Ok(Walked {
            events: walker.out,
            found: walker.found,
            target,
            rdf_prefix: walker.rdf_prefix,
        }),
        _ => Err(XmpError::NotXmp),
    }
}

fn local_is(name: QName<'_>, wanted: &[u8]) -> bool {
    name.local_name().as_ref() == wanted
}

fn non_empty(text: &str) -> Option<String> {
    let trimmed = text.trim();
    (!trimmed.is_empty()).then(|| trimmed.to_string())
}

impl Walker<'_> {
    fn step(&mut self, event: Event<'static>) -> Result<(), XmpError> {
        if self.skip.is_some() {
            return self.step_skipped(event);
        }
        match event {
            Event::Start(start) => self.start(start),
            Event::Empty(start) => self.empty(start),
            Event::End(end) => {
                self.end(&end);
                self.out.push(Event::End(end));
                Ok(())
            }
            other => {
                self.out.push(other);
                Ok(())
            }
        }
    }

    fn managed_child(&self, start: &BytesStart<'_>) -> Option<Managed> {
        if self.in_description == Some(self.depth) {
            self.prefixes.kind_of(start.name(), false)
        } else {
            None
        }
    }

    fn note_rdf(&mut self, start: &BytesStart<'_>) {
        if !self.rdf_seen {
            self.rdf_seen = true;
            self.rdf_prefix = start
                .name()
                .prefix()
                .map(|prefix| String::from_utf8_lossy(prefix.as_ref()).into_owned());
        }
    }

    fn start(&mut self, start: BytesStart<'static>) -> Result<(), XmpError> {
        if let Some(kind) = self.managed_child(&start) {
            self.drop_trailing_blank();
            self.depth += 1;
            self.skip = Some(Skip {
                kind,
                end_depth: self.depth,
                text: String::new(),
                saw_item: false,
            });
            return Ok(());
        }
        let name = start.name();
        let event = if local_is(name, b"Description") && self.in_description.is_none() {
            let stripped = self.strip(&start)?;
            if self.target.is_none() {
                self.target = Some(Target::Description {
                    index: self.out.len(),
                    empty: false,
                });
            }
            self.in_description = Some(self.depth + 1);
            Event::Start(stripped)
        } else {
            if local_is(name, b"RDF") {
                self.note_rdf(&start);
            }
            Event::Start(start)
        };
        self.depth += 1;
        self.out.push(event);
        Ok(())
    }

    fn empty(&mut self, start: BytesStart<'static>) -> Result<(), XmpError> {
        if self.managed_child(&start).is_some() {
            self.drop_trailing_blank();
            return Ok(());
        }
        let name = start.name();
        if local_is(name, b"Description") && self.in_description.is_none() {
            let stripped = self.strip(&start)?;
            if self.target.is_none() {
                self.target = Some(Target::Description {
                    index: self.out.len(),
                    empty: true,
                });
            }
            self.out.push(Event::Empty(stripped));
            return Ok(());
        }
        if local_is(name, b"RDF") {
            self.note_rdf(&start);
            if self.target.is_none() {
                self.target = Some(Target::EmptyRdf {
                    index: self.out.len(),
                });
            }
        }
        self.out.push(Event::Empty(start));
        Ok(())
    }

    fn drop_trailing_blank(&mut self) {
        let blank = matches!(
            self.out.last(),
            Some(Event::Text(text)) if text.iter().all(u8::is_ascii_whitespace)
        );
        if blank {
            self.out.pop();
        }
    }

    fn end(&mut self, end: &BytesEnd<'_>) {
        self.depth = self.depth.saturating_sub(1);
        if local_is(end.name(), b"RDF") && self.rdf_seen && self.target.is_none() {
            self.target = Some(Target::BeforeRdfEnd {
                index: self.out.len(),
            });
        }
        if self.in_description == Some(self.depth + 1) {
            self.in_description = None;
        }
    }

    fn strip(&mut self, start: &BytesStart<'static>) -> Result<BytesStart<'static>, XmpError> {
        let mut kept = start.clone();
        kept.clear_attributes();
        for attr in start.attributes() {
            let attr = attr.map_err(malformed)?;
            match self.prefixes.kind_of(attr.key, true) {
                Some(Managed::Rating) => {
                    let value = attr
                        .normalized_value(XmlVersion::Implicit1_0)
                        .map_err(malformed)?;
                    self.found.rating = non_empty(&value).or(self.found.rating.take());
                }
                Some(Managed::Label) => {
                    let value = attr
                        .normalized_value(XmlVersion::Implicit1_0)
                        .map_err(malformed)?;
                    self.found.label = non_empty(&value).or(self.found.label.take());
                }
                _ => {
                    kept.push_attribute(attr);
                }
            }
        }
        Ok(kept)
    }

    fn step_skipped(&mut self, event: Event<'static>) -> Result<(), XmpError> {
        let Some(mut skip) = self.skip.take() else {
            return Ok(());
        };
        match event {
            Event::Start(start) => {
                self.depth += 1;
                if local_is(start.name(), b"li") {
                    skip.saw_item = true;
                    skip.text.clear();
                }
            }
            Event::End(end) => {
                if local_is(end.name(), b"li") && skip.kind == Managed::Subject {
                    if let Some(keyword) = non_empty(&skip.text) {
                        self.found.keywords.push(keyword);
                    }
                    skip.text.clear();
                }
                self.depth = self.depth.saturating_sub(1);
                if self.depth + 1 == skip.end_depth {
                    self.finish_skip(skip);
                    return Ok(());
                }
            }
            Event::Text(text) => skip.text.push_str(&text.decode().map_err(malformed)?),
            Event::CData(data) => skip.text.push_str(&data.decode().map_err(malformed)?),
            Event::GeneralRef(reference) => {
                if let Some(ch) = reference.resolve_char_ref().map_err(malformed)? {
                    skip.text.push(ch);
                } else if let Some(text) =
                    resolve_predefined_entity(&reference.decode().map_err(malformed)?)
                {
                    skip.text.push_str(text);
                }
            }
            _ => {}
        }
        self.skip = Some(skip);
        Ok(())
    }

    fn finish_skip(&mut self, skip: Skip) {
        match skip.kind {
            Managed::Rating => {
                self.found.rating = non_empty(&skip.text).or(self.found.rating.take())
            }
            Managed::Label => self.found.label = non_empty(&skip.text).or(self.found.label.take()),
            Managed::Subject if !skip.saw_item => {
                let words = skip.text.split(',').filter_map(non_empty);
                self.found.keywords.extend(words);
            }
            Managed::Subject => {}
        }
    }
}
