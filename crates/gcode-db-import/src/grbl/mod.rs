//! grbl 1.1: G-code commands curated from grbl/gcode.c (grbl has no per-command
//! documentation; the parser's `switch` is the specification), `$` system commands
//! from doc/markdown/commands.md, and error/alarm/setting codes from doc/csv/*.csv.
//!
//! The curated table is checked against gcode.c on every run: a code that the
//! parser does not handle makes the import fail.

use crate::fetch::{fetch, github_raw};
use crate::util::clean_text;
use gcode_db::compare_codes;
use gcode_db::layer::ErrorCode;
use gcode_db::model::{
    CodesFile, Command, CommandKind, CommandsFile, Constraint, ConstraintRule, Generated,
    Parameter, Setting, Value, ValueType,
};
use regex::Regex;

const REPO: &str = "gnea/grbl";
const REF: &str = "bfb67f0c7963fe3ce4aaf8a97f9009ea5a8db36e";

mod table;

use table::{COMMANDS, Row};

pub fn import() -> Result<CommandsFile, Box<dyn std::error::Error>> {
    let source = fetch(&github_raw(REPO, REF, "grbl/gcode.c"))?;
    check_against_source(&source)?;

    let mut commands: Vec<Command> = COMMANDS.iter().map(command_from_row).collect();
    mark_unsupported(&mut commands)?;
    commands.extend(system_commands()?);
    commands.sort_by(|a, b| compare_codes(&a.code, &b.code));

    crate::write_codes("grbl", &codes()?)?;
    Ok(CommandsFile {
        generated: Some(generated("grbl/gcode.c, doc/markdown/commands.md")),
        commands,
    })
}

/// gcode.c is the complete list of what grbl accepts: every command or parameter
/// inherited from the parent layer and not handled there is marked `unsupported`.
fn mark_unsupported(commands: &mut Vec<Command>) -> Result<(), Box<dyn std::error::Error>> {
    let db = gcode_db::Database::from_dir(crate::data_dir())?;
    let parent = db
        .layer("grbl")
        .and_then(|l| l.layer.extends.clone())
        .unwrap_or_else(|| "rs274ngc".into());
    let inherited = db.resolve(&parent)?;
    for command in inherited.commands() {
        match commands.iter_mut().find(|c| c.code == command.code) {
            None => commands.push(Command {
                code: command.code.clone(),
                unsupported: true,
                ..Default::default()
            }),
            Some(ours) => {
                for param in &command.parameters {
                    if ours.parameter(&param.name).is_none() {
                        ours.parameters.push(Parameter {
                            name: param.name.clone(),
                            unsupported: true,
                            ..Default::default()
                        });
                    }
                }
            }
        }
    }
    Ok(())
}

fn generated(files: &str) -> Generated {
    Generated {
        by: "gcode-db-import grbl".into(),
        from: format!("https://github.com/{REPO}/tree/{REF} ({files})"),
        r#ref: Some(REF.into()),
    }
}

/// Every curated code must be handled by the `case 'G'` / `case 'M'` switch of gcode.c.
fn check_against_source(source: &str) -> Result<(), String> {
    let g_start = source.find("case 'G':").ok_or("gcode.c: no case 'G'")?;
    let m_start = source.find("case 'M':").ok_or("gcode.c: no case 'M'")?;
    let rest_start = source[m_start..]
        .find("/* Non-Command Words")
        .map(|p| m_start + p)
        .ok_or("gcode.c: end of case 'M' not found")?;
    let g_block = &source[g_start..m_start];
    let m_block = &source[m_start..rest_start];
    for (code, ..) in COMMANDS {
        let (letter, number) = code.split_at(1);
        let int = number.split_once('.').map_or(number, |(int, _)| int);
        let block = if letter == "G" { g_block } else { m_block };
        if !block.contains(&format!("case {int}:")) {
            return Err(format!(
                "grbl: {code} is in the curated table but gcode.c does not handle it"
            ));
        }
        // Subcodes are checked through the mantissa (x100 of the fraction): G38.2 -> 20.
        if let Some(sub) = number.split('.').nth(1) {
            let mantissa = sub
                .parse::<u32>()
                .map_err(|e| format!("grbl: bad subcode in {code}: {e}"))?
                * 10;
            let check =
                Regex::new(&format!(r"mantissa [=!]= {mantissa}\b")).map_err(|e| e.to_string())?;
            if !check.is_match(block) {
                return Err(format!(
                    "grbl: {code} is curated but gcode.c does not check mantissa {mantissa}"
                ));
            }
        }
    }
    Ok(())
}

fn command_from_row(row: &Row) -> Command {
    let (code, title, group, params, notes, requires) = *row;
    let mut parameters = Vec::new();
    for spec in params {
        let mut parts = spec.splitn(4, ':');
        let name = parts.next().unwrap_or_default().to_string();
        let kind = match parts.next() {
            Some("int") => ValueType::Int,
            Some("enum") => ValueType::Enum,
            _ => ValueType::Float,
        };
        let optional = parts.next() == Some("1");
        let description = parts.next().filter(|d| !d.is_empty()).map(String::from);
        let values = if kind == ValueType::Enum && code == "G10" {
            ["2", "20"]
                .iter()
                .map(|v| Value {
                    value: Some(v.to_string()),
                    ..Value::of(ValueType::Enum)
                })
                .collect()
        } else {
            vec![Value::of(kind)]
        };
        parameters.push(Parameter {
            name,
            optional: Some(optional),
            description,
            values: Some(values),
            ..Default::default()
        });
    }
    let mut constraints = Vec::new();
    if code == "G2" || code == "G3" {
        constraints.push(Constraint {
            rule: ConstraintRule::MutuallyExclusive,
            parameters: vec!["R".into(), "I".into()],
            message: None,
        });
    }
    Command {
        code: code.to_string(),
        title: Some(title.to_string()),
        modal_group: Some(group.to_string()),
        requires: requires.map(|r| vec![r.to_string()]),
        parameters,
        constraints: (!constraints.is_empty()).then_some(constraints),
        notes: (!notes.is_empty()).then(|| notes.iter().map(|n| n.to_string()).collect()),
        url: Some(format!("https://github.com/{REPO}/blob/{REF}/grbl/gcode.c")),
        ..Default::default()
    }
}

/// `#### \`$H\` - Run homing cycle` headings of commands.md.
fn system_commands() -> Result<Vec<Command>, Box<dyn std::error::Error>> {
    let text = fetch(&github_raw(REPO, REF, "doc/markdown/commands.md"))?;
    let heading = Regex::new(r"(?m)^#### (.+?)\s*- (.+)$")?;
    let code_re = Regex::new(r"\$[A-Z#$]*")?;
    let heads: Vec<_> = heading
        .captures_iter(&text)
        .map(|c| {
            (
                c.get_match().end(),
                c[1].to_string(),
                c[2].trim().to_string(),
            )
        })
        .collect();
    let mut commands = Vec::new();
    for (i, (end, codes, title)) in heads.iter().enumerate() {
        let body_end = heads
            .get(i + 1)
            .map_or(text.len(), |h| text[..h.0].rfind("####").unwrap_or(h.0));
        let body = &text[*end..body_end];
        let description = body
            .split("\n\n")
            .map(str::trim)
            .find(|p| !p.is_empty())
            .map(clean_text);
        for code in code_re.find_iter(codes).map(|m| m.as_str().to_string()) {
            if code == "$" || commands.iter().any(|c: &Command| c.code == code) {
                continue;
            }
            // "$Jx=line" documents $J=, "$Nx=line" documents $N0=/$N1=.
            let takes_value = codes.contains(&format!("{code}x="))
                || codes.contains(&format!("{code}="))
                || code == "$RST";
            commands.push(Command {
                code: code.clone(),
                kind: CommandKind::System,
                title: Some(title.clone()),
                description: description.clone(),
                notes: takes_value.then(|| vec![format!("Written as {codes}.")]),
                url: Some(format!(
                    "https://github.com/{REPO}/blob/{REF}/doc/markdown/commands.md"
                )),
                ..Default::default()
            });
        }
    }
    if commands.len() < 10 {
        return Err(format!(
            "grbl: only {} $ commands found in commands.md",
            commands.len()
        )
        .into());
    }
    Ok(commands)
}

fn csv_rows(text: &str) -> Result<Vec<Vec<String>>, regex::Error> {
    let field = Regex::new(r#""((?:[^"]|"")*)""#)?;
    Ok(text
        .lines()
        .skip(1)
        .filter(|l| !l.trim().is_empty())
        .map(|l| {
            field
                .captures_iter(l)
                .map(|c| c[1].replace("\"\"", "\"").trim().to_string())
                .collect()
        })
        .collect())
}

fn codes() -> Result<CodesFile, Box<dyn std::error::Error>> {
    let csv = |name: &str| fetch(&github_raw(REPO, REF, &format!("doc/csv/{name}")));
    let to_codes = |rows: Vec<Vec<String>>| -> Vec<ErrorCode> {
        rows.into_iter()
            .filter(|r| r.len() >= 2)
            .map(|r| ErrorCode {
                code: r[0].clone(),
                message: r[1].clone(),
                description: r.get(2).cloned(),
            })
            .collect()
    };
    let settings = csv_rows(&csv("setting_codes_en_US.csv")?)?
        .into_iter()
        .filter(|r| r.len() >= 2)
        .map(|r| Setting {
            code: format!("${}", r[0]),
            name: r[1].clone(),
            unit: r.get(2).filter(|u| !u.is_empty()).cloned(),
            description: r.get(3).cloned(),
        })
        .collect();
    Ok(CodesFile {
        generated: Some(generated("doc/csv/*.csv")),
        error_codes: to_codes(csv_rows(&csv("error_codes_en_US.csv")?)?),
        alarm_codes: to_codes(csv_rows(&csv("alarm_codes_en_US.csv")?)?),
        settings,
    })
}
