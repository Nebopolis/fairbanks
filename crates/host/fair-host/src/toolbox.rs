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
    ToolCall::augment_subcommands(clap::Command::new("design"))
}

/// The op `op` with the design folder as its first word, then its own
/// words, and the flags every op takes.
fn with_dir(op: clap::Command) -> clap::Command {
    let words: Vec<clap::Id> = op.get_positionals().map(|a| a.get_id().clone()).collect();
    let mut op = op;
    for (at, id) in words.iter().enumerate() {
        op = op.mut_arg(id, |arg| arg.index(at + 2));
    }
    op.arg(
        clap::Arg::new(DIR)
            .value_name("DIR")
            .help("The project's design/ folder")
            .required(true)
            .index(1)
            .value_parser(clap::value_parser!(PathBuf)),
    )
    .arg(
        clap::Arg::new(JSON)
            .long(JSON)
            .action(clap::ArgAction::SetTrue)
            .help("Print the answer as JSON"),
    )
}

impl FromArgMatches for DesignTool {
    fn from_arg_matches(matches: &ArgMatches) -> Result<Self, clap::Error> {
        let call = ToolCall::from_arg_matches(matches)?;
        let missing = || clap::Error::new(clap::error::ErrorKind::MissingSubcommand);
        let (_, words) = matches.subcommand().ok_or_else(missing)?;
        let dir = words.get_one::<PathBuf>(DIR).ok_or_else(missing)?.clone();
        Ok(Self {
            dir,
            call,
            json: words.get_flag(JSON),
        })
    }

    fn update_from_arg_matches(&mut self, matches: &ArgMatches) -> Result<(), clap::Error> {
        *self = Self::from_arg_matches(matches)?;
        Ok(())
    }
}

impl Subcommand for DesignTool {
    fn augment_subcommands(cmd: clap::Command) -> clap::Command {
        let ops = op_commands();
        let shown = ops.get_subcommands().filter(|op| !op.is_hide_set());
        cmd.subcommands(shown.cloned().map(with_dir))
    }

    fn augment_subcommands_for_update(cmd: clap::Command) -> clap::Command {
        Self::augment_subcommands(cmd)
    }

    fn has_subcommand(name: &str) -> bool {
        (op_commands().find_subcommand(name)).is_some_and(|op| !op.is_hide_set())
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
        let DesignTool { dir, call, json } = tool;
        let said = answer(&self.engine, &dir, &call, DesignAccess::Edits)?;
        said.print(json, out, err)
            .map_err(fair_protocol::Error::from)?;
        if said.is_write() {
            fair_project::keep_merging_by_row(&dir, &self.opening()?)
                .print(err)
                .map_err(fair_protocol::Error::from)?;
        }
        Ok(said.ok())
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
        let opening = self.opening()?;
        let said = opening.reference(topic);
        said.print(false, out, err)
            .map_err(fair_protocol::Error::from)?;
        Ok(said.ok())
    }
}

/// Answers `call` over the design folder `dir` with the engine's language and outlines; an edit writes the folder only with `access` to edit it.
fn answer(
    engine: &fair_carry::Engine,
    dir: &Path,
    call: &ToolCall,
    access: DesignAccess,
) -> Result<ToolSaid, Error> {
    let opening = crate::opening::opening(engine.kinds().clone(), &[])?;
    let folder = Folder::read(dir, &opening)?;
    let may_write = access == DesignAccess::Edits;
    Ok(folder.answer(&opening, call, may_write, engine.outlines())?)
}

/// A worker's call of the design tool, `call`, over its workspace's design folder `dir`, with the access its task gives. No task lets a worker confirm a node.
///
/// # Errors
/// When a file under `dir` cannot be read or written.
pub(crate) fn worker_call(
    engine: &fair_carry::Engine,
    dir: &Path,
    call: &ToolCall,
    access: DesignAccess,
) -> Result<ToolSaid, Error> {
    match call.left_to_the_host() {
        Some(refused) => Ok(refused),
        None => answer(engine, dir, call, access),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn design_args() -> clap::Command {
        DesignTool::augment_subcommands(clap::Command::new("design").no_binary_name(true))
    }

    fn words(op: &str, dir: &Path, words: &[&str]) -> DesignTool {
        let all = [std::ffi::OsStr::new(op), dir.as_os_str()]
            .into_iter()
            .chain(words.iter().map(std::ffi::OsStr::new));
        DesignTool::from_arg_matches(&design_args().try_get_matches_from(all).unwrap()).unwrap()
    }

    #[test]
    fn an_op_takes_its_design_folder_first_and_has_help_of_its_own() {
        let help = design_args()
            .try_get_matches_from(["show", "--help"])
            .unwrap_err();
        assert_eq!(help.kind(), clap::error::ErrorKind::DisplayHelp);
        assert!(help.to_string().contains("<DIR> <NODE>"), "{help}");
        assert!(design_args().find_subcommand("check").is_none());
    }

    #[test]
    fn compare_reads_each_candidate_behind_or() {
        let compare = words(
            "compare",
            Path::new("design"),
            &["rename", "a.r", "s", "--or", "export", "a.r"],
        );
        let json = fair_form::Whole::printed(&fair_form::Json(&compare.call)).0;
        assert!(
            json.contains(r#""op":"compare""#)
                && json.contains(r#""op":"rename""#)
                && json.contains(r#""op":"export""#),
            "{json}"
        );
    }

    #[test]
    fn explain_and_profile_parse_limit_overrides_and_serialize_for_mcp() {
        let explain = words(
            "explain",
            Path::new("design"),
            &[
                "a.r",
                "--work-limit",
                "50000000",
                "--timeline-limit",
                "4096",
            ],
        );
        let explain_json = fair_form::Whole::printed(&fair_form::Json(&explain.call)).0;
        assert!(
            explain_json.contains(r#""op":"explain""#)
                && explain_json.contains(r#""work_limit":50000000"#)
                && explain_json.contains(r#""timeline_limit":4096"#),
            "{explain_json}"
        );

        let profile = words(
            "profile",
            Path::new("design"),
            &[
                "r_write",
                "--top",
                "5",
                "--undecided",
                "--min-ms",
                "100",
                "--work-limit",
                "1000000",
                "--timeline-limit",
                "512",
            ],
        );
        let profile_json = fair_form::Whole::printed(&fair_form::Json(&profile.call)).0;
        assert!(
            profile_json.contains(r#""op":"profile""#)
                && profile_json.contains(r#""filter":"r_write""#)
                && profile_json.contains(r#""top":5"#)
                && profile_json.contains(r#""undecided":true"#)
                && profile_json.contains(r#""min_ms":100"#)
                && profile_json.contains(r#""work_limit":1000000"#)
                && profile_json.contains(r#""timeline_limit":512"#),
            "{profile_json}"
        );
    }
}
