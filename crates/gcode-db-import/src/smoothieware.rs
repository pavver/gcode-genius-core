//! Smoothieware: generated from the "Supported G Codes" table on smoothieware.org.
//!
//! Each row is `code | description | example`. Parameters come from `S<temp>`
//! placeholders in the description and from the letters used in the example.
//! Commands with their own page (the "→" link) also get the page's parameter table.

use crate::fetch::fetch;
use crate::util::{clean_text, patterns};
use gcode_db::model::{
    Argument, ArgumentKind, Command, CommandsFile, Example, Generated, Parameter, Value, ValueType,
};
use gcode_db::{canonical_code, compare_codes};
use std::collections::BTreeMap;

const SITE: &str = "https://smoothieware.org/";
const URL: &str = "https://smoothieware.org/supported-g-codes";

patterns!(Patterns {
    row = r"(?s)<tr[^>]*>(.*?)</tr>",
    cell = r"(?s)<t[dh][^>]*>(.*?)</t[dh]>",
    table = r"(?s)<table[^>]*>(.*?)</table>",
    gcode_tag = r"</?gcode>",
    versioned = r"(?s)<versioned>\s*<v1>(.*?)</v1>\s*<v2>(.*?)</v2>\s*</versioned>",
    link = r#"<a href="([a-z0-9-]+)(?:#[^"]*)?">→</a>"#,
    code = r"^[GM]\d+(\.\d+)?$",
    closing_tag = r"</[a-z][a-z _-]*>",
    placeholder_param = r"\s*\b[A-Z]<[^>]+>",
    placeholder = r"\b([A-Z])<([^>]+)>",
    example_word = r"^([A-Z])(-?\d*\.?\d*)$",
});

/// Commands whose example shows a file name or message instead of parameters.
const TEXT_COMMANDS: &[&str] = &["M23", "M28", "M30", "M32", "M117"];

pub fn import() -> Result<CommandsFile, Box<dyn std::error::Error>> {
    let p = Patterns::new()?;
    let html = fetch(URL)?;
    let html = p.gcode_tag.replace_all(&html, "");
    // <versioned><v1>A</v1><v2>B</v2></versioned>: keep both, mark V2-only commands.
    let html = p.versioned.replace_all(&html, |c: &regex::Captures| {
        if c[1].contains("Not available") {
            format!("[V2 only] {}", &c[2])
        } else {
            format!("V1: {} V2: {}", &c[1], &c[2])
        }
    });
    let mut commands: BTreeMap<String, Command> = BTreeMap::new();
    let mut pages: BTreeMap<String, String> = BTreeMap::new();
    for row in p.row.captures_iter(&html) {
        let raw_cells: Vec<&str> = p
            .cell
            .captures_iter(&row[1])
            .filter_map(|c| c.get(1).map(|m| m.as_str()))
            .collect();
        let link = raw_cells
            .first()
            .and_then(|c| p.link.captures(c))
            .map(|c| c[1].to_string());
        let cells: Vec<String> = raw_cells
            .iter()
            .map(|c| clean_text(c).trim_end_matches('→').trim().to_string())
            .collect();
        if cells.len() < 2 {
            continue;
        }
        let (code_cell, description) = (&cells[0], &cells[1]);
        let example = cells.get(2).filter(|e| !e.is_empty()).cloned();
        for code in expand_codes(&p, code_cell) {
            let command = commands.entry(code.clone()).or_insert_with(|| Command {
                code: code.clone(),
                url: Some(URL.into()),
                ..Default::default()
            });
            fill(&p, command, code_cell, description, example.as_deref());
            if let Some(link) = &link {
                pages.insert(code, link.clone());
            }
        }
    }

    for (code, page) in pages {
        let page_url = format!("{SITE}{page}");
        let page_html = fetch(&page_url)?;
        if let Some(command) = commands.get_mut(&code) {
            command.url = Some(page_url);
            apply_parameter_table(&p, command, &page_html);
        }
    }

    let mut result: Vec<Command> = commands.into_values().collect();
    result.sort_by(|a, b| compare_codes(&a.code, &b.code));
    Ok(CommandsFile {
        generated: Some(Generated {
            by: "gcode-db-import smoothieware".into(),
            from: URL.into(),
            r#ref: None,
        }),
        commands: result,
    })
}

/// The first table whose header starts with "Parameter": `letter | usage | example`.
fn apply_parameter_table(p: &Patterns, command: &mut Command, html: &str) {
    let html = p.gcode_tag.replace_all(html, "");
    for table in p.table.captures_iter(&html) {
        let rows: Vec<Vec<String>> = p
            .row
            .captures_iter(&table[1])
            .map(|r| {
                p.cell
                    .captures_iter(&r[1])
                    .map(|c| clean_text(&c[1]))
                    .collect()
            })
            .collect();
        if !rows
            .first()
            .is_some_and(|h| h.first().is_some_and(|c| c.starts_with("Parameter")))
        {
            continue;
        }
        for row in rows.iter().skip(1) {
            let (Some(name), Some(usage)) = (row.first(), row.get(1)) else {
                continue;
            };
            if !(name.len() == 1 && name.chars().all(|c| c.is_ascii_uppercase())) {
                continue;
            }
            match command.parameters.iter_mut().find(|q| &q.name == name) {
                Some(param) => param.description = Some(usage.clone()),
                None => command.parameters.push(Parameter {
                    name: name.clone(),
                    description: Some(usage.clone()),
                    values: Some(vec![Value::of(ValueType::Float)]),
                    ..Default::default()
                }),
            }
        }
        return;
    }
}

/// "G0" -> [G0]; "G10 L2 G10 L20" -> [G10]; "G53-G59.3" -> [G53..G59.3]; "M910.x" -> [M910].
fn expand_codes(p: &Patterns, cell: &str) -> Vec<String> {
    let cell = cell.trim();
    if cell == "G53-G59.3" {
        return [
            "G53", "G54", "G55", "G56", "G57", "G58", "G59", "G59.1", "G59.2", "G59.3",
        ]
        .map(String::from)
        .to_vec();
    }
    let first = cell.split_whitespace().next().unwrap_or("");
    let first = first.trim_end_matches(".x");
    if p.code.is_match(first) {
        vec![canonical_code(first)]
    } else {
        Vec::new()
    }
}

fn placeholder_value(name: &str) -> Value {
    let lower = name.to_lowercase();
    let mut value = Value::of(
        if lower.contains("index") || lower.contains("number") || lower.contains("count") {
            ValueType::Int
        } else {
            ValueType::Float
        },
    );
    value.name = Some(name.to_string());
    if lower.contains("millisecond") {
        value.unit = Some("ms".into());
    } else if lower.contains("second") {
        value.unit = Some("s".into());
    }
    value
}

fn fill(
    p: &Patterns,
    command: &mut Command,
    code_cell: &str,
    description: &str,
    example: Option<&str>,
) {
    // The site's HTML renderer closes "<seconds>" placeholders as tags: drop the closers.
    let description = &p.closing_tag.replace_all(description, "").to_string();
    let description = match description.strip_prefix("[V2 only] ") {
        Some(rest) => {
            command.since = Some("v2".into());
            rest
        }
        None => description,
    };
    let plain_title = p.placeholder_param.replace_all(description, "");
    let title = plain_title.replace(" - ", ":");
    let title = title
        .split([':', '.', ','])
        .next()
        .unwrap_or(description)
        .trim()
        .to_string();
    if command.title.is_none() && !title.is_empty() && title.len() < 80 {
        command.title = Some(title);
    }
    let text = if code_cell.contains(' ') {
        format!("{code_cell}: {description}")
    } else {
        description.to_string()
    };
    command.description = Some(match command.description.take() {
        Some(previous) => format!("{previous}\n\n{text}"),
        None => text,
    });

    let mut add = |name: String, value: Value| {
        match command.parameters.iter_mut().find(|q| q.name == name) {
            Some(existing) => {
                let values = existing.values.get_or_insert_with(Vec::new);
                // A named placeholder replaces the generic value seen in an example;
                // an example adds nothing to a parameter that already has a value.
                if value.name.is_some() {
                    values.retain(|v| v.name.is_some());
                    if !values.contains(&value) {
                        values.push(value);
                    }
                } else if values.is_empty() {
                    values.push(value);
                }
            }
            None => command.parameters.push(Parameter {
                name,
                values: Some(vec![value]),
                ..Default::default()
            }),
        }
    };

    // "S<temperature>", "P<milliseconds>".
    for c in p.placeholder.captures_iter(description) {
        add(c[1].to_string(), placeholder_value(&c[2]));
    }

    let Some(example) = example else { return };
    command.examples.get_or_insert_with(Vec::new).push(Example {
        code: example.to_string(),
        description: None,
    });
    if TEXT_COMMANDS.contains(&command.code.as_str()) {
        command.argument = Some(Argument {
            kind: if command.code == "M117" {
                ArgumentKind::Text
            } else {
                ArgumentKind::Path
            },
            name: Some(
                if command.code == "M117" {
                    "message"
                } else {
                    "filename"
                }
                .into(),
            ),
            description: None,
            optional: Some(command.code == "M117"),
            delimiters: None,
        });
        return;
    }
    // Letters used in the example (after the command word).
    let words = example.split_whitespace().skip(1);
    for word in words {
        if let Some(c) = p.example_word.captures(word) {
            let kind = if c[2].is_empty() {
                ValueType::Flag
            } else {
                ValueType::Float
            };
            add(c[1].to_string(), Value::of(kind));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn codes() {
        let p = Patterns::new().unwrap();
        let expand_codes = |cell| expand_codes(&p, cell);
        assert_eq!(expand_codes("G10 L2 G10 L20"), ["G10"]);
        assert_eq!(expand_codes("G53-G59.3").len(), 10);
        assert_eq!(expand_codes("M910.x"), ["M910"]);
        assert!(expand_codes("M-Code").is_empty());
    }
}
