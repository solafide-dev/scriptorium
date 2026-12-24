//! Translation metadata from the files that come with a folder or zip of USFM or USX books, which
//! have no place for it themselves.

use quick_xml::events::Event;
use quick_xml::Reader;

use crate::error::Error;
use crate::model::{clean_text, Metadata};
use crate::source::{decode_text, Source};
use crate::xml::{local_name, resolve_ref, text_of};

/// Fills the fields of `metadata` that are still empty.
pub fn fill(src: &dyn Source, metadata: &mut Metadata) -> Result<(), Error> {
    for path in src.files() {
        let name = path.rsplit('/').next().unwrap_or("").to_ascii_lowercase();
        let read: fn(&str) -> Metadata = match name.as_str() {
            "settings.xml" | "metadata.xml" => from_xml,
            "metadata.json" => from_burrito,
            "manifest.yaml" => from_manifest,
            "copr.htm" => from_ebible,
            _ if name.ends_with("metadata.xml") => from_xml,
            _ => continue,
        };
        let found = read(&decode_text(&src.read(&path)?.unwrap_or_default()));
        for (to, from) in [
            (&mut metadata.name, found.name),
            (&mut metadata.abbreviation, found.abbreviation),
            (&mut metadata.language, found.language),
            (&mut metadata.copyright, found.copyright),
        ] {
            if to.is_none() {
                *to = from.map(|v| clean_text(&v)).filter(|v| !v.is_empty());
            }
        }
    }
    Ok(())
}

/// A Digital Bible Library `metadata.xml`, or a Paratext project's `Settings.xml`.
fn from_xml(text: &str) -> Metadata {
    let mut reader = Reader::from_str(text);
    reader.config_mut().check_end_names = false;
    let mut m = Metadata::default();
    let mut path: Vec<String> = Vec::new();
    let mut value = String::new();
    loop {
        match reader.read_event() {
            Ok(Event::Start(e)) => {
                // Tags inside a statement separate its words.
                value.push(' ');
                if !path.iter().any(|p| p == "copyright") {
                    value.clear();
                }
                path.push(local_name(e.name().as_ref()));
            }
            Ok(Event::Text(t)) => value.push_str(&text_of(&t)),
            Ok(Event::CData(t)) => value.push_str(&String::from_utf8_lossy(t.as_ref())),
            Ok(Event::GeneralRef(r)) => value.push_str(&resolve_ref(&r)),
            Ok(Event::End(_)) => {
                let at = path.join("/");
                let field = match at.as_str() {
                    "DBLMetadata/identification/name" | "ScriptureText/FullName" => &mut m.name,
                    "DBLMetadata/identification/abbreviation" | "ScriptureText/Name" => {
                        &mut m.abbreviation
                    }
                    "DBLMetadata/language/iso" | "ScriptureText/LanguageIsoCode" => &mut m.language,
                    "DBLMetadata/copyright" | "ScriptureText/Copyright" => &mut m.copyright,
                    _ => {
                        path.pop();
                        continue;
                    }
                };
                let v = std::mem::take(&mut value);
                *field = Some(match at.as_str() {
                    // Paratext writes en:::, and its copyright is HTML.
                    "ScriptureText/LanguageIsoCode" => v.trim_end_matches(':').to_string(),
                    "ScriptureText/Copyright" => strip_html(&v),
                    _ => v,
                });
                path.pop();
            }
            Ok(Event::Eof) | Err(_) => return m,
            _ => {}
        }
    }
}

/// A Scripture Burrito `metadata.json`.
fn from_burrito(text: &str) -> Metadata {
    let json: serde_json::Value = serde_json::from_str(text).unwrap_or_default();
    // Names are given by language; take English if there is one.
    let pick = |v: &serde_json::Value| {
        v.get("en")
            .or_else(|| v.as_object()?.values().next())
            .unwrap_or(v)
            .as_str()
            .map(String::from)
    };
    let id = &json["identification"];
    let rights = &json["copyright"];
    Metadata {
        name: pick(&id["name"]),
        abbreviation: pick(&id["abbreviation"]),
        language: json["languages"][0]["tag"].as_str().map(String::from),
        copyright: pick(&rights["fullStatementPlain"])
            .or_else(|| pick(&rights["shortStatements"][0]["statement"]))
            .map(|s| strip_html(&s)),
        versification: None,
    }
}

/// An unfoldingWord resource container's `manifest.yaml`: the plain values under `dublin_core`.
fn from_manifest(text: &str) -> Metadata {
    let mut m = Metadata::default();
    let mut section = "";
    let mut parent = "";
    let mut outer = None;
    for line in text.lines() {
        let indent = line.len() - line.trim_start().len();
        let Some((key, value)) = line.trim().split_once(':') else {
            continue;
        };
        if indent == 0 {
            section = key;
            outer = None;
            continue;
        }
        if section != "dublin_core" || key.starts_with('-') {
            continue;
        }
        let top = *outer.get_or_insert(indent) == indent;
        if top {
            parent = key;
        }
        let field = match (top, parent, key) {
            (true, _, "title") => &mut m.name,
            (true, _, "identifier") => &mut m.abbreviation,
            (true, _, "rights") => &mut m.copyright,
            (false, "language", "identifier") => &mut m.language,
            _ => continue,
        };
        *field = Some(value.trim().trim_matches(['\'', '"']).to_string());
    }
    // The identifier is the abbreviation in lower case.
    m.abbreviation = m.abbreviation.map(|a| a.to_uppercase());
    m
}

/// The `copr.htm` in eBible.org's downloads.
fn from_ebible(text: &str) -> Metadata {
    let between = |from: &str, to: &str| {
        let (_, rest) = text.split_once(from)?;
        rest.split_once(to).map(|(v, _)| strip_html(v))
    };
    Metadata {
        name: between("<title>", "</title>"),
        abbreviation: None,
        language: between("ethnologue.org/language/", "'")
            .or_else(|| between("<html lang=\"", "\"")),
        copyright: between("<p align=\"center\"><a href='copyright.htm'>", "</p>"),
        versification: None,
    }
}

fn strip_html(s: &str) -> String {
    let mut out = String::new();
    let mut in_tag = false;
    for c in s.chars() {
        match c {
            '<' => in_tag = true,
            '>' if in_tag => {
                in_tag = false;
                out.push(' ');
            }
            _ if !in_tag => out.push(c),
            _ => {}
        }
    }
    let out = out
        .replace("&nbsp;", " ")
        .replace("&copy;", "©")
        .replace("&quot;", "\"")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&amp;", "&");
    clean_text(&out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn show(m: Metadata) -> [String; 4] {
        [m.name, m.abbreviation, m.language, m.copyright]
            .map(|v| clean_text(&v.unwrap_or_default()))
    }

    #[test]
    fn each_kind() {
        let dbl = "<DBLMetadata version=\"2.0\"><identification><name>A Bible</name>\
            <nameLocal>Una Biblia</nameLocal><abbreviation>AB</abbreviation></identification>\
            <language><iso>spa</iso><name>Spanish</name></language><copyright><fullStatement>\
            <statementContent type=\"xhtml\"><p>© 2020 A &amp; B</p><p>All rights</p></statementContent>\
            </fullStatement></copyright></DBLMetadata>";
        assert_eq!(
            show(from_xml(dbl)),
            ["A Bible", "AB", "spa", "© 2020 A & B All rights"]
        );
        let paratext = "<ScriptureText><Name>AB</Name><FullName>A Bible</FullName>\
            <LanguageIsoCode>es:::</LanguageIsoCode><Copyright>&lt;p&gt;© 2020&lt;/p&gt;</Copyright></ScriptureText>";
        assert_eq!(show(from_xml(paratext)), ["A Bible", "AB", "es", "© 2020"]);
        let burrito = r#"{"identification":{"name":{"en":"A Bible"},"abbreviation":{"en":"AB"}},
            "languages":[{"tag":"es"}],"copyright":{"shortStatements":[{"statement":"<p>© 2020</p>"}]}}"#;
        assert_eq!(
            show(from_burrito(burrito)),
            ["A Bible", "AB", "es", "© 2020"]
        );
        let manifest = "dublin_core:\n  creator: 'X'\n  identifier: 'ult'\n  language:\n    identifier: 'en'\n    \
            title: 'English'\n  rights: 'CC BY-SA 4.0'\n  title: 'A Bible'\nprojects:\n  -\n    title: 'Genesis'\n";
        assert_eq!(
            show(from_manifest(manifest)),
            ["A Bible", "ULT", "en", "CC BY-SA 4.0"]
        );
    }
}
