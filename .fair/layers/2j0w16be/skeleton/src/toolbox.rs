//! The design tool as the host gives it: `fairbanks design OP DIR`
//! on the command line, the `design` role tool of a task with design
//! access, and what a brief says of it. Its operations are
//! `fair-project`'s one [`ToolCall`], which the command line parses,
//! the MCP tool reads and the brief lists, and the project's join answers
//! each, read over the language of the engine's kinds. What the tool says,
//! as text and as JSON, is `fair-project`'s [`ToolSaid`].

use std::io::Write;
use std::path::{Path, PathBuf};

use clap::{ArgMatches, FromArgMatches, Subcommand};
use fair_carry::DesignAccess;
use fair_lang::TopicWord;
use fair_project::{Folder, ToolCall, ToolSaid};

use crate::{Error, Jobs};

/// One request of `fairbanks design OP DIR [WORDS]`: a design tool op
/// as a subcommand of `design`, each with the project's design folder first.
/// The ops the command line states apart, `check` and `reference`, are not
/// among them.
pub struct DesignTool {
    dir: PathBuf,
    call: ToolCall,
    json: bool,
}

const DIR: &str = "dir";
const JSON: &str = "json";

/// Each op of [`ToolCall`] as clap states it, the hidden ones included.
fn op_commands() -> clap::Command {
    todo!()
}

/// The op `op` with the design folder as its first word, then its own
/// words, and the flags every op takes.
fn with_dir(op: clap::Command) -> clap::Command {
    todo!()
}

impl FromArgMatches for DesignTool {
    fn from_arg_matches(matches: &ArgMatches) -> Result<Self, clap::Error> {
        todo!()
    }

    fn update_from_arg_matches(&mut self, matches: &ArgMatches) -> Result<(), clap::Error> {
        todo!()
    }
}

impl Subcommand for DesignTool {
    fn augment_subcommands(cmd: clap::Command) -> clap::Command {
        todo!()
    }

    fn augment_subcommands_for_update(cmd: clap::Command) -> clap::Command {
        todo!()
    }

    fn has_subcommand(name: &str) -> bool {
        todo!()
    }
}

impl Jobs {
    /// Answers `tool` over its design folder, read over the language of the engine's kinds, printing the answer to `out` and a refusal and the findings behind it to `err`. Whether it answered, or for an edit, whether the check let it be written.
    ///
    /// # Errors
    /// When a file under the folder cannot be read or written, or the
    /// language does not load.
    pub fn design_tool(
        &self,
        tool: DesignTool,
        out: &mut dyn Write,
        err: &mut dyn Write,
    ) -> Result<bool, Error> {
        todo!()
    }

    /// Runs `design reference [TOPIC]`: with no topic the index of the core language and std, else one section or one module's source. Returns whether the topic named one, and says why not on `err`.
    ///
    /// # Errors
    /// When the language does not load, or `out` or `err` cannot be written.
    pub fn design_reference(
        &self,
        topic: Option<&TopicWord>,
        out: &mut dyn Write,
        err: &mut dyn Write,
    ) -> Result<bool, Error> {
        todo!()
    }
}

/// Answers `call` over the design folder `dir` with the engine's language and outlines; an edit writes the folder only with `access` to edit it.
fn answer(
    engine: &fair_carry::Engine,
    dir: &Path,
    call: &ToolCall,
    access: DesignAccess,
) -> Result<ToolSaid, Error> {
    todo!()
}

/// A worker's call of the design tool, `call`, over its workspace's design folder `dir`, with the access its task gives.
///
/// # Errors
/// When a file under `dir` cannot be read or written.
pub(crate) fn worker_call(
    engine: &fair_carry::Engine,
    dir: &Path,
    call: &ToolCall,
    access: DesignAccess,
) -> Result<ToolSaid, Error> {
    todo!()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn design_args() -> clap::Command {
        todo!()
    }

    fn words(op: &str, dir: &Path, words: &[&str]) -> DesignTool {
        todo!()
    }

    #[test]
    fn an_op_takes_its_design_folder_first_and_has_help_of_its_own() {
        todo!()
    }

    #[test]
    fn compare_reads_each_candidate_behind_or() {
        todo!()
    }

    #[test]
    fn explain_and_profile_parse_limit_overrides_and_serialize_for_mcp() {
        todo!()
    }
}
