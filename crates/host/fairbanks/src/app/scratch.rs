//! `scratch`: design projects that ship nothing, kept by default in the
//! user's data folder.

use std::io::Write;
use std::path::PathBuf;

use fair_os::{Env, Places};
use fair_project::{NewScratch, Promoting};

use super::design::nothing;
use super::error::Error;
use super::wiring::jobs;
use crate::cli::ScratchOp;

/// The folder scratch spaces are kept in where no command names one: `fairbanks/scratch` under `XDG_DATA_HOME` when it is an absolute path, else under `~/.local/share`.
fn kept_in() -> Result<PathBuf, Error> {
    let given = Env::read::<PathBuf>("XDG_DATA_HOME")
        .present()
        .ok()
        .flatten();
    let data = given
        .filter(|path| path.is_absolute())
        .or_else(|| Places::home().map(|home| home.join(".local/share")))
        .ok_or_else(|| nothing("neither XDG_DATA_HOME nor a home folder is known".to_owned()))?;
    Ok(data.join("fairbanks/scratch"))
}

/// Runs a `scratch` op, and says whether it passed.
///
/// # Errors
/// When the op is refused, or git or a file fails.
pub(crate) fn run(op: ScratchOp, out: &mut dyn Write) -> Result<bool, Error> {
    let opening = jobs()?.opening()?;
    match op {
        ScratchOp::New {
            name,
            checkouts,
            about,
            into,
        } => {
            let into = match into {
                Some(into) => into,
                None => kept_in()?,
            };
            let made = opening
                .new_scratch(NewScratch {
                    into: &into,
                    name: &name,
                    checkouts: &checkouts,
                    about: about.as_deref(),
                })?
                .map_err(|why| nothing(why.to_string()))?;
            write!(out, "{made}")?;
        }
        ScratchOp::List { json } => {
            let spaces = opening.scratch_spaces(&kept_in()?)?;
            if json {
                serde_json::to_writer(&mut *out, &spaces).map_err(std::io::Error::other)?;
                writeln!(out)?;
            } else if spaces.is_empty() {
                writeln!(out, "No scratch spaces.")?;
            } else {
                for space in spaces {
                    writeln!(out, "{space}")?;
                }
            }
        }
        ScratchOp::Promote {
            nodes,
            into,
            file,
            dir,
            write,
        } => {
            let promoted = opening
                .promote(Promoting {
                    space: &dir,
                    nodes: &nodes,
                    into: &into,
                    file: &file,
                    write,
                })?
                .map_err(|why| nothing(why.to_string()))?;
            write!(out, "{promoted}")?;
            return Ok(promoted.stands);
        }
    }
    Ok(true)
}
