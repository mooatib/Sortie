use std::path::Path;

use super::*;

fn meta(stars: u8, label: Label, keywords: &[&str]) -> XmpMetadata {
    XmpMetadata {
        rating: Rating::new(stars).unwrap(),
        label,
        keywords: keywords.iter().map(|k| k.to_string()).collect(),
    }
}

fn render(existing: Option<&str>, meta: &XmpMetadata) -> String {
    let bytes = render_sidecar(existing.map(str::as_bytes), meta).unwrap();
    String::from_utf8(bytes).unwrap()
}

const NS: &str = "xmlns:rdf=\"http://www.w3.org/1999/02/22-rdf-syntax-ns#\" xmlns:xmp=\"http://ns.adobe.com/xap/1.0/\" xmlns:dc=\"http://purl.org/dc/elements/1.1/\"";

#[test]
fn sidecar_path_swaps_the_extension() {
    assert_eq!(
        sidecar_path(Path::new("/a/IMG_0001.JPG")),
        Path::new("/a/IMG_0001.xmp")
    );
    assert_eq!(
        sidecar_path(Path::new("/a/noext")),
        Path::new("/a/noext.xmp")
    );
}

#[test]
fn new_sidecar_has_the_standard_structure() {
    let out = render(None, &meta(4, Label::Green, &["Paris", "Sky"]));
    assert!(out.starts_with("<?xpacket begin="));
    assert!(out.contains("<x:xmpmeta"));
    assert!(out.contains("<xmp:Rating>4</xmp:Rating>"));
    assert!(out.contains("<xmp:Label>Green</xmp:Label>"));
    assert!(out.contains(
        "<dc:subject><rdf:Bag><rdf:li>Paris</rdf:li><rdf:li>Sky</rdf:li></rdf:Bag></dc:subject>"
    ));
    assert!(out.contains("xmlns:xmp=\"http://ns.adobe.com/xap/1.0/\""));
    assert!(out.contains("xmlns:dc=\"http://purl.org/dc/elements/1.1/\""));
    assert!(out.trim_end().ends_with("<?xpacket end=\"w\"?>"));
}

#[test]
fn new_sidecar_omits_unset_values() {
    let out = render(None, &meta(0, Label::None, &["Sky"]));
    assert!(!out.contains("Rating"));
    assert!(!out.contains("Label"));
    assert!(out.contains("<rdf:li>Sky</rdf:li>"));
}

#[test]
fn rendering_is_stable_when_repeated() {
    let m = meta(3, Label::Red, &["A", "B"]);
    let first = render(None, &m);
    let second = render(Some(&first), &m);
    assert_eq!(first, second);
}

#[test]
fn attribute_form_is_merged_and_removed() {
    let existing = format!(
        "<x:xmpmeta xmlns:x=\"adobe:ns:meta/\"><rdf:RDF {NS}><rdf:Description rdf:about=\"\" xmp:Rating=\"2\" xmp:Label=\"Blue\" xmp:CreatorTool=\"Cam\"/></rdf:RDF></x:xmpmeta>"
    );
    let out = render(Some(&existing), &meta(5, Label::None, &["Sky"]));
    assert!(out.contains("<xmp:Rating>5</xmp:Rating>"));
    assert!(out.contains("<xmp:Label>Blue</xmp:Label>"));
    assert!(!out.contains("xmp:Rating=\"2\""));
    assert!(!out.contains("xmp:Label=\"Blue\""));
    assert!(out.contains("xmp:CreatorTool=\"Cam\""));
    assert!(out.contains("<rdf:li>Sky</rdf:li>"));
}

#[test]
fn element_form_is_merged_and_keywords_are_unioned() {
    let existing = format!(
        "<x:xmpmeta xmlns:x=\"adobe:ns:meta/\"><rdf:RDF {NS}><rdf:Description rdf:about=\"\">\n<xmp:Rating>3</xmp:Rating>\n<dc:subject><rdf:Bag><rdf:li>sky</rdf:li><rdf:li>Old</rdf:li></rdf:Bag></dc:subject>\n</rdf:Description></rdf:RDF></x:xmpmeta>"
    );
    let out = render(Some(&existing), &meta(0, Label::Red, &["Sky", "New"]));
    assert_eq!(out.matches("<xmp:Rating>").count(), 1);
    assert!(out.contains("<xmp:Rating>3</xmp:Rating>"));
    assert!(out.contains("<xmp:Label>Red</xmp:Label>"));
    assert!(out.contains(
        "<dc:subject><rdf:Bag><rdf:li>sky</rdf:li><rdf:li>Old</rdf:li><rdf:li>New</rdf:li></rdf:Bag></dc:subject>"
    ));
    assert_eq!(out.matches("<dc:subject>").count(), 1);
}

#[test]
fn foreign_properties_and_other_descriptions_survive() {
    let existing = format!(
        "<?xpacket begin=\"x\" id=\"y\"?><x:xmpmeta xmlns:x=\"adobe:ns:meta/\"><rdf:RDF {NS} xmlns:crs=\"http://ns.adobe.com/camera-raw-settings/1.0/\"><rdf:Description rdf:about=\"\" crs:Exposure=\"+0.5\"><crs:Look><rdf:Seq><rdf:li>One</rdf:li></rdf:Seq></crs:Look></rdf:Description><rdf:Description rdf:about=\"\"><xmp:Rating>1</xmp:Rating><crs:Other>kept</crs:Other></rdf:Description></rdf:RDF></x:xmpmeta><?xpacket end=\"w\"?>"
    );
    let out = render(Some(&existing), &meta(4, Label::None, &[]));
    assert!(out.contains("crs:Exposure=\"+0.5\""));
    assert!(out.contains("<crs:Look><rdf:Seq><rdf:li>One</rdf:li></rdf:Seq></crs:Look>"));
    assert!(out.contains("<crs:Other>kept</crs:Other>"));
    assert!(out.contains("<?xpacket begin=\"x\" id=\"y\"?>"));
    assert_eq!(out.matches("<xmp:Rating>").count(), 1);
    assert!(out.contains("<xmp:Rating>4</xmp:Rating>"));
    assert!(!out.contains("<xmp:Rating>1</xmp:Rating>"));
}

#[test]
fn empty_description_becomes_a_full_element() {
    let existing = format!(
        "<x:xmpmeta xmlns:x=\"adobe:ns:meta/\"><rdf:RDF {NS}><rdf:Description rdf:about=\"\"/></rdf:RDF></x:xmpmeta>"
    );
    let out = render(Some(&existing), &meta(2, Label::None, &[]));
    assert!(out.contains("<xmp:Rating>2</xmp:Rating>"));
    assert!(out.contains("</rdf:Description>"));
    assert!(!out.contains("<rdf:Description rdf:about=\"\"/>"));
}

#[test]
fn rdf_without_description_gets_one() {
    let existing =
        format!("<x:xmpmeta xmlns:x=\"adobe:ns:meta/\"><rdf:RDF {NS}></rdf:RDF></x:xmpmeta>");
    let out = render(Some(&existing), &meta(2, Label::None, &[]));
    assert!(out.contains("<rdf:Description"));
    assert!(out.contains("<xmp:Rating>2</xmp:Rating>"));
    let empty = format!("<x:xmpmeta xmlns:x=\"adobe:ns:meta/\"><rdf:RDF {NS}/></x:xmpmeta>");
    let out = render(Some(&empty), &meta(2, Label::None, &[]));
    assert!(out.contains("<xmp:Rating>2</xmp:Rating>"));
    assert!(out.contains("</rdf:RDF>"));
}

#[test]
fn missing_namespaces_are_declared() {
    let existing = "<x:xmpmeta xmlns:x=\"adobe:ns:meta/\"><rdf:RDF xmlns:rdf=\"http://www.w3.org/1999/02/22-rdf-syntax-ns#\"><rdf:Description rdf:about=\"\"/></rdf:RDF></x:xmpmeta>";
    let out = render(Some(existing), &meta(1, Label::None, &["a"]));
    assert!(out.contains("xmlns:xmp=\"http://ns.adobe.com/xap/1.0/\""));
    assert!(out.contains("xmlns:dc=\"http://purl.org/dc/elements/1.1/\""));
}

#[test]
fn escaping_and_non_ascii_round_trip() {
    let m = meta(0, Label::None, &["Tom & Jerry <3 \"q\"", "Zürich 東京"]);
    let first = render(None, &m);
    assert!(first.contains("Tom &amp; Jerry &lt;3 &quot;q&quot;"));
    assert!(first.contains("Zürich 東京"));
    let second = render(Some(&first), &meta(0, Label::None, &[]));
    assert!(second.contains("Tom &amp; Jerry &lt;3 &quot;q&quot;"));
    assert!(second.contains("Zürich 東京"));
    let third = render(Some(&first), &m);
    assert_eq!(third.matches("<rdf:li>").count(), 2);
}

#[test]
fn entities_in_existing_keywords_are_decoded_before_merging() {
    let existing = format!(
        "<x:xmpmeta xmlns:x=\"adobe:ns:meta/\"><rdf:RDF {NS}><rdf:Description rdf:about=\"\"><dc:subject><rdf:Bag><rdf:li>A &amp; B</rdf:li><rdf:li>&#xFC;</rdf:li></rdf:Bag></dc:subject></rdf:Description></rdf:RDF></x:xmpmeta>"
    );
    let out = render(Some(&existing), &meta(0, Label::None, &["a & b"]));
    assert_eq!(out.matches("<rdf:li>").count(), 2);
    assert!(out.contains("<rdf:li>A &amp; B</rdf:li>"));
    assert!(out.contains("<rdf:li>ü</rdf:li>"));
}

#[test]
fn malformed_input_is_an_error() {
    let m = meta(1, Label::None, &[]);
    for bad in [
        "<x:xmpmeta><rdf:RDF></x:xmpmeta>",
        "<x:xmpmeta><rdf:RDF>",
        "not xml at all <<<",
        "<a attr=1/>",
        "",
    ] {
        let result = render_sidecar(Some(bad.as_bytes()), &m);
        assert!(result.is_err(), "{bad:?} should fail");
    }
    let no_rdf = render_sidecar(Some(b"<root><child/></root>"), &m);
    assert_eq!(no_rdf, Err(XmpError::NotXmp));
}

#[test]
fn is_empty_reports_nothing_to_write() {
    assert!(XmpMetadata::default().is_empty());
    assert!(!meta(1, Label::None, &[]).is_empty());
    assert!(!meta(0, Label::Red, &[]).is_empty());
    assert!(!meta(0, Label::None, &["a"]).is_empty());
}

#[test]
fn plain_text_subject_is_kept_as_keywords() {
    let existing = format!(
        "<x:xmpmeta xmlns:x=\"adobe:ns:meta/\"><rdf:RDF {NS}><rdf:Description rdf:about=\"\"><dc:subject>red, blue ,</dc:subject></rdf:Description></rdf:RDF></x:xmpmeta>"
    );
    let out = render(Some(&existing), &meta(0, Label::None, &["Blue", "Sky"]));
    assert_eq!(out.matches("<dc:subject>").count(), 1);
    assert!(out.contains(
        "<dc:subject><rdf:Bag><rdf:li>red</rdf:li><rdf:li>blue</rdf:li><rdf:li>Sky</rdf:li></rdf:Bag></dc:subject>"
    ));
}

#[test]
fn managed_properties_under_a_default_namespace_are_recognised() {
    let existing = "<x:xmpmeta xmlns:x=\"adobe:ns:meta/\"><rdf:RDF xmlns:rdf=\"http://www.w3.org/1999/02/22-rdf-syntax-ns#\"><rdf:Description rdf:about=\"\" xmlns=\"http://ns.adobe.com/xap/1.0/\"><Rating>2</Rating><Label>Blue</Label></rdf:Description></rdf:RDF></x:xmpmeta>";
    let out = render(Some(existing), &meta(4, Label::None, &[]));
    assert_eq!(out.matches("Rating>").count(), 2);
    assert!(out.contains("<xmp:Rating>4</xmp:Rating>"));
    assert!(out.contains("<xmp:Label>Blue</xmp:Label>"));
    assert!(!out.contains("<Rating>"));
    assert!(!out.contains("<Label>"));
}

#[test]
fn a_nested_description_does_not_disturb_the_outer_one() {
    let existing = format!(
        "<x:xmpmeta xmlns:x=\"adobe:ns:meta/\"><rdf:RDF {NS} xmlns:crs=\"urn:c\"><rdf:Description rdf:about=\"\"><crs:Thing><rdf:Description crs:Inner=\"1\"/></crs:Thing><xmp:Rating>1</xmp:Rating><dc:subject><rdf:Bag><rdf:li>old</rdf:li></rdf:Bag></dc:subject></rdf:Description></rdf:RDF></x:xmpmeta>"
    );
    let out = render(Some(&existing), &meta(3, Label::None, &["new"]));
    assert!(out.contains("<crs:Thing><rdf:Description crs:Inner=\"1\"/></crs:Thing>"));
    assert_eq!(out.matches("<xmp:Rating>").count(), 1);
    assert!(out.contains("<xmp:Rating>3</xmp:Rating>"));
    assert_eq!(out.matches("<dc:subject>").count(), 1);
    assert!(out.contains("<rdf:li>old</rdf:li><rdf:li>new</rdf:li>"));
}

#[test]
fn a_prefix_bound_to_another_namespace_is_not_rebound() {
    let existing = "<x:xmpmeta xmlns:x=\"adobe:ns:meta/\"><rdf:RDF xmlns:rdf=\"http://www.w3.org/1999/02/22-rdf-syntax-ns#\" xmlns:xmp=\"urn:other\" xmlns:dc=\"urn:other2\"><rdf:Description rdf:about=\"\" xmp:Thing=\"1\"/></rdf:RDF></x:xmpmeta>";
    let out = render(Some(existing), &meta(2, Label::None, &["a"]));
    assert!(out.contains("xmp:Thing=\"1\""));
    assert!(out.contains("xmlns:xmp1=\"http://ns.adobe.com/xap/1.0/\""));
    assert!(out.contains("xmlns:dc1=\"http://purl.org/dc/elements/1.1/\""));
    assert!(out.contains("<xmp1:Rating>2</xmp1:Rating>"));
    assert!(out.contains("<dc1:subject>"));
    assert!(!out.contains("<xmp:Rating>"));
}

#[test]
fn existing_sidecar_path_finds_other_letter_case() {
    let t = tempfile::TempDir::new().unwrap();
    std::fs::write(t.path().join("A.XMP"), b"x").unwrap();
    assert_eq!(
        existing_sidecar_path(&t.path().join("A.jpg")),
        t.path().join("A.XMP")
    );
    assert_eq!(
        existing_sidecar_path(&t.path().join("B.jpg")),
        t.path().join("B.xmp")
    );
}

#[test]
fn existing_sidecar_path_prefers_the_exact_name() {
    let t = tempfile::TempDir::new().unwrap();
    std::fs::write(t.path().join("a.xmp"), b"x").unwrap();
    std::fs::write(t.path().join("a.XMP"), b"x").unwrap();
    assert_eq!(
        existing_sidecar_path(&t.path().join("a.jpg")),
        t.path().join("a.xmp")
    );
}
