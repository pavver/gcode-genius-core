//! Build options and machine modes a firmware was configured with.
//!
//! Rules in the database may depend on them (`requires: "FASTER_GCODE_PARSER"`).
//! The set is explicit: an option that is not listed counts as disabled.

use gcode_db::syntax::{Configurable, Feature};
use std::collections::BTreeSet;

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Options {
    enabled: BTreeSet<String>,
}

impl Options {
    pub fn new<I, S>(enabled: I) -> Self
    where
        I: IntoIterator<Item = S>,
        S: Into<String>,
    {
        Self {
            enabled: enabled.into_iter().map(Into::into).collect(),
        }
    }

    pub fn is_enabled(&self, option: &str) -> bool {
        self.enabled.contains(option)
    }

    /// True when nothing is required or the required option is enabled.
    pub fn allows(&self, requires: Option<&String>) -> bool {
        requires.is_none_or(|option| self.is_enabled(option))
    }

    pub fn resolve<T: Clone>(&self, value: &Configurable<T>) -> T {
        match value {
            Configurable::Fixed(value) => value.clone(),
            Configurable::Depends {
                requires,
                enabled,
                disabled,
            } => {
                if self.is_enabled(requires) {
                    enabled.clone()
                } else {
                    disabled.clone()
                }
            }
        }
    }

    pub fn feature(&self, feature: Option<&Feature>) -> bool {
        feature.is_some_and(|f| f.supported == Some(true) && self.allows(f.requires.as_ref()))
    }
}
