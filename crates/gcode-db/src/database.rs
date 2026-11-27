//! Loading layers and resolving a dialect from its inheritance chain.

use crate::layer::{Confidence, ErrorCode, ExecutionStep, Layer, ModalGroup};
use crate::merge::Merge;
use crate::model::{CodesFile, Command, CommandsFile, Setting};
use crate::syntax::{ControlFlowSyntaxes, Syntax};
use crate::{canonical_code, compare_codes};
use std::collections::{BTreeMap, HashMap};
use std::fmt;

#[derive(Debug)]
pub enum Error {
    Parse { file: String, message: String },
    UnknownLayer(String),
    MissingParent { layer: String, parent: String },
    Cycle(Vec<String>),
    DuplicateLayer(String),
    DuplicateCommand { file: String, code: String },
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::Parse { file, message } => write!(f, "{file}: {message}"),
            Error::UnknownLayer(id) => write!(f, "unknown layer '{id}'"),
            Error::MissingParent { layer, parent } => {
                write!(f, "layer '{layer}' extends unknown layer '{parent}'")
            }
            Error::Cycle(chain) => write!(f, "inheritance cycle: {}", chain.join(" -> ")),
            Error::DuplicateLayer(id) => write!(f, "layer '{id}' is defined twice"),
            Error::DuplicateCommand { file, code } => {
                write!(f, "{file}: command '{code}' is defined twice")
            }
        }
    }
}

impl std::error::Error for Error {}

/// One layer with its own (not inherited) data.
#[derive(Debug, Clone)]
pub struct LayerData {
    /// Directory of the layer relative to the data root, e.g. "firmware/marlin".
    pub path: String,
    pub layer: Layer,
    /// `commands.ron` followed by `overrides.ron`, already applied in that order.
    pub commands: Vec<Command>,
    /// `codes.ron`, if the layer has one.
    pub codes: Option<CodesFile>,
}

/// All layers of the database.
#[derive(Debug, Clone, Default)]
pub struct Database {
    layers: BTreeMap<String, LayerData>,
}

/// A dialect with everything inherited from its parents applied.
#[derive(Debug, Clone)]
pub struct Dialect {
    /// Layer ids from the base to this dialect.
    pub chain: Vec<String>,
    pub layer: Layer,
    pub syntax: Syntax,
    pub modal_groups: BTreeMap<String, ModalGroup>,
    pub execution_order: Vec<ExecutionStep>,
    pub error_codes: Vec<ErrorCode>,
    pub alarm_codes: Vec<ErrorCode>,
    pub settings: Vec<Setting>,
    pub control_flow_syntaxes: ControlFlowSyntaxes,
    /// Lowest confidence along the chain.
    pub confidence: Confidence,
    commands: Vec<Command>,
    index: HashMap<String, usize>,
}

impl Dialect {
    /// All commands, sorted by code.
    pub fn commands(&self) -> &[Command] {
        &self.commands
    }

    /// Looks a command up by code (`g01` finds `G1`) or extended command name.
    pub fn command(&self, code: &str) -> Option<&Command> {
        let key = canonical_code(code).to_ascii_uppercase();
        self.index.get(&key).map(|&i| &self.commands[i])
    }
}

const RON_EXTENSIONS: ron::extensions::Extensions = ron::extensions::Extensions::IMPLICIT_SOME
    .union(ron::extensions::Extensions::UNWRAP_VARIANT_NEWTYPES);

fn ron_options() -> ron::Options {
    ron::Options::default().with_default_extension(RON_EXTENSIONS)
}

fn parse<T: serde::de::DeserializeOwned>(file: &str, text: &str) -> Result<T, Error> {
    ron_options().from_str(text).map_err(|e| Error::Parse {
        file: file.to_string(),
        message: e.to_string(),
    })
}

/// Serializes data in the format used by the database files.
pub fn to_ron<T: serde::Serialize>(value: &T) -> Result<String, ron::Error> {
    let config = ron::ser::PrettyConfig::new()
        .indentor("  ".to_string())
        .struct_names(false)
        .depth_limit(5)
        .extensions(RON_EXTENSIONS);
    ron_options().to_string_pretty(value, config)
}

fn apply_commands(
    target: &mut Vec<Command>,
    file: &str,
    incoming: Vec<Command>,
    allow_merge: bool,
) -> Result<(), Error> {
    for mut command in incoming {
        command.code = canonical_code(&command.code);
        match target
            .iter_mut()
            .find(|c| c.code.eq_ignore_ascii_case(&command.code))
        {
            Some(existing) if allow_merge => existing.merge_from(command),
            Some(_) => {
                return Err(Error::DuplicateCommand {
                    file: file.to_string(),
                    code: command.code,
                });
            }
            None => target.push(command),
        }
    }
    Ok(())
}

impl Database {
    /// The database compiled into this crate.
    pub fn embedded() -> Result<Self, Error> {
        Self::from_files(crate::embedded::FILES.iter().copied())
    }

    /// Builds the database from `(relative path, contents)` pairs, e.g.
    /// `("firmware/marlin/layer.ron", "...")`. Every directory with a `layer.ron`
    /// is a layer; `commands.ron`, `overrides.ron` and `codes.ron` next to it are optional.
    pub fn from_files<'a>(
        files: impl IntoIterator<Item = (&'a str, &'a str)>,
    ) -> Result<Self, Error> {
        let mut by_dir: BTreeMap<String, BTreeMap<String, (&str, &str)>> = BTreeMap::new();
        for (path, text) in files {
            let path_norm = path.trim_start_matches("./");
            let (dir, name) = path_norm.rsplit_once('/').unwrap_or(("", path_norm));
            by_dir
                .entry(dir.to_string())
                .or_default()
                .insert(name.to_string(), (path, text));
        }

        let mut layers = BTreeMap::new();
        for (dir, files) in by_dir {
            let Some(&(layer_file, layer_text)) = files.get("layer.ron") else {
                continue;
            };
            let layer: Layer = parse(layer_file, layer_text)?;

            let mut commands = Vec::new();
            if let Some(&(file, text)) = files.get("commands.ron") {
                let parsed: CommandsFile = parse(file, text)?;
                apply_commands(&mut commands, file, parsed.commands, false)?;
            }
            if let Some(&(file, text)) = files.get("overrides.ron") {
                let parsed: CommandsFile = parse(file, text)?;
                apply_commands(&mut commands, file, parsed.commands, true)?;
            }

            let codes = match files.get("codes.ron") {
                Some(&(file, text)) => Some(parse::<CodesFile>(file, text)?),
                None => None,
            };

            let id = layer.id.clone();
            if layers
                .insert(
                    id.clone(),
                    LayerData {
                        path: dir,
                        layer,
                        commands,
                        codes,
                    },
                )
                .is_some()
            {
                return Err(Error::DuplicateLayer(id));
            }
        }

        let database = Self { layers };
        for id in database.layers.keys() {
            database.chain(id)?;
        }
        Ok(database)
    }

    /// Loads the database from a directory on disk.
    pub fn from_dir(root: impl AsRef<std::path::Path>) -> Result<Self, Box<dyn std::error::Error>> {
        let root = root.as_ref();
        let mut files = Vec::new();
        collect_ron_files(root, root, &mut files)?;
        let refs: Vec<(&str, &str)> = files
            .iter()
            .map(|(p, t)| (p.as_str(), t.as_str()))
            .collect();
        Ok(Self::from_files(refs)?)
    }

    pub fn layers(&self) -> impl Iterator<Item = &LayerData> {
        self.layers.values()
    }

    pub fn layer(&self, id: &str) -> Option<&LayerData> {
        self.layers.get(id)
    }

    /// Ids of the firmware layers.
    pub fn firmware_ids(&self) -> impl Iterator<Item = &str> {
        self.layers
            .values()
            .filter(|l| l.layer.kind == crate::layer::LayerKind::Firmware)
            .map(|l| l.layer.id.as_str())
    }

    /// Layer ids from the base to `id`.
    pub fn chain(&self, id: &str) -> Result<Vec<String>, Error> {
        let mut chain = Vec::new();
        let mut current = Some(id.to_string());
        while let Some(layer_id) = current {
            if chain.contains(&layer_id) {
                chain.push(layer_id);
                return Err(Error::Cycle(chain));
            }
            let data = self
                .layers
                .get(&layer_id)
                .ok_or_else(|| match chain.last() {
                    Some(child) => Error::MissingParent {
                        layer: child.clone(),
                        parent: layer_id.clone(),
                    },
                    None => Error::UnknownLayer(layer_id.clone()),
                })?;
            current = data.layer.extends.clone();
            chain.push(layer_id);
        }
        chain.reverse();
        Ok(chain)
    }

    /// Resolves a layer (normally a firmware) with all inherited data applied.
    pub fn resolve(&self, id: &str) -> Result<Dialect, Error> {
        let chain = self.chain(id)?;

        let mut syntax = Syntax::default();
        let mut modal_groups: BTreeMap<String, ModalGroup> = BTreeMap::new();
        let mut execution_order = Vec::new();
        let mut error_codes = Vec::new();
        let mut alarm_codes = Vec::new();
        let mut settings = Vec::new();
        let mut control_flow_syntaxes = ControlFlowSyntaxes::new();
        let mut commands: Vec<Command> = Vec::new();
        let mut confidence = Confidence::SourceCode;

        for layer_id in &chain {
            let data = &self.layers[layer_id];
            let layer = &data.layer;
            syntax.merge_from(layer.syntax.clone());
            modal_groups.merge_from(layer.modal_groups.clone());
            if let Some(order) = &layer.execution_order {
                execution_order = order.clone();
            }
            if let Some(codes) = &layer.error_codes {
                error_codes = codes.clone();
            }
            if let Some(codes) = &data.codes {
                if !codes.error_codes.is_empty() {
                    error_codes = codes.error_codes.clone();
                }
                if !codes.alarm_codes.is_empty() {
                    alarm_codes = codes.alarm_codes.clone();
                }
                if !codes.settings.is_empty() {
                    settings = codes.settings.clone();
                }
            }
            control_flow_syntaxes.merge_from(layer.control_flow_syntaxes.clone());
            confidence = confidence.min(layer.confidence);

            for command in &data.commands {
                let position = commands
                    .iter()
                    .position(|c| c.code.eq_ignore_ascii_case(&command.code));
                match (position, command.unsupported) {
                    (Some(index), true) => {
                        commands.remove(index);
                    }
                    (Some(index), false) => commands[index].merge_from(command.clone()),
                    (None, true) => {}
                    (None, false) => commands.push(Command {
                        replace: false,
                        ..command.clone()
                    }),
                }
            }
        }

        commands.sort_by(|a, b| compare_codes(&a.code, &b.code));
        let index = commands
            .iter()
            .enumerate()
            .map(|(i, c)| (c.code.to_ascii_uppercase(), i))
            .collect();

        Ok(Dialect {
            layer: self.layers[id].layer.clone(),
            chain,
            syntax,
            modal_groups,
            execution_order,
            error_codes,
            alarm_codes,
            settings,
            control_flow_syntaxes,
            confidence,
            commands,
            index,
        })
    }
}

fn collect_ron_files(
    root: &std::path::Path,
    dir: &std::path::Path,
    out: &mut Vec<(String, String)>,
) -> std::io::Result<()> {
    for entry in std::fs::read_dir(dir)? {
        let path = entry?.path();
        if path.is_dir() {
            collect_ron_files(root, &path, out)?;
        } else if path.extension().is_some_and(|e| e == "ron") {
            let relative = path
                .strip_prefix(root)
                .map_err(std::io::Error::other)?
                .to_string_lossy()
                .replace('\\', "/");
            out.push((relative, std::fs::read_to_string(&path)?));
        }
    }
    Ok(())
}
