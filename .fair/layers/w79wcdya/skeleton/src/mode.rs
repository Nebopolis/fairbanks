//! A file's mode as a tree and an index hold it, and as a checkout's file
//! has it.

use gix::objs::tree::{EntryKind, EntryMode};

use crate::FileMode;

impl FileMode {
    /// Whether it is a link, which a checkout writes as a link.
    #[must_use]
    pub fn is_symlink(self) -> bool {
        todo!()
    }

    /// Whether it is executable, which a checkout writes with the bits set.
    pub(crate) fn is_executable(self) -> bool {
        todo!()
    }

    /// The mode a patch's header names.
    pub(crate) fn of_patch(mode: diffy::patch_set::FileMode) -> FileMode {
        todo!()
    }

    /// The mode of a tree entry, or `None` for a directory or a submodule's link.
    pub(crate) fn of_entry(mode: EntryMode) -> Option<FileMode> {
        todo!()
    }

    /// The mode as git writes it.
    pub(crate) fn git(self) -> &'static gix::bstr::BStr {
        todo!()
    }

    /// The kind of tree entry a file of this mode is.
    pub(crate) fn kind(self) -> EntryKind {
        todo!()
    }

    /// The mode git gives the file `facts` describes, as `git add` reads it.
    pub(crate) fn of_facts(facts: &fair_os::Facts) -> FileMode {
        todo!()
    }
}
