//! Klipper command signatures (`NAME PARAM=<value> [OPTIONAL=<value>]`) and how the
//! signatures of one command are merged into its parameters.

use gcode_db::model::{Argument, ArgumentKind, Command, Parameter, Value, ValueType};
use std::collections::BTreeMap;

/// A parameter as seen in one signature.
#[derive(Clone)]
pub(super) struct SigParam {
    pub(super) name: String,
    pub(super) optional: bool,
    pub(super) values: Vec<Value>,
}

/// One signature occurrence.
pub(super) struct Signature {
    pub(super) code: String,
    pub(super) params: Vec<SigParam>,
    pub(super) argument: Option<String>,
    pub(super) accepts_extra: bool,
    pub(super) description: String,
}

fn value_for_placeholder(placeholder: &str) -> Value {
    let name = placeholder.trim_matches(['<', '>']).to_ascii_lowercase();
    let has = |words: &[&str]| words.iter().any(|w| name.contains(w));
    let kind = if has(&[
        "name", "msg", "message", "text", "template", "gcode", "prefix", "file", "variable",
        "macro", "object", "type", "chip", "config", "sensor", "state", "id", "pin", "carriage",
        "stepper", "heater", "fan", "led", "servo", "profile", "command", "key", "axis",
    ]) {
        ValueType::String
    } else if has(&[
        "index", "count", "samples", "retries", "number", "cycles", "points", "steps", "bits",
        "reg",
    ]) {
        ValueType::Int
    } else if has(&[
        "pos",
        "speed",
        "value",
        "percent",
        "temperature",
        "temp",
        "millisecond",
        "second",
        "angle",
        "distance",
        "accel",
        "velocity",
        "factor",
        "offset",
        "height",
        "mm",
        "ratio",
        "time",
        "freq",
        "power",
        "amount",
        "length",
        "adjust",
        "rate",
        "delay",
        "duration",
        "radius",
        "x",
        "y",
        "z",
        "min",
        "max",
        "target",
        "red",
        "green",
        "blue",
        "white",
        "advance",
        "shift",
    ]) {
        ValueType::Float
    } else {
        ValueType::Any
    };
    let mut value = Value::of(kind);
    value.name = Some(name);
    value
}

/// Values of `KEY=<v>`, `KEY=literal`, `KEY=[a|b]` or `KEY=a|b`.
fn parse_values(raw: &str) -> Vec<Value> {
    let raw = raw.trim_matches(['[', ']']);
    if raw.starts_with('<') {
        return vec![value_for_placeholder(raw)];
    }
    raw.split('|')
        .filter(|v| !v.is_empty())
        .map(|literal| {
            // "<v>", or a lowercase placeholder written without brackets ("config_name").
            let lowercase_placeholder = literal.chars().all(|c| c.is_ascii_lowercase() || c == '_')
                && (literal.contains("name") || literal.contains("config"));
            if literal.starts_with('<') || lowercase_placeholder {
                value_for_placeholder(literal)
            } else {
                let mut value = Value::of(ValueType::Enum);
                value.value = Some(literal.to_string());
                value
            }
        })
        .collect()
}

pub(super) fn parse_signature(
    code: &str,
    signature: &str,
    description: String,
    extended: bool,
) -> Signature {
    let mut sig = Signature {
        code: code.to_string(),
        params: Vec::new(),
        argument: None,
        accepts_extra: false,
        description,
    };
    let args = signature
        .split_once(char::is_whitespace)
        .map(|(_, a)| a)
        .unwrap_or("");

    // Scan words, tracking optional-group depth. A '[' right after '=' starts a
    // value list ("[0|1]"), not an optional group.
    let chars: Vec<char> = args.chars().collect();
    let mut i = 0;
    let mut depth = 0usize;
    while i < chars.len() {
        match chars[i] {
            '[' => {
                depth += 1;
                i += 1;
            }
            ']' => {
                depth = depth.saturating_sub(1);
                i += 1;
            }
            c if c.is_whitespace() => i += 1,
            _ => {
                let start = i;
                while i < chars.len() && !chars[i].is_whitespace() && chars[i] != ']' {
                    if chars[i] == '=' && chars.get(i + 1) == Some(&'[') {
                        // Skip the value list.
                        while i < chars.len() && chars[i] != ']' {
                            i += 1;
                        }
                    }
                    if chars[i] == '<' {
                        while i < chars.len() && chars[i] != '>' {
                            i += 1;
                        }
                    }
                    i += 1;
                }
                let word: String = chars[start..i.min(chars.len())].iter().collect();
                add_word(&mut sig, &word, depth > 0, extended);
            }
        }
    }
    sig
}

fn add_word(sig: &mut Signature, word: &str, optional: bool, extended: bool) {
    if word.is_empty() || word == "..." || word.eq_ignore_ascii_case("or") {
        return;
    }
    if let Some((key, value)) = word.split_once('=') {
        if key.starts_with('<') {
            sig.accepts_extra = true;
            return;
        }
        let name = key.to_ascii_uppercase();
        if name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') {
            sig.params.push(SigParam {
                name,
                optional,
                values: parse_values(value),
            });
        }
        return;
    }
    if !extended {
        // Traditional: X<pos>, X, S<temperature>; a bare <message> is the text argument.
        let mut chars = word.chars();
        if let Some(letter) = chars.next()
            && letter.is_ascii_uppercase()
        {
            let rest = chars.as_str();
            if rest.is_empty() {
                sig.params.push(SigParam {
                    name: letter.to_string(),
                    optional,
                    values: vec![Value::of(ValueType::Flag)],
                });
                return;
            }
            if rest.starts_with('<') {
                sig.params.push(SigParam {
                    name: letter.to_string(),
                    optional,
                    values: vec![value_for_placeholder(rest)],
                });
                return;
            }
        }
        if word.starts_with('<') {
            sig.argument = Some(word.trim_matches(['<', '>']).to_string());
        }
    }
}

/// Combines all signatures of a command.
pub(super) fn finish(mut command: Command, sigs: Vec<Signature>) -> Command {
    let mut order: Vec<String> = Vec::new();
    let mut params: BTreeMap<String, Parameter> = BTreeMap::new();
    let mut required_in: BTreeMap<String, usize> = BTreeMap::new();
    let mut descriptions = Vec::new();
    let mut accepts_extra = false;

    for sig in &sigs {
        debug_assert_eq!(sig.code, command.code);
        accepts_extra |= sig.accepts_extra;
        if !sig.description.is_empty() && !descriptions.contains(&sig.description) {
            descriptions.push(sig.description.clone());
        }
        if let Some(argument) = &sig.argument {
            command.argument = Some(Argument {
                kind: ArgumentKind::Text,
                name: Some(argument.clone()),
                description: None,
                optional: Some(true),
                delimiters: None,
            });
        }
        for p in &sig.params {
            if !p.optional {
                *required_in.entry(p.name.clone()).or_default() += 1;
            }
            let entry = params.entry(p.name.clone()).or_insert_with(|| {
                order.push(p.name.clone());
                Parameter {
                    name: p.name.clone(),
                    values: Some(Vec::new()),
                    ..Default::default()
                }
            });
            let values = entry.values.get_or_insert_with(Vec::new);
            for v in &p.values {
                if !values.contains(v) {
                    values.push(v.clone());
                }
            }
        }
    }
    command.parameters = order
        .into_iter()
        .filter_map(|name| {
            let mut p = params.remove(&name)?;
            // Required only if every signature requires it.
            p.optional = Some(required_in.get(&name).copied().unwrap_or(0) < sigs.len());
            if p.values.as_ref().is_some_and(Vec::is_empty) {
                p.values = None;
            }
            Some(p)
        })
        .collect();
    if !descriptions.is_empty() {
        command.description = Some(descriptions.join("\n\n"));
    }
    if accepts_extra {
        command.notes = Some(vec!["Accepts additional parameters defined by the configuration (e.g. probe or mesh parameters).".into()]);
    }
    if command.title.is_none() {
        command.title = Some(command.code.clone());
    }
    command
}
