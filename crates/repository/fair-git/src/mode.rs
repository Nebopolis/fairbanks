//! A file's mode as a tree and an index hold it, and as a checkout's file
//! has it.

use gix::objs::tree::{EntryKind, EntryMode};

use crate::FileMode;

impl FileMode {
    /// Whether it is a link, which a checkout writes as a link.
    #[must_use]
    pub fn is_symlink(self) -> bool {
        matches!(self, FileMode::Symlink)
    }

    /// Whether it is executable, which a checkout writes with the bits set.
    pub(crate) fn is_executable(self) -> bool {
        matches!(self, FileMode::Executable)
    }

    /// The mode a patch's header names.
    pub(crate) fn of_patch(mode: diffy::patch_set::FileMode) -> FileMode {
        match mode {
            diffy::patch_set::FileMode::Executable => FileMode::Executable,
            diffy::patch_set::FileMode::Symlink => FileMode::Symlink,
            diffy::patch_set::FileMode::Regular | diffy::patch_set::FileMode::Gitlink => {
                FileMode::File
            }
        }
    }

    /// The mode of a tree entry, or `None` for a directory or a submodule's link.
    pub(crate) fn of_entry(mode: EntryMode) -> Option<FileMode> {
        match mode.kind() {
            EntryKind::Blob => Some(FileMode::File),
            EntryKind::BlobExecutable => Some(FileMode::Executable),
            EntryKind::Link => Some(FileMode::Symlink),
            EntryKind::Tree | EntryKind::Commit => None,
        }
    }

    /// The mode as git writes it.
    pub(crate) fn git(self) -> &'static gix::bstr::BStr {
        self.kind().as_octal_str()
    }

    /// The kind of tree entry a file of this mode is.
    pub(crate) fn kind(self) -> EntryKind {
        match self {
            FileMode::File => EntryKind::Blob,
            FileMode::Executable => EntryKind::BlobExecutable,
            FileMode::Symlink => EntryKind::Link,
        }
    }

    /// The mode git gives the file `facts` describes, as `git add` reads it.
    pub(crate) fn of_facts(facts: &fair_os::Facts) -> FileMode {
        if facts.target().is_some() {
            FileMode::Symlink
        } else if facts.mode() & 0o111 != 0 {
            FileMode::Executable
        } else {
            FileMode::File
        }
    }
}
