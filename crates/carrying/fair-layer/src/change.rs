use std::collections::BTreeSet;
use std::num::NonZeroU64;

use fair_base::{FileOf, Files, RepoDir, RepoPath, Sink, Unreadable};
use fair_code::{CodeFiles, ReadFile};
use fair_form::{Fault, Format, Raw};
use fair_project::Repository;

use crate::LayerError;
use crate::engine::{EditBlobs, Made};
use crate::error::Laid;

/// A change's id, which the engine mints as a change begins ([`Made`]) and a land's rows, the journal, events and the saved state name. Its one saved and sent form is its text, `c3`: `c` and a number from 1.
#[derive(
    Clone,
    Copy,
    Debug,
    PartialEq,
    Eq,
    PartialOrd,
    Ord,
    Hash,
    fair_base::Leaf,
    fair_base::Numbered,
    fair_base::TextSchema,
)]
#[numbered(prefix = "c", what = "change's id")]
pub struct ChangeId(NonZeroU64);

/// The id of the change after the last one a job began, or the first change's of a job that began none.
impl Made for ChangeId {
    type Of = Option<ChangeId>;

    fn made(last: Option<ChangeId>) -> ChangeId {
        ChangeId(last.map_or(NonZeroU64::MIN, |last| last.0.saturating_add(1)))
    }
}

/// What stands of the edit under way: the whole edit, and each path whose every touch stands. The engine works it out from the edit's readings, and a layer's task and land read it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Stands {
    /// The whole edit stands.
    pub whole: bool,
    /// Each path that stands.
    pub paths: BTreeSet<RepoPath>,
}

/// Nothing stands, as an input made with no edit reads.
pub(crate) static NO_STANDS: Stands = Stands {
    whole: false,
    paths: BTreeSet::new(),
};

/// An edit of one output that no carry made, made by the engine ([`Made`]): the path, and its file before and after, each read from its blob straight into the layer's own form.
#[derive(Clone, Copy)]
pub struct HandEdit<'r> {
    path: &'r RepoPath,
    edit: &'r EditBlobs,
    blobs: &'r Repository,
}

/// An addition has no `was` blob and a removal has no `now` blob.
impl<'r> Made for HandEdit<'r> {
    type Of = (&'r RepoPath, &'r EditBlobs, &'r Repository);

    fn made((path, edit, blobs): Self::Of) -> HandEdit<'r> {
        HandEdit { path, edit, blobs }
    }
}

impl HandEdit<'_> {
    /// The output.
    #[must_use]
    pub fn path(&self) -> &RepoPath {
        self.path
    }

    /// The edit removed the file.
    #[must_use]
    pub fn removed(&self) -> bool {
        self.edit.kept().is_none()
    }

    /// The edit added a new file.
    #[must_use]
    pub fn added(&self) -> bool {
        matches!(self.edit, EditBlobs::Added { .. })
    }

    /// The file before the edit, read as `F`, absent for an addition.
    ///
    /// # Errors
    /// The blob does not read.
    pub fn was<F: Format>(&self) -> Result<FileOf<F>, LayerError> {
        let EditBlobs::Recorded { was, .. } = self.edit else {
            return Ok(FileOf::Absent);
        };
        self.blobs
            .read(was)
            .map_err(|why| LayerError(Laid::Project(why)))
    }

    /// The file after the edit, read as `F`; none when the edit removed it.
    ///
    /// # Errors
    /// The blob does not read.
    pub fn now<F: Format>(&self) -> Result<Option<FileOf<F>>, LayerError> {
        (self.edit.kept().map(|(_, now)| self.blobs.read(now)))
            .transpose()
            .map_err(|why| LayerError(Laid::Project(why)))
    }

    /// Reads the file before the edit via `reading`, as `fair-code` parses it.
    ///
    /// # Errors
    /// The blob does not read or `reading` fails.
    pub fn was_code(&self, reading: &CodeFiles) -> Result<Option<ReadFile>, LayerError> {
        let FileOf::Read(SourceText(text)) = self.was::<SourceText>()? else {
            return Ok(None);
        };
        let files = SingleBlobFiles {
            path: self.path,
            bytes: text.as_bytes(),
        };
        match reading.read_in(self.path, &files) {
            Ok(read) => Ok(read),
            Err(why) if why.file().is_some() => Ok(None),
            Err(why) => Err(why.into()),
        }
    }

    /// Reads the file after the edit via `reading`, as `fair-code` parses it; none when removed.
    ///
    /// # Errors
    /// The blob does not read or `reading` fails.
    pub fn now_code(&self, reading: &CodeFiles) -> Result<Option<ReadFile>, LayerError> {
        let Some(FileOf::Read(SourceText(text))) = self.now::<SourceText>()? else {
            return Ok(None);
        };
        let files = SingleBlobFiles {
            path: self.path,
            bytes: text.as_bytes(),
        };
        match reading.read_in(self.path, &files) {
            Ok(read) => Ok(read),
            Err(why) if why.file().is_some() => Ok(None),
            Err(why) => Err(why.into()),
        }
    }
}

struct SourceText(String);

impl Format for SourceText {
    type Fault = Fault;

    fn read(raw: Raw<'_>) -> Result<SourceText, Fault> {
        Ok(SourceText(raw.text()?.to_owned()))
    }
}

struct SingleBlobFiles<'a> {
    path: &'a RepoPath,
    bytes: &'a [u8],
}

impl Files for SingleBlobFiles<'_> {
    fn open(&self, path: &RepoPath, into: &mut Sink<'_>) -> Result<bool, Unreadable> {
        if path != self.path {
            return Ok(false);
        }
        into.take(self.bytes);
        Ok(true)
    }

    fn paths(&self, dir: &RepoDir) -> Result<Vec<RepoPath>, Unreadable> {
        if dir.holds(self.path).is_some() {
            Ok(vec![self.path.clone()])
        } else {
            Ok(Vec::new())
        }
    }

    fn is_file(&self, path: &RepoPath) -> Result<bool, Unreadable> {
        Ok(path == self.path)
    }

    fn is_dir(&self, dir: &RepoDir) -> Result<bool, Unreadable> {
        Ok(dir.holds(self.path).is_some())
    }
}

impl std::fmt::Debug for HandEdit<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "HandEdit({})", self.path)
    }
}
