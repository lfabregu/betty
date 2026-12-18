//! Betty's engine.
//!
//! The interface is a skin: it never holds logic. It calls named commands
//! (`structure.clear`, `structure.undo`, `card.scan`…) with JSON arguments
//! and renders the JSON it gets back. The same commands can drive Betty
//! from a script, a test, or another interface.

mod commands;
mod derush;
mod plan;
mod presets;

pub use betty_copy::{Job, Progress, Report};
pub use commands::{CommandInfo, COMMANDS};

use betty_detect::Scan;
use betty_structure::Editor;
use serde_json::Value;

#[derive(Debug, thiserror::Error)]
pub enum CommandError {
    #[error("unknown command: {0}")]
    Unknown(String),
    #[error("bad arguments: {0}")]
    BadArgs(#[from] serde_json::Error),
    #[error("{0}")]
    Structure(#[from] betty_structure::Error),
    #[error("{0}")]
    Io(#[from] std::io::Error),
    #[error("{0}")]
    State(&'static str),
}

/// All of Betty's state for one session.
#[derive(Default)]
pub struct Engine {
    pub(crate) editor: Editor,
    pub(crate) scan: Option<Scan>,
    /// Camera folder name of each scanned file.
    pub(crate) cameras: Vec<Option<String>>,
    pub(crate) options: plan::Options,
    /// Where the user's own presets are kept (one JSON file each).
    pub(crate) presets_dir: Option<std::path::PathBuf>,
    pub(crate) last: Option<plan::LastCopy>,
    /// Set by "Add to dérush…": this card goes into an existing dérush.
    pub(crate) add_to: Option<plan::AddTo>,
}

impl Engine {
    pub fn new() -> Self {
        Self::default()
    }

    /// An engine that saves the user's presets in `dir`.
    pub fn with_presets_dir(dir: std::path::PathBuf) -> Self {
        Self { presets_dir: Some(dir), ..Self::default() }
    }

    /// Starts over, as at launch: no card, no structure, no last copy.
    /// Only the language and where my presets live are kept.
    pub fn reset(&mut self) {
        let lang = std::mem::take(&mut self.options.lang);
        *self = Self { presets_dir: self.presets_dir.take(), ..Self::default() };
        self.options.lang = lang;
    }

    /// Language of the interface, as last sent with `options.set`.
    pub fn lang(&self) -> &str {
        &self.options.lang
    }

    /// Runs a command by name.
    pub fn run(&mut self, name: &str, args: Value) -> Result<Value, CommandError> {
        let cmd = COMMANDS
            .iter()
            .find(|c| c.name == name)
            .ok_or_else(|| CommandError::Unknown(name.to_string()))?;
        (cmd.run)(self, args)
    }
}
