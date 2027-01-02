//! Plain UTF-8 file reading and writing used for design files on disk outside git trees
//! (scratch creation and promotion). Named library imports (`[imports.<name>]`) are read
//! through `fair-imports` and `fair-lang`.

use std::path::Path;

use fair_base::{CitedText, DesignFile, RepoPath};
use fair_form::{Fault, Format, Print, Printer, Raw};
use fair_os::Disk;

use crate::{ProjectError, ProjectFailed, SettingFault};

/// Plain UTF-8 text, as this crate reads a file whole, such as an imported `project.fair`, and writes one.
pub(crate) struct PlainText(pub(crate) String);

impl Format for PlainText {
    type Fault = Fault;

    fn read(raw: Raw<'_>) -> Result<PlainText, Fault> {
        Ok(PlainText(raw.text()?.to_owned()))
    }
}

impl Print for PlainText {
    fn print(&self, out: &mut Printer<'_>) -> std::io::Result<()> {
        out.text(&self.0);
        Ok(())
    }
}

pub(crate) fn read_plain(path: &Path) -> Result<Option<String>, ProjectError> {
    let text = Disk::read::<PlainText>(path)
        .map_err(|err| crate::error::io(path, &err))?
        .present()
        .map_err(|fault| {
            ProjectError(ProjectFailed::Settings {
                file: RepoPath::from(&DesignFile::Settings),
                line: None,
                why: Box::new(SettingFault::Unread {
                    said: CitedText::from(&fault),
                }),
            })
        })?;
    Ok(text.map(|PlainText(s)| s))
}
