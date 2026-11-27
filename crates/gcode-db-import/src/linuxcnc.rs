//! LinuxCNC: generated from docs/src/gcode/g-code.adoc and m-code.adoc.
//!
//! Each command is a `== G4 Dwell(((index)))` section. The first `[source,ngc]`
//! block is the usage line (`G4 P-`, `G2 axes offsets`), `* 'P' - text` bullets
//! describe parameters, and "It is an error if:" lists the error conditions.

use crate::fetch::{fetch, github_raw};
use crate::util::{clean_text, patterns};
use gcode_db::model::{
    Command, CommandsFile, Constraint, ConstraintRule, Example, Generated, Parameter, Value,
    ValueType, Variant,
};
use gcode_db::{canonical_code, compare_codes};
use std::collections::BTreeMap;

const REPO: &str = "LinuxCNC/linuxcnc";
const REF: &str = "788ef4e5d3b809aab12db860ed9f111063ddf8b8";
const FILES: &[(&str, &str)] = &[
    (
        "docs/src/gcode/g-code.adoc",
        "https://linuxcnc.org/docs/html/gcode/g-code.html",
    ),
    (
        "docs/src/gcode/m-code.adoc",
        "https://linuxcnc.org/docs/html/gcode/m-code.html",
    ),
];
const AXES: &[&str] = &["X", "Y", "Z", "A", "B", "C", "U", "V", "W"];

patterns!(Patterns {
    range = r"^[GM]\d+\s*-\s*[GM]\d+",
    code = r"^([GM]\d+(?:\.\d+)?)(?:,\s*|\s+and\s+|\s+|$)",
    fixed_l = r"^L(\d+)\s+",
    heading = r"(?m)^== (.+)$",
    index_terms = r"\(\(\(.*?\)\)\)",
    index_line = r"(?m)^\(\(\(.*?\)\)\)\s*\n",
    anchor = r"(?m)^\[\[([^\]]+)\]\]\s*$",
    xref_label = r"<<[^,>]+,([^>]+)>>",
    xref = r"<<([^>]+)>>",
    quoted = r"'([^'\s][^']*)'",
    emphasis = r"\b_([^_\s]+)_\b",
    block = r"(?ms)^(?:\.([^\n]*)\n)?\[source,ngc\]\n-{4,}\n(.*?)\n-{4,}",
    bullet = r"(?m)^\* '([A-Z$](?:\.\d+)?)-?'\s*-\s*(.+(?:\n[ \t]+\S.*)*)",
    mode = r"(?m)^\*\* '(?:Mode )?(\d+):?\s*([^']*)'\s*-\s*(.+)",
});

/// Codes named in a section title, the fixed `L` word of a variant, and the rest of the title.
type TitleCodes = (Vec<String>, Option<(String, String)>, String);

struct Section {
    anchor: Option<String>,
    codes: Vec<String>,
    /// For "G10 L2": the fixed L value, which makes this a variant.
    fixed: Option<(String, String)>,
    title: String,
    description: Option<String>,
    parameters: Vec<Parameter>,
    constraints: Vec<Constraint>,
    examples: Vec<Example>,
    notes: Vec<String>,
    site: &'static str,
}

pub fn import() -> Result<CommandsFile, Box<dyn std::error::Error>> {
    let p = Patterns::new()?;
    let mut sections = Vec::new();
    for (path, site) in FILES {
        let text = fetch(&github_raw(REPO, REF, path))?;
        sections.extend(split_sections(&p, &text, site));
    }

    // Plain sections first, then variants (G10 L1, L2, ...) attached to their code.
    let mut commands: BTreeMap<String, Command> = BTreeMap::new();
    for section in &sections {
        for code in &section.codes {
            let command = commands.entry(code.clone()).or_insert_with(|| Command {
                code: code.clone(),
                ..Default::default()
            });
            match &section.fixed {
                None => {
                    command.title = Some(section.title.clone());
                    command.description = section.description.clone();
                    command.parameters = section.parameters.clone();
                    command.constraints = non_empty(section.constraints.clone());
                    command.examples = non_empty(section.examples.clone());
                    command.notes = non_empty(section.notes.clone());
                    command.url = Some(url(section));
                }
                Some((letter, value)) => {
                    command.title.get_or_insert_with(|| section.title.clone());
                    command.url.get_or_insert_with(|| url(section));
                    command.variants.get_or_insert_with(Vec::new).push(Variant {
                        id: format!("{code}-{letter}{value}").to_lowercase(),
                        title: Some(format!("{code} {letter}{value}: {}", section.title)),
                        description: section.description.clone(),
                        since: None,
                        requires: None,
                        parameters: section.parameters.clone(),
                        constraints: section.constraints.clone(),
                        examples: section.examples.clone(),
                        notes: section.notes.clone(),
                        url: Some(url(section)),
                    });
                }
            }
        }
    }
    for command in commands.values_mut() {
        if let Some(variants) = &command.variants {
            command.notes = Some(vec!["The variant is selected by the L word.".into()]);
            let mut titles: Vec<String> = Vec::new();
            for v in variants {
                let t = v
                    .title
                    .as_deref()
                    .and_then(|t| t.split_once(": "))
                    .map_or(String::new(), |(_, t)| t.to_string());
                if !t.is_empty() && !titles.contains(&t) {
                    titles.push(t);
                }
            }
            command.title = Some(titles.join(" / "));
        }
    }

    let mut result: Vec<Command> = commands.into_values().collect();
    result.sort_by(|a, b| compare_codes(&a.code, &b.code));
    Ok(CommandsFile {
        generated: Some(Generated {
            by: "gcode-db-import linuxcnc".into(),
            from: format!("https://github.com/{REPO}/tree/{REF}/docs/src/gcode"),
            r#ref: Some(REF.into()),
        }),
        commands: result,
    })
}

fn non_empty<T>(items: Vec<T>) -> Option<Vec<T>> {
    (!items.is_empty()).then_some(items)
}

fn url(section: &Section) -> String {
    match &section.anchor {
        Some(anchor) => format!("{}#{anchor}", section.site),
        None => section.site.to_string(),
    }
}

/// Codes named in a section title, plus the rest of the title.
fn title_codes(p: &Patterns, title: &str) -> Option<TitleCodes> {
    let explicit: &[(&str, &[&str])] = &[
        (
            "G17 - G19.1",
            &["G17", "G18", "G19", "G17.1", "G18.1", "G19.1"],
        ),
        ("M62 - M65", &["M62", "M63", "M64", "M65"]),
        (
            "G54-G59.3",
            &[
                "G54", "G55", "G56", "G57", "G58", "G59", "G59.1", "G59.2", "G59.3",
            ],
        ),
        ("G38._n_", &["G38.2", "G38.3", "G38.4", "G38.5"]),
    ];
    for (prefix, codes) in explicit {
        if let Some(rest) = title.strip_prefix(prefix) {
            return Some((
                codes.iter().map(|c| c.to_string()).collect(),
                None,
                rest.trim().to_string(),
            ));
        }
    }
    // Ranges that only introduce a group of sections (G80-G89, M100-M199) are skipped.
    if p.range.is_match(title) {
        return None;
    }
    let mut rest = title;
    let mut codes = Vec::new();
    while let Some(c) = p.code.captures(rest) {
        codes.push(canonical_code(&c[1]));
        rest = &rest[c.get_match().end()..];
    }
    if codes.is_empty() {
        return None;
    }
    let mut fixed = None;
    if let Some(c) = p.fixed_l.captures(rest) {
        fixed = Some(("L".to_string(), c[1].to_string()));
        rest = &rest[c.get_match().end()..];
    }
    Some((codes, fixed, rest.trim().to_string()))
}

fn split_sections(p: &Patterns, text: &str, site: &'static str) -> Vec<Section> {
    let heads: Vec<(usize, usize, String)> = p
        .heading
        .captures_iter(text)
        .map(|c| {
            let m = c.get_match();
            (
                m.start(),
                m.end(),
                p.index_terms.replace_all(&c[1], "").trim().to_string(),
            )
        })
        .collect();

    let mut sections = Vec::new();
    for (i, (start, end, title)) in heads.iter().enumerate() {
        let Some((codes, fixed, rest)) = title_codes(p, title) else {
            continue;
        };
        let body_end = heads.get(i + 1).map_or(text.len(), |h| h.0);
        let body = &text[*end..body_end];
        // The [[anchor]] line just before the heading.
        let anchor = p
            .anchor
            .captures_iter(&text[start.saturating_sub(200)..*start])
            .last()
            .map(|c| c[1].to_string());
        let mut section = Section {
            anchor,
            codes,
            fixed,
            title: rest,
            description: None,
            parameters: Vec::new(),
            constraints: Vec::new(),
            examples: Vec::new(),
            notes: Vec::new(),
            site,
        };
        parse_body(p, &mut section, body);
        sections.push(section);
    }
    sections
}

fn adoc_text(p: &Patterns, text: &str) -> String {
    // 'P' -> P, _n_ -> n, <<ref,label>> -> label, +++ and trailing " +" line breaks removed.
    let text = p.xref_label.replace_all(text, "$1");
    let text = p.xref.replace_all(&text, "$1");
    let text = p.quoted.replace_all(&text, "$1");
    let text = p.emphasis.replace_all(&text, "$1");
    let text = p.index_terms.replace_all(&text, "");
    clean_text(&text.replace(" +\n", "\n"))
}

fn parse_body(p: &Patterns, section: &mut Section, body: &str) {
    let mut usage_done = false;
    for b in p.block.captures_iter(body) {
        let code = b[2].trim().to_string();
        if !usage_done && b.get(1).is_none() {
            usage_done = true;
            for line in code.lines() {
                parse_usage(section, line);
            }
            continue;
        }
        section.examples.push(Example {
            code,
            description: b
                .get(1)
                .map(|t| adoc_text(p, t.as_str()))
                .filter(|t| !t.is_empty()),
        });
    }

    let bullets: Vec<_> = p.bullet.captures_iter(body).collect();
    for (i, b) in bullets.iter().enumerate() {
        let name = b[1].to_string();
        // "** 'Mode 1: RISE' - ..." items under this bullet are its accepted values.
        let start = b.get_match().end();
        let end = bullets
            .get(i + 1)
            .map_or(body.len(), |n| n.get_match().start());
        let modes: Vec<Value> = p
            .mode
            .captures_iter(&body[start..end])
            .map(|m| {
                let mut v = Value::of(ValueType::Enum);
                v.value = Some(m[1].to_string());
                v.name = Some(m[2].trim().to_string()).filter(|n| !n.is_empty());
                v.description = Some(adoc_text(p, &m[3]));
                v
            })
            .collect();
        let description = adoc_text(p, &b[2].split_whitespace().collect::<Vec<_>>().join(" "));
        if name.starts_with('G') || name.starts_with('M') {
            continue; // a list of sub-codes, not parameters
        }
        if !modes.is_empty()
            && let Some(param) = section.parameters.iter_mut().find(|q| q.name == name)
        {
            param.values = Some(modes.clone());
        }
        match section.parameters.iter_mut().find(|q| q.name == name) {
            Some(param) => {
                param.description.get_or_insert(description);
            }
            None if name.len() == 1 => section.parameters.push(Parameter {
                name,
                description: Some(description),
                values: Some(if modes.is_empty() {
                    vec![Value::of(ValueType::Float)]
                } else {
                    modes
                }),
                ..Default::default()
            }),
            None => {}
        }
    }

    // Description: the first plain paragraph that is not a list, block or attribute.
    let cleaned = p.index_line.replace_all(body, "");
    let mut paragraphs = cleaned.split("\n\n").map(str::trim).filter(|para| {
        !para.is_empty()
            && !para.starts_with('*')
            && !para.starts_with('[')
            && !para.starts_with('.')
            && !para.starts_with("----")
            && !para.starts_with('|')
            && !para.starts_with("===")
            && !para.contains("\n----")
    });
    section.description = paragraphs
        .next()
        .map(|para| adoc_text(p, para))
        .filter(|t| !t.is_empty());

    // "It is an error if:" lists (bullets up to the first blank line after them).
    for (pos, _) in body.match_indices("It is an error if") {
        let mut items: Vec<String> = Vec::new();
        for line in body[pos..].lines().skip(1) {
            let trimmed = line.trim();
            if let Some(item) = trimmed.strip_prefix("* ") {
                items.push(item.to_string());
            } else if trimmed.is_empty() {
                if !items.is_empty() {
                    break;
                }
            } else if let Some(last) = items.last_mut() {
                last.push(' ');
                last.push_str(trimmed);
            } else {
                break;
            }
        }
        for item in items {
            let note = format!("Error if {}", adoc_text(p, &item).trim_end_matches('.'));
            if !section.notes.contains(&note) {
                section.notes.push(note);
            }
        }
    }
}

/// "G4 P-", "G1 axes", "G2 axes offsets", "G10 L2 P- <axes R->", "G33.1 X- Y- Z- K- I- $-".
fn parse_usage(section: &mut Section, line: &str) {
    let line = line.split(['(', ';']).next().unwrap_or("");
    // "P- | E-": one of the alternatives is required.
    let words: Vec<&str> = line.split_whitespace().collect();
    for (i, w) in words.iter().enumerate() {
        if *w == "|" && i > 0 && i + 1 < words.len() {
            let a = words[i - 1].trim_matches(['<', '>', '-']).to_string();
            let b = words[i + 1].trim_matches(['<', '>', '-']).to_string();
            section.constraints.push(Constraint {
                rule: ConstraintRule::RequireOne,
                parameters: vec![a.clone(), b.clone()],
                message: None,
            });
            section.constraints.push(Constraint {
                rule: ConstraintRule::MutuallyExclusive,
                parameters: vec![a, b],
                message: None,
            });
        }
    }
    let alternatives: Vec<String> = section
        .constraints
        .iter()
        .flat_map(|c| c.parameters.clone())
        .collect();
    let mut optional_depth = 0usize;
    for raw in line.split_whitespace().skip(1) {
        let opens = raw.matches('<').count();
        let closes = raw.matches('>').count();
        optional_depth += opens;
        let word = raw.trim_matches(['<', '>', '[', ']']);
        let optional = optional_depth > 0
            || raw.starts_with('[')
            || alternatives.iter().any(|a| a == word.trim_end_matches('-'));
        let mut push = |name: &str, kind: ValueType| {
            if section.parameters.iter().any(|p| p.name == name) {
                return;
            }
            if section.fixed.as_ref().is_some_and(|(l, _)| l == name) {
                return;
            }
            section.parameters.push(Parameter {
                name: name.to_string(),
                optional: Some(optional),
                values: Some(vec![Value::of(kind)]),
                ..Default::default()
            });
        };
        match word {
            "axes" => AXES.iter().for_each(|a| {
                if !section.parameters.iter().any(|p| &p.name == a) {
                    section.parameters.push(Parameter {
                        name: a.to_string(),
                        optional: Some(true),
                        values: Some(vec![Value::of(ValueType::Float)]),
                        ..Default::default()
                    });
                }
            }),
            "offsets" => ["I", "J", "K"].iter().for_each(|a| {
                if !section.parameters.iter().any(|p| &p.name == a) {
                    section.parameters.push(Parameter {
                        name: a.to_string(),
                        optional: Some(true),
                        values: Some(vec![Value::of(ValueType::Float)]),
                        ..Default::default()
                    });
                }
            }),
            w if w.len() == 2
                && w.ends_with('-')
                && (w.as_bytes()[0].is_ascii_uppercase() || w.starts_with('$')) =>
            {
                push(&w[..1], ValueType::Float)
            }
            w if w.len() == 1 && w.as_bytes()[0].is_ascii_uppercase() => push(w, ValueType::Flag),
            _ => {}
        }
        optional_depth = optional_depth.saturating_sub(closes);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn titles() {
        let p = Patterns::new().unwrap();
        let title_codes = |t| title_codes(&p, t);
        let (codes, fixed, rest) = title_codes("G10 L2 Set Coordinate System").unwrap();
        assert_eq!(codes, ["G10"]);
        assert_eq!(fixed, Some(("L".into(), "2".into())));
        assert_eq!(rest, "Set Coordinate System");
        assert_eq!(title_codes("M98 and M99").unwrap().0, ["M98", "M99"]);
        assert_eq!(title_codes("G2, G3 Arc Move").unwrap().0, ["G2", "G3"]);
        assert_eq!(
            title_codes("G5.2 G5.3 NURBS Block").unwrap().0,
            ["G5.2", "G5.3"]
        );
        assert!(title_codes("G80-G89 Canned Cycles").is_none());
        assert!(title_codes("Conventions").is_none());
    }
}
