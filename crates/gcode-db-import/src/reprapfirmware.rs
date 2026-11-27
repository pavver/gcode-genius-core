//! RepRapFirmware: generated from the Duet3D G-code dictionary (one HTML page).
//!
//! Each command is an `<h2>` "M104: Title" followed by `<h3>` sub-sections
//! (Usage, Parameters, Examples, Notes, ...). Parameters are `<li><strong>Snnn</strong> text</li>`.
//! The page has no version tag; the cached copy in `.cache` pins what was imported.

use crate::fetch::fetch;
use crate::util::{clean_text, patterns};
use gcode_db::model::{
    Argument, Command, CommandsFile, Example, Generated, Parameter, Value, ValueType, Variant,
};
use gcode_db::{canonical_code, compare_codes};
use std::collections::BTreeMap;

const URL: &str = "https://docs.duet3d.com/en/User_manual/Reference/Gcodes";

struct Section {
    id: String,
    code: String,
    title: String,
    description: Option<String>,
    since: Option<String>,
    parameters: Vec<Parameter>,
    argument: Option<Argument>,
    examples: Vec<Example>,
    notes: Vec<String>,
}

patterns!(Patterns {
    h2 = r#"(?s)<h2 id="([^"]+)"[^>]*>(.*?)</h2>"#,
    title = r"^([GMT]\d*(?:\.\d+)?):\s*(.+)$",
    tabset = r#"(?s)<tabset>.*?<div class="tabset-panel">(.*?)</div>.*?</tabset>"#,
    heading = r#"(?s)<h([345]) [^>]*>(.*?)</h[345]>"#,
    para = r"(?s)<p>(.*?)</p>",
    pre = r#"(?s)<pre[^>]*>(.*?)</pre>"#,
    li = r"(?s)<li>(.*?)</li>",
    strong = r"(?s)^\s*<strong>(.*?)</strong>(.*)$",
    since = r"(?i)(?:RRF|firmware|version)\s*v?(\d+\.\d+(?:\.\d+)?(?:[a-z0-9.-]*)?)\s*(?:and|or)\s*(?:later|newer)",
});

pub fn import() -> Result<CommandsFile, Box<dyn std::error::Error>> {
    let p = Patterns::new()?;
    let html = fetch(URL)?;
    let heads: Vec<(usize, usize, String, String)> =
        p.h2.captures_iter(&html)
            .map(|c| {
                let m = c.get_match();
                (
                    m.start(),
                    m.end(),
                    c[1].to_string(),
                    clean_text(&c[2]).trim_start_matches('¶').trim().to_string(),
                )
            })
            .collect();

    let mut sections = Vec::new();
    for (i, (_, body_start, id, title)) in heads.iter().enumerate() {
        let Some(caps) = p.title.captures(title) else {
            continue;
        };
        let end = heads.get(i + 1).map_or(html.len(), |h| h.0);
        // Stop at a following <h1> too (end of the command chapter).
        let body = &html[*body_start..end];
        let body = body.find("<h1 ").map_or(body, |p| &body[..p]);
        let code = if &caps[1] == "T" {
            "T".to_string()
        } else {
            canonical_code(&caps[1])
        };
        sections.push(parse_section(
            &p,
            id.clone(),
            code,
            caps[2].trim().to_string(),
            body,
        ));
    }

    let mut by_code: BTreeMap<String, Vec<&Section>> = BTreeMap::new();
    for section in &sections {
        by_code
            .entry(section.code.clone())
            .or_default()
            .push(section);
    }
    let mut commands: Vec<Command> = by_code
        .into_iter()
        .map(|(code, sections)| {
            if sections.len() == 1 {
                single(code, sections[0])
            } else {
                with_variants(code, &sections)
            }
        })
        .collect();
    commands.sort_by(|a, b| compare_codes(&a.code, &b.code));

    Ok(CommandsFile {
        generated: Some(Generated {
            by: "gcode-db-import reprapfirmware".into(),
            from: URL.into(),
            r#ref: None,
        }),
        commands,
    })
}

fn url(id: &str) -> String {
    format!("{URL}#{id}")
}

fn non_empty<T>(items: Vec<T>) -> Option<Vec<T>> {
    (!items.is_empty()).then_some(items)
}

fn single(code: String, s: &Section) -> Command {
    Command {
        code,
        title: Some(s.title.clone()),
        description: s.description.clone(),
        since: s.since.clone(),
        parameters: s.parameters.clone(),
        argument: s.argument.clone(),
        examples: non_empty(s.examples.clone()),
        notes: non_empty(s.notes.clone()),
        url: Some(url(&s.id)),
        ..Default::default()
    }
}

fn with_variants(code: String, sections: &[&Section]) -> Command {
    Command {
        code,
        title: Some(
            sections
                .iter()
                .map(|s| s.title.as_str())
                .collect::<Vec<_>>()
                .join(" / "),
        ),
        variants: Some(
            sections
                .iter()
                .map(|s| Variant {
                    id: s.id.clone(),
                    title: Some(s.title.clone()),
                    description: s.description.clone(),
                    since: s.since.clone(),
                    requires: None,
                    parameters: s.parameters.clone(),
                    constraints: Vec::new(),
                    examples: s.examples.clone(),
                    notes: s.notes.clone(),
                    url: Some(url(&s.id)),
                })
                .collect(),
        ),
        notes: Some(vec![
            "The variant is chosen by the parameters used (and, for G10, by the machine mode)."
                .into(),
        ]),
        ..Default::default()
    }
}

/// "RRF 3.5 and later", "firmware 3.01 or later", "In RRF 3.4.0 and later".
fn since_version(p: &Patterns, text: &str) -> Option<String> {
    p.since
        .captures(text)
        .map(|c| c[1].trim_end_matches('.').to_string())
}

fn parse_section(p: &Patterns, id: String, code: String, title: String, body: &str) -> Section {
    // Version tabs ("RepRapFirmware 3.5 and later" / "3.4.x and earlier"): keep the
    // first panel, which documents the current firmware.
    let body = p.tabset.replace_all(body, "$1");
    let body = body.as_ref();
    let mut parts: Vec<(String, &str)> = Vec::new();
    let mut last_end = 0;
    let mut last_name = "Description".to_string();
    for c in p.heading.captures_iter(body) {
        let m = c.get_match();
        parts.push((last_name, &body[last_end..m.start()]));
        last_name = clean_text(&c[2]).trim_start_matches('¶').trim().to_string();
        last_end = m.end();
    }
    parts.push((last_name, &body[last_end..]));

    let mut section = Section {
        id,
        code,
        title,
        description: None,
        since: None,
        parameters: Vec::new(),
        argument: None,
        examples: Vec::new(),
        notes: Vec::new(),
    };
    let mut description = Vec::new();
    for (name, html) in parts {
        let lower = name.to_lowercase();
        if lower.starts_with("parameters") {
            for item in p.li.captures_iter(html) {
                parse_parameter_item(p, &item[1], &mut section);
            }
        } else if lower.starts_with("example") {
            for block in p.pre.captures_iter(html) {
                let code = clean_text(&block[1].replace('\n', "<br>"));
                if !code.is_empty() {
                    section.examples.push(Example {
                        code,
                        description: None,
                    });
                }
            }
        } else if lower.starts_with("description") {
            description.extend(
                p.para
                    .captures_iter(html)
                    .map(|c| clean_text(&c[1]))
                    .filter(|t| !t.is_empty()),
            );
        } else if lower.starts_with("usage") {
            // Usage lines only repeat the parameters; nothing to add.
        } else {
            // Notes, Order dependency, and other remarks (list items, or paragraphs).
            let items: Vec<String> = if p.li.is_match(html) {
                p.li.captures_iter(html)
                    .map(|c| clean_text(&c[1]))
                    .collect()
            } else {
                p.para
                    .captures_iter(html)
                    .map(|c| clean_text(&c[1]))
                    .collect()
            };
            for item in items {
                if !item.is_empty() && !section.notes.contains(&item) {
                    section.notes.push(item);
                }
            }
        }
    }
    section.since = since_version(p, &section.title)
        .or_else(|| description.first().and_then(|d| since_version(p, d)));
    if !description.is_empty() {
        section.description = Some(description.join("\n\n"));
    }
    section
}

/// Value of a parameter written after its letter: "nnn", "n", "\"name\"", "nnn:nnn", "1".
fn parse_value_spec(spec: &str) -> Option<Value> {
    let spec = spec.trim().trim_end_matches(':').trim();
    if spec.is_empty() {
        return Some(Value::of(ValueType::Flag));
    }
    if spec.starts_with('"') || spec.starts_with('{') && spec.ends_with('}') && spec.contains('"') {
        let mut v = Value::of(ValueType::String);
        v.name = Some(spec.trim_matches(['"', '{', '}']).to_string());
        return Some(v);
    }
    if is_plain_number(spec) {
        let mut v = Value::of(ValueType::Enum);
        v.value = Some(spec.to_string());
        return Some(v);
    }
    let item_kind = |item: &str| -> Option<ValueType> {
        match item.trim_end_matches("...").trim_end_matches('.') {
            "n" | "nn" => Some(ValueType::Int),
            "nnn" | "n.n" | "0.n" | "aaa" | "bbb" | "ccc" | "ddd" | "eee" | "fff" | "ttt"
            | "sss" | "rrr" | "ppp" | "xxx" | "yyy" | "zzz" | "nnnn" => Some(ValueType::Float),
            "" => None,
            other if other.starts_with('"') => Some(ValueType::String),
            _ => None,
        }
    };
    if spec.contains(':') {
        let first = spec.split(':').next().unwrap_or("");
        let mut v = Value::of(item_kind(first).unwrap_or(ValueType::Any));
        v.list_separator = Some(':');
        v.name = Some(spec.to_string());
        return Some(v);
    }
    if spec.contains("n.n.n") {
        let mut v = Value::of(ValueType::String);
        v.name = Some("address".into());
        return Some(v);
    }
    if let Some(kind) = item_kind(spec) {
        let mut v = Value::of(kind);
        if !spec.chars().all(|c| c == 'n' || c == '.') {
            v.name = Some(spec.to_string());
        }
        return Some(v);
    }
    // Words such as "mode:" are headings inside the list, not values.
    None
}

/// `-?\d+(\.\d+)?`: "1", "-5", "0.5".
fn is_plain_number(text: &str) -> bool {
    let digits = |t: &str| !t.is_empty() && t.bytes().all(|b| b.is_ascii_digit());
    let text = text.strip_prefix('-').unwrap_or(text);
    match text.split_once('.') {
        Some((int, frac)) => digits(int) && digits(frac),
        None => digits(text),
    }
}

/// "Snnn" -> ("S", "nnn"): an uppercase letter and the rest of a single line.
fn split_letter(part: &str) -> Option<(String, String)> {
    let mut chars = part.chars();
    let letter = chars.next().filter(char::is_ascii_uppercase)?;
    let rest = chars.as_str();
    (!rest.contains('\n')).then(|| (letter.to_string(), rest.to_string()))
}

fn parse_parameter_item(p: &Patterns, item_html: &str, section: &mut Section) {
    let Some(caps) = p.strong.captures(item_html) else {
        let text = clean_text(item_html);
        if !text.is_empty() {
            section.notes.push(text);
        }
        return;
    };
    let form = clean_text(&caps[1]);
    // Nested lists belong to the description.
    let description = clean_text(&caps[2]);
    let description = description
        .trim_start_matches([':', '-', ' '])
        .trim()
        .to_string();

    // "Snnn", "X,Y,Z" (letters sharing a value form), "Unnn, Vnnn, Annn, ...".
    let parts: Vec<&str> = form
        .split(',')
        .map(str::trim)
        .filter(|part| !part.is_empty() && *part != "...")
        .collect();
    let mut forms: Vec<(String, String)> = Vec::new();
    for part in &parts {
        let Some(form) = split_letter(part) else {
            return;
        };
        forms.push(form);
    }
    // In "X,Y,Z nnn" style only the last part carries the value form.
    let shared = forms
        .last()
        .map(|(_, spec)| spec.clone())
        .unwrap_or_default();
    let since = since_version(p, &description);
    let optional = description
        .to_lowercase()
        .contains("optional")
        .then_some(true);
    for (letter, spec) in forms {
        let spec = if spec.is_empty() {
            shared.clone()
        } else {
            spec
        };
        let Some(value) = parse_value_spec(&spec) else {
            continue;
        };
        add_parameter(
            section,
            letter,
            value,
            &description,
            optional,
            since.clone(),
        );
    }
}

fn add_parameter(
    section: &mut Section,
    letter: String,
    mut value: Value,
    description: &str,
    optional: Option<bool>,
    since: Option<String>,
) {
    let description = description.to_string();
    if value.kind == ValueType::Enum {
        value.description = (!description.is_empty()).then(|| description.clone());
    }
    match section.parameters.iter_mut().find(|p| p.name == letter) {
        Some(existing) => {
            let values = existing.values.get_or_insert_with(Vec::new);
            if !values.contains(&value) {
                values.push(value.clone());
            }
            if existing.description.is_none() && value.kind != ValueType::Enum {
                existing.description = (!description.is_empty()).then(|| description.clone());
            }
        }
        None => section.parameters.push(Parameter {
            name: letter,
            optional,
            description: (value.kind != ValueType::Enum && !description.is_empty())
                .then(|| description.clone()),
            values: Some(vec![value.clone()]),
            since: since.clone(),
            ..Default::default()
        }),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn value_specs() {
        assert_eq!(parse_value_spec("nnn").unwrap().kind, ValueType::Float);
        assert_eq!(parse_value_spec("n").unwrap().kind, ValueType::Int);
        assert_eq!(
            parse_value_spec("\"name\"").unwrap().kind,
            ValueType::String
        );
        assert_eq!(parse_value_spec("1").unwrap().value.as_deref(), Some("1"));
        assert_eq!(
            parse_value_spec("n:n:n...").unwrap().list_separator,
            Some(':')
        );
        assert_eq!(parse_value_spec("").unwrap().kind, ValueType::Flag);
        assert!(parse_value_spec(" mode:").is_none());
        assert!(is_plain_number("-0.5") && !is_plain_number("1.") && !is_plain_number("n"));
    }

    #[test]
    fn versions() {
        let p = Patterns::new().unwrap();
        let since_version = |t| since_version(&p, t);
        assert_eq!(
            since_version("Supported in RRF 3.5 and later").as_deref(),
            Some("3.5")
        );
        assert_eq!(
            since_version("firmware 3.01 or later").as_deref(),
            Some("3.01")
        );
    }
}
