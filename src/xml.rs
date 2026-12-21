//! Small helpers over quick-xml shared by the XML readers.

use quick_xml::events::{BytesRef, BytesStart};
use quick_xml::XmlVersion;

/// Local name of an element, without any namespace prefix, lowercased for Zefania/OSIS matching
/// only where callers ask.
pub(crate) fn local_name(qname: &[u8]) -> String {
    let name = match qname.iter().rposition(|&b| b == b':') {
        Some(i) => &qname[i + 1..],
        None => qname,
    };
    String::from_utf8_lossy(name).into_owned()
}

/// Attribute value by local name, unescaped.
pub(crate) fn attr(e: &BytesStart, name: &str) -> Option<String> {
    for a in e.attributes().with_checks(false).flatten() {
        if local_name(a.key.as_ref()) == name {
            return Some(
                a.decoded_and_normalized_value(XmlVersion::Implicit1_0, e.decoder())
                    .map(|c| c.into_owned())
                    .unwrap_or_else(|_| String::from_utf8_lossy(&a.value).into_owned()),
            );
        }
    }
    None
}

/// Decodes a text event.
pub(crate) fn text_of(t: &quick_xml::events::BytesText) -> String {
    t.xml_content(XmlVersion::Implicit1_0)
        .map(|c| c.into_owned())
        .unwrap_or_else(|_| String::from_utf8_lossy(t.as_ref()).into_owned())
}

/// Resolves an entity or character reference such as `&amp;` or `&#x2014;`.
pub(crate) fn resolve_ref(r: &BytesRef) -> String {
    if let Ok(Some(c)) = r.resolve_char_ref() {
        return c.to_string();
    }
    let name = r.decode().map(|c| c.into_owned()).unwrap_or_default();
    match name.as_str() {
        "amp" => "&".into(),
        "lt" => "<".into(),
        "gt" => ">".into(),
        "quot" => "\"".into(),
        "apos" => "'".into(),
        "nbsp" => " ".into(),
        other => format!("&{other};"),
    }
}
