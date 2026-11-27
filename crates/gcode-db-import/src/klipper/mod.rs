//! Klipper: generated from docs/G-Codes.md.
//!
//! The document lists standard G-codes as `- Title: \`SIGNATURE\`` items and
//! extended commands under `### [module]` / `#### NAME` headings, each with one or
//! more signatures in backticks, e.g.
//! `` `SET_FAN_SPEED FAN=config_name SPEED=<speed>`: description ``.

use crate::fetch::{fetch, github_raw};
use crate::util::clean_text;
use gcode_db::model::{Command, CommandKind, CommandsFile, Generated};
use gcode_db::{canonical_code, compare_codes};
use regex::Regex;
use std::collections::BTreeMap;

mod signature;

use signature::{Signature, finish, parse_signature};

const REPO: &str = "Klipper3d/klipper";
const REF: &str = "7558e8c2f6f3f2ca4b5ff1ddd85d2b82f0c3881d";
const FILE: &str = "docs/G-Codes.md";
const SITE: &str = "https://www.klipper3d.org/G-Codes.html";

#[derive(Default)]
struct Section {
    module: Option<String>,
    auto_loaded: bool,
}

pub fn import() -> Result<CommandsFile, Box<dyn std::error::Error>> {
    let text = fetch(&github_raw(REPO, REF, FILE))?;
    let signature_re = Regex::new(
        r"(?ms)^[ \t]*(?:-[ \t]+(?:([^`\n]*?):[ \t]*)?)?`([A-Z][A-Z0-9_]*(?:[ \t\n][^`]*)?)`([^\n]*)",
    )?;

    let mut commands: BTreeMap<String, (Command, Vec<Signature>)> = BTreeMap::new();
    let mut section = Section::default();
    let mut current_heading: Option<String>;

    // Walk the document by blocks between headings.
    let heading_re = Regex::new(r"(?m)^(#{2,4}) (.+)$")?;
    let gcode_re = Regex::new(r"^[GMT]\d+(\.\d+)?$")?;
    let more_re = Regex::new(r"^(?:,|or\b|OR\b)\s*`([^`]+)`")?;
    let code_in_title_re = Regex::new(r"^[GM]\d+$")?;
    let mut positions: Vec<(usize, usize, String, usize)> = heading_re
        .captures_iter(&text)
        .map(|c| {
            let m = c.get_match();
            (m.start(), m.end(), c[2].trim().to_string(), c[1].len())
        })
        .collect();
    positions.push((text.len(), text.len(), String::new(), 0));

    for window in positions.windows(2) {
        let (_, body_start, heading, level) = &window[0];
        let body = &text[*body_start..window[1].0];
        match level {
            2 => {
                section = Section::default();
                current_heading = None;
                if heading == "G-Code commands" {
                    section.module = None;
                }
            }
            3 if !heading.starts_with('[') => {
                // "### LOAD_CELL_TEST_TAP": a command heading at module level.
                current_heading = Some(heading.replace('`', ""));
            }
            3 => {
                let module = heading
                    .trim_start_matches('[')
                    .trim_end_matches(']')
                    .to_string();
                section = Section {
                    auto_loaded: body.contains("automatically loaded")
                        && !body.contains("automatically loaded if"),
                    module: Some(module),
                };
                current_heading = None;
            }
            _ => current_heading = Some(heading.replace('`', "")),
        }

        for caps in signature_re.captures_iter(body) {
            let title = caps.get(1).map(|m| clean_text(m.as_str()));
            let signature = caps[2].replace('\n', " ");
            let rest = caps[3].trim_start();
            let code_word = signature
                .split_whitespace()
                .next()
                .unwrap_or_default()
                .to_string();
            let is_heading_command = current_heading
                .as_ref()
                .is_some_and(|h| h.split_whitespace().any(|w| w == code_word));
            // Only real signatures: the command of the #### section, or a list item / line
            // followed by ':' / end of line / "or" - not a mention in prose.
            if !is_heading_command
                && !(rest.is_empty()
                    || rest.starts_with(':')
                    || rest.starts_with(',')
                    || rest.starts_with("or")
                    || rest.starts_with("OR"))
            {
                continue;
            }
            let is_gcode = gcode_re.is_match(&code_word);
            let is_extended = !is_gcode
                && (code_word.contains('_') || code_word.len() >= 3)
                && code_word
                    .chars()
                    .all(|c| c.is_ascii_uppercase() || c.is_ascii_digit() || c == '_');
            if !is_gcode && !is_extended {
                continue;
            }
            // In a #### section only signatures of that command count (list items
            // there describe parameters, not commands).
            // Sub-commands of a tool (MANUAL_PROBE: ACCEPT, TESTZ, ABORT) say "This command".
            let is_sub_command = rest
                .trim_start_matches(':')
                .trim_start()
                .starts_with("This command");
            if current_heading.is_some() && !is_heading_command && !is_sub_command {
                continue;
            }

            let description = description_after(body, caps.get_match().end(), rest);
            let mut codes = vec![canonical_code(&code_word)];
            let mut extra_signatures = Vec::new();
            let mut tail = rest;
            while let Some(m) = more_re.captures(tail) {
                extra_signatures.push(m[1].to_string());
                tail = tail[m.get_match().end()..].trim_start();
            }
            // "Move (G0 or G1): `G1 ...`" documents G0 as well.
            if let Some(title) = &title
                && let Some(inner) = title
                    .split_once('(')
                    .and_then(|(_, r)| r.split_once(')'))
                    .map(|(i, _)| i)
            {
                for word in inner.split(|c: char| !c.is_ascii_alphanumeric()) {
                    if code_in_title_re.is_match(word) {
                        let code = canonical_code(word);
                        if !codes.contains(&code) {
                            codes.push(code);
                        }
                    }
                }
            }

            let mut occurrences: Vec<(String, String)> =
                codes.into_iter().map(|c| (c, signature.clone())).collect();
            for extra in extra_signatures {
                let word = extra.split_whitespace().next().unwrap_or_default();
                occurrences.push((canonical_code(word), extra.clone()));
            }

            for (code, signature) in occurrences {
                let sig = parse_signature(&code, &signature, description.clone(), is_extended);
                let entry = commands.entry(code.clone()).or_insert_with(|| {
                    let url = match (&current_heading, &section.module) {
                        (Some(h), _) if h.split_whitespace().any(|w| canonical_code(w) == code) => {
                            format!("{SITE}#{}", anchor(h))
                        }
                        (_, Some(m)) => format!("{SITE}#{}", anchor(m)),
                        _ => format!("{SITE}#g-code-commands"),
                    };
                    let command = Command {
                        code: code.clone(),
                        kind: if is_extended {
                            CommandKind::Extended
                        } else {
                            CommandKind::Gcode
                        },
                        title: title
                            .clone()
                            .map(|t| t.split(" (").next().unwrap_or(&t).to_string()),
                        group: Some(section.module.clone().unwrap_or_else(|| "standard".into())),
                        requires: section
                            .module
                            .as_ref()
                            .filter(|_| !section.auto_loaded)
                            .map(|m| vec![format!("[{m}]")]),
                        url: Some(url),
                        ..Default::default()
                    };
                    (command, Vec::new())
                });
                entry.1.push(sig);
            }
        }
    }

    let mut result: Vec<Command> = commands
        .into_values()
        .map(|(command, sigs)| finish(command, sigs))
        .collect();
    result.sort_by(|a, b| compare_codes(&a.code, &b.code));
    Ok(CommandsFile {
        generated: Some(Generated {
            by: "gcode-db-import klipper".into(),
            from: format!("https://github.com/{REPO}/blob/{REF}/{FILE}"),
            r#ref: Some(REF.into()),
        }),
        commands: result,
    })
}

fn anchor(heading: &str) -> String {
    heading
        .trim_start_matches('[')
        .trim_end_matches(']')
        .to_lowercase()
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == '_' || *c == '-' || *c == ' ')
        .collect::<String>()
        .replace(' ', "-")
}

/// Text after the signature up to the next blank line or list item.
fn description_after(body: &str, end: usize, rest_of_line: &str) -> String {
    let mut lines = vec![
        rest_of_line
            .trim_start_matches([':', ','])
            .trim()
            .to_string(),
    ];
    for line in body[end..].lines().skip(1) {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with("- ") || trimmed.starts_with('`') {
            break;
        }
        lines.push(trimmed.to_string());
    }
    clean_text(&lines.join(" "))
}
