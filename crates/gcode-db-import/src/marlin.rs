//! Marlin: generated from the YAML frontmatter of MarlinDocumentation/docs/gcode/*.md.

use crate::fetch::{fetch, github_raw, github_tree};
use crate::util::{clean_text, parse_range};
use crate::yaml::Node;
use gcode_db::model::{
    Argument, ArgumentKind, Command, CommandsFile, Example, Generated, Parameter, Value, ValueType,
    Variant,
};
use gcode_db::{canonical_code, compare_codes};
use std::collections::BTreeMap;

const REPO: &str = "MarlinFirmware/MarlinDocumentation";
const REF: &str = "1b0018a4b7e5b44f45441b39b91e072534a77dc3";
const DIR: &str = "docs/gcode/";
const SITE: &str = "https://marlinfw.org/docs/gcode/";

/// One documentation page, already converted.
struct Page {
    stem: String,
    codes: Vec<String>,
    title: Option<String>,
    description: Option<String>,
    group: Option<String>,
    since: Option<String>,
    requires: Option<Vec<String>>,
    experimental: Option<bool>,
    deprecated: Option<String>,
    related: Option<Vec<String>>,
    notes: Option<Vec<String>>,
    parameters: Vec<Parameter>,
    argument: Option<Argument>,
    examples: Option<Vec<Example>>,
    url: String,
}

pub fn import() -> Result<CommandsFile, Box<dyn std::error::Error>> {
    let mut files: Vec<String> = github_tree(REPO, REF)?
        .into_iter()
        .filter(|p| p.starts_with(DIR) && p.ends_with(".md") && !p.ends_with("/index.md"))
        .collect();
    files.sort();

    let mut pages = Vec::new();
    for file in &files {
        let text = fetch(&github_raw(REPO, REF, file))?;
        let Some(frontmatter) = frontmatter(&text) else {
            eprintln!("marlin: {file}: no frontmatter, skipped");
            continue;
        };
        let node = Node::parse(frontmatter).map_err(|e| format!("{file}: {e}"))?;
        let stem = file
            .trim_start_matches(DIR)
            .trim_end_matches(".md")
            .to_string();
        pages.push(convert_page(stem, &node));
    }

    // Group pages by code: a code documented on several pages has variants
    // (e.g. G29 for each bed leveling method).
    let mut by_code: BTreeMap<String, Vec<&Page>> = BTreeMap::new();
    for page in &pages {
        for code in &page.codes {
            by_code.entry(code.clone()).or_default().push(page);
        }
    }

    let mut commands: Vec<Command> = by_code
        .into_iter()
        .map(|(code, pages)| {
            if pages.len() == 1 {
                single(code, pages[0])
            } else {
                with_variants(code, &pages)
            }
        })
        .collect();
    commands.sort_by(|a, b| compare_codes(&a.code, &b.code));

    Ok(CommandsFile {
        generated: Some(Generated {
            by: "gcode-db-import marlin".into(),
            from: format!("https://github.com/{REPO}/tree/{REF}/{DIR}"),
            r#ref: Some(REF.into()),
        }),
        commands,
    })
}

fn frontmatter(text: &str) -> Option<&str> {
    let text = text.strip_prefix("---")?.trim_start_matches(['\r', '\n']);
    let end = text.find("\n---")?;
    Some(&text[..end])
}

fn single(code: String, page: &Page) -> Command {
    Command {
        code,
        title: page.title.clone(),
        description: page.description.clone(),
        group: page.group.clone(),
        since: page.since.clone(),
        requires: page.requires.clone(),
        experimental: page.experimental,
        deprecated: page.deprecated.clone(),
        parameters: page.parameters.clone(),
        argument: page.argument.clone(),
        related: page.related.clone(),
        examples: page.examples.clone(),
        notes: page.notes.clone(),
        url: Some(page.url.clone()),
        ..Default::default()
    }
}

fn with_variants(code: String, pages: &[&Page]) -> Command {
    // Shared title: the part before " (" of the first page, e.g. "Bed Leveling (Unified)" -> "Bed Leveling".
    let title = pages[0]
        .title
        .as_deref()
        .map(|t| t.split(" (").next().unwrap_or(t).to_string());
    Command {
        code,
        title,
        group: pages[0].group.clone(),
        variants: Some(
            pages
                .iter()
                .map(|page| Variant {
                    id: page.stem.clone(),
                    title: page.title.clone(),
                    description: page.description.clone(),
                    since: page.since.clone(),
                    requires: page.requires.clone(),
                    parameters: page.parameters.clone(),
                    constraints: Vec::new(),
                    examples: page.examples.clone().unwrap_or_default(),
                    notes: page.notes.clone().unwrap_or_default(),
                    url: Some(page.url.clone()),
                })
                .collect(),
        ),
        notes: Some(vec!["The variant used depends on the firmware build options (see each variant's `requires`).".into()]),
        ..Default::default()
    }
}

fn non_empty<T>(items: Vec<T>) -> Option<Vec<T>> {
    (!items.is_empty()).then_some(items)
}

fn convert_page(stem: String, node: &Node) -> Page {
    let codes = node.get("codes").map(Node::string_list).unwrap_or_default();
    let title = node
        .get("short_title")
        .and_then(Node::scalar_text)
        .or_else(|| {
            node.get("title").and_then(Node::scalar_text).map(|t| {
                t.split_once(": ")
                    .map_or(t.clone(), |(_, rest)| rest.to_string())
            })
        });

    let mut parameters: Vec<Parameter> = Vec::new();
    let mut argument = None;
    for param in node.get("parameters").map(Node::as_seq).unwrap_or_default() {
        convert_parameter(param, &mut parameters, &mut argument);
    }

    let examples = ["examples", "example"]
        .iter()
        .filter_map(|key| node.get(key))
        .flat_map(Node::as_seq)
        .filter_map(|ex| {
            let code = ex.get("code").and_then(Node::scalar_text)?;
            let description = [ex.get("pre"), ex.get("post")]
                .into_iter()
                .flatten()
                .filter_map(Node::scalar_text)
                .map(|t| clean_text(&t))
                .collect::<Vec<_>>()
                .join(" ");
            Some(Example {
                code: code.trim_end().to_string(),
                description: (!description.is_empty()).then_some(description),
            })
        })
        .collect();

    let notes = node
        .get("notes")
        .map(Node::string_list)
        .unwrap_or_default()
        .into_iter()
        .map(|n| clean_text(&n))
        .collect();

    Page {
        url: format!("{SITE}{stem}.html"),
        stem,
        codes: codes.iter().map(|c| canonical_code(c)).collect(),
        title,
        description: node
            .get("brief")
            .and_then(Node::scalar_text)
            .map(|t| clean_text(&t)),
        group: node.get("group").and_then(Node::scalar_text),
        since: node.get("since").and_then(Node::scalar_text),
        requires: node.get("requires").map(requires_list).and_then(non_empty),
        experimental: node
            .get("experimental")
            .and_then(Node::as_bool)
            .filter(|&b| b),
        deprecated: node.get("deprecated").and_then(|d| match d {
            Node::Bool(true) => Some("deprecated".to_string()),
            Node::Bool(false) => None,
            other => other.scalar_text(),
        }),
        related: node
            .get("related")
            .map(|r| r.string_list().iter().map(|c| canonical_code(c)).collect())
            .and_then(non_empty),
        notes: non_empty(notes),
        parameters,
        argument,
        examples: non_empty(examples),
    }
}

/// `requires` is a string ("A", "A, B") or a list.
fn requires_list(node: &Node) -> Vec<String> {
    node.string_list()
        .iter()
        .flat_map(|s| s.split(','))
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .collect()
}

fn convert_parameter(
    param: &Node,
    parameters: &mut Vec<Parameter>,
    argument: &mut Option<Argument>,
) {
    let Some(tag) = param.get("tag").and_then(Node::scalar_text) else {
        return;
    };
    let optional = param.get("optional").and_then(Node::as_bool);
    let description = param
        .get("description")
        .and_then(Node::scalar_text)
        .map(|t| clean_text(&t));

    let mut values: Vec<Value> = param
        .get("values")
        .map(Node::as_seq)
        .unwrap_or_default()
        .iter()
        .map(convert_value)
        .collect();
    if values.is_empty()
        && let Some(kind) = param.get("type").and_then(Node::scalar_text)
    {
        values.push(Value::of(value_type(&kind)));
    }

    let bytes = tag.as_bytes();
    if bytes.len() == 1 && bytes[0].is_ascii_alphabetic() {
        // A normal parameter letter.
        parameters.push(Parameter {
            name: tag.to_ascii_uppercase(),
            optional,
            description,
            values: non_empty(values),
            since: param.get("since").and_then(Node::scalar_text),
            until: param.get("until").and_then(Node::scalar_text),
            requires: param.get("requires").map(requires_list).and_then(non_empty),
            ..Default::default()
        });
    } else if bytes.len() > 1
        && bytes[0].is_ascii_uppercase()
        && tag[1..].bytes().all(|b| b.is_ascii_digit())
    {
        // "A1" / "E1": the letter with a fixed value.
        let letter = tag[..1].to_string();
        let mut value = Value::of(ValueType::Enum);
        value.value = Some(tag[1..].to_string());
        match parameters.iter_mut().find(|p| p.name == letter) {
            Some(existing) => existing.values.get_or_insert_with(Vec::new).push(value),
            None => parameters.push(Parameter {
                name: letter,
                optional,
                description,
                values: Some(vec![value]),
                ..Default::default()
            }),
        }
    } else {
        // A word such as "string" or "filename": the free-text argument.
        let lower = tag.to_ascii_lowercase();
        let kind = if lower.contains("file") || lower.contains("path") {
            ArgumentKind::Path
        } else {
            ArgumentKind::Text
        };
        *argument = Some(Argument {
            kind,
            name: Some(tag),
            description,
            optional,
            delimiters: None,
        });
    }
}

fn value_type(kind: &str) -> ValueType {
    match kind {
        "float" | "mm" | "offset" | "linear" => ValueType::Float,
        "int" | "long" => ValueType::Int,
        "bool" => ValueType::Bool,
        "flag" => ValueType::Flag,
        "string" => ValueType::String,
        "char" => ValueType::Char,
        "hex" => ValueType::Hex,
        _ => ValueType::Any,
    }
}

fn convert_value(node: &Node) -> Value {
    let tag = node.get("tag");
    let kind = node.get("type").and_then(Node::scalar_text);
    let mut value = match (&kind, tag) {
        (Some(kind), _) => Value::of(value_type(kind)),
        // Untyped value with a literal tag: one of the accepted values.
        (None, Some(Node::Int(_) | Node::Float(_) | Node::Bool(_))) => {
            let mut v = Value::of(ValueType::Enum);
            v.value = tag.and_then(Node::scalar_text);
            v
        }
        (None, Some(Node::Str(s)))
            if s.bytes().all(|b| b.is_ascii_digit() || b == b'-') && !s.is_empty() =>
        {
            let mut v = Value::of(ValueType::Enum);
            v.value = Some(s.clone());
            v
        }
        _ => Value::of(ValueType::Any),
    };
    if value.kind != ValueType::Enum {
        value.name = tag.and_then(Node::scalar_text);
    }
    if kind.as_deref() == Some("mm") {
        value.unit = Some("mm".into());
    }
    if let Some(unit) = node.get("unit").and_then(Node::scalar_text) {
        value.unit = Some(unit);
    }
    value.description = node
        .get("description")
        .and_then(Node::scalar_text)
        .map(|t| clean_text(&t));
    value.default = node.get("default").and_then(Node::scalar_text);
    value.since = node.get("since").and_then(Node::scalar_text);
    if let Some((min, max)) = node
        .get("range")
        .and_then(Node::scalar_text)
        .and_then(|r| parse_range(&r))
    {
        value.min = Some(min);
        value.max = Some(max);
    } else if kind.as_deref() == Some("linear")
        && let Some((min, max)) = value.name.as_deref().and_then(parse_range)
    {
        // Marlin writes ranges such as "1-30" in the tag of linear values.
        value.min = Some(min);
        value.max = Some(max);
        value.name = None;
    }
    value
}
