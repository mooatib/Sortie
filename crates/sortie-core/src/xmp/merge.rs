use std::collections::HashSet;

use quick_xml::events::{BytesEnd, BytesStart, BytesText, Event};
use quick_xml::{Reader, Writer};

use super::walk::{Found, Prefixes, Target, Walked, malformed, walk};
use super::{DC_NS, XMP_NS, XmpError, XmpMetadata, label_text};

pub(super) const SKELETON: &str = concat!(
    "<?xpacket begin=\"\u{feff}\" id=\"W5M0MpCehiHzreSzNTczkc9d\"?>\n",
    "<x:xmpmeta xmlns:x=\"adobe:ns:meta/\">\n",
    " <rdf:RDF xmlns:rdf=\"http://www.w3.org/1999/02/22-rdf-syntax-ns#\">\n",
    "  <rdf:Description rdf:about=\"\"/>\n",
    " </rdf:RDF>\n",
    "</x:xmpmeta>\n",
    "<?xpacket end=\"w\"?>\n",
);

pub(super) fn render(existing: &[u8], meta: &XmpMetadata) -> Result<Vec<u8>, XmpError> {
    let events = parse(existing)?;
    let prefixes = Prefixes::collect(&events)?;
    let Walked {
        mut events,
        found,
        target,
        rdf_prefix,
    } = walk(events, &prefixes)?;
    let children = managed_events(found, meta, &prefixes, rdf_prefix.as_deref());
    splice(
        &mut events,
        target,
        children,
        &prefixes,
        rdf_prefix.as_deref(),
    )?;
    write(&events)
}

fn parse(bytes: &[u8]) -> Result<Vec<Event<'static>>, XmpError> {
    let mut reader = Reader::from_reader(bytes);
    let mut events = Vec::new();
    let mut buffer = Vec::new();
    let mut open: usize = 0;
    loop {
        let event = reader.read_event_into(&mut buffer).map_err(malformed)?;
        match &event {
            Event::Eof => break,
            Event::Start(_) => open += 1,
            Event::End(_) => open = open.saturating_sub(1),
            _ => {}
        }
        events.push(event.into_owned());
        buffer.clear();
    }
    if open != 0 {
        return Err(XmpError::Malformed("an element is not closed".to_string()));
    }
    Ok(events)
}

fn qualified(prefix: Option<&str>, local: &str) -> String {
    match prefix {
        Some(prefix) => format!("{prefix}:{local}"),
        None => local.to_string(),
    }
}

fn keyword_union(existing: Vec<String>, ours: &[String]) -> Vec<String> {
    let mut seen = HashSet::new();
    existing
        .into_iter()
        .chain(ours.iter().cloned())
        .filter(|keyword| seen.insert(keyword.to_lowercase()))
        .collect()
}

fn text_element(out: &mut Vec<Event<'static>>, name: String, text: &str) {
    out.push(Event::Text(BytesText::new("\n   ").into_owned()));
    out.push(Event::Start(BytesStart::new(name.clone())));
    out.push(Event::Text(BytesText::new(text).into_owned()));
    out.push(Event::End(BytesEnd::new(name)));
}

fn subject_element(
    out: &mut Vec<Event<'static>>,
    keywords: &[String],
    prefixes: &Prefixes,
    rdf_prefix: Option<&str>,
) {
    let subject = qualified(Some(prefixes.dc_prefix()), "subject");
    let bag = qualified(rdf_prefix, "Bag");
    let item = qualified(rdf_prefix, "li");
    out.push(Event::Text(BytesText::new("\n   ").into_owned()));
    out.push(Event::Start(BytesStart::new(subject.clone())));
    out.push(Event::Start(BytesStart::new(bag.clone())));
    for keyword in keywords {
        out.push(Event::Start(BytesStart::new(item.clone())));
        out.push(Event::Text(BytesText::new(keyword).into_owned()));
        out.push(Event::End(BytesEnd::new(item.clone())));
    }
    out.push(Event::End(BytesEnd::new(bag)));
    out.push(Event::End(BytesEnd::new(subject)));
}

fn managed_events(
    found: Found,
    meta: &XmpMetadata,
    prefixes: &Prefixes,
    rdf_prefix: Option<&str>,
) -> Vec<Event<'static>> {
    let rating = if meta.rating.stars() > 0 {
        Some(meta.rating.stars().to_string())
    } else {
        found.rating
    };
    let label = label_text(meta.label).map(str::to_string).or(found.label);
    let keywords = keyword_union(found.keywords, &meta.keywords);
    let mut out = Vec::new();
    if let Some(rating) = rating {
        text_element(
            &mut out,
            qualified(Some(prefixes.xmp_prefix()), "Rating"),
            &rating,
        );
    }
    if let Some(label) = label {
        text_element(
            &mut out,
            qualified(Some(prefixes.xmp_prefix()), "Label"),
            &label,
        );
    }
    if !keywords.is_empty() {
        subject_element(&mut out, &keywords, prefixes, rdf_prefix);
    }
    out
}

fn ensure_namespace(start: &mut BytesStart<'static>, prefix: &str, uri: &str) {
    let key = format!("xmlns:{prefix}");
    let declared = start
        .attributes()
        .filter_map(Result::ok)
        .any(|attr| attr.key.as_ref() == key.as_bytes());
    if !declared {
        start.push_attribute((key.as_str(), uri));
    }
}

fn declare_namespaces(start: &mut BytesStart<'static>, prefixes: &Prefixes) {
    ensure_namespace(start, prefixes.xmp_prefix(), XMP_NS);
    ensure_namespace(start, prefixes.dc_prefix(), DC_NS);
}

fn description_block(
    children: Vec<Event<'static>>,
    prefixes: &Prefixes,
    rdf_prefix: Option<&str>,
) -> Vec<Event<'static>> {
    let name = qualified(rdf_prefix, "Description");
    let mut start = BytesStart::new(name.clone());
    if let Some(prefix) = rdf_prefix {
        start.push_attribute((format!("{prefix}:about").as_str(), ""));
    }
    declare_namespaces(&mut start, prefixes);
    let mut block = vec![
        Event::Text(BytesText::new("\n  ").into_owned()),
        Event::Start(start),
    ];
    block.extend(children);
    block.push(Event::Text(BytesText::new("\n  ").into_owned()));
    block.push(Event::End(BytesEnd::new(name)));
    block
}

fn start_at(events: &[Event<'static>], index: usize) -> Result<BytesStart<'static>, XmpError> {
    match events.get(index) {
        Some(Event::Start(start) | Event::Empty(start)) => Ok(start.clone()),
        _ => Err(XmpError::NotXmp),
    }
}

fn splice(
    events: &mut Vec<Event<'static>>,
    target: Target,
    children: Vec<Event<'static>>,
    prefixes: &Prefixes,
    rdf_prefix: Option<&str>,
) -> Result<(), XmpError> {
    match target {
        Target::Description { index, empty } => {
            let mut start = start_at(events, index)?;
            declare_namespaces(&mut start, prefixes);
            let mut replacement = vec![Event::Start(start.clone())];
            replacement.extend(children);
            if empty {
                replacement.push(Event::Text(BytesText::new("\n  ").into_owned()));
                replacement.push(Event::End(start.to_end().into_owned()));
            }
            events.splice(index..=index, replacement);
        }
        Target::EmptyRdf { index } => {
            let start = start_at(events, index)?;
            let mut replacement = vec![Event::Start(start.clone())];
            replacement.extend(description_block(children, prefixes, rdf_prefix));
            replacement.push(Event::Text(BytesText::new("\n ").into_owned()));
            replacement.push(Event::End(start.to_end().into_owned()));
            events.splice(index..=index, replacement);
        }
        Target::BeforeRdfEnd { index } => {
            let block = description_block(children, prefixes, rdf_prefix);
            events.splice(index..index, block);
        }
    }
    Ok(())
}

fn write(events: &[Event<'static>]) -> Result<Vec<u8>, XmpError> {
    let mut writer = Writer::new(Vec::new());
    for event in events {
        writer.write_event(event.borrow()).map_err(malformed)?;
    }
    Ok(writer.into_inner())
}
