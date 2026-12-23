use std::collections::BTreeMap;

use fair_base::{Cell, InDeliverable, Leaf, NodeKey, RepoDir, RepoPath, Spelled};

/// A code deliverable and its folder.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct CodeDeliverable {
    /// The deliverable's node.
    pub key: NodeKey,
    /// The folder that holds the deliverable's files.
    pub dir: RepoDir,
}

/// A file named by its deliverable and its path inside that deliverable.
///
/// The text form is `deliverable:path`. Parsing rejects text with no colon or with a part that does not parse.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Leaf, Spelled)]
#[spelled(sep = ":", what = "file target")]
pub struct FileAt {
    /// The deliverable's node.
    pub deliverable: NodeKey,
    /// The file's path inside the deliverable.
    pub path: InDeliverable,
}

impl FileAt {
    /// Returns the file that `path` names, or `None` when no deliverable folder holds it.
    ///
    /// When several folders hold the path, the deepest folder wins. Equal depths keep the earlier deliverable.
    #[must_use]
    pub fn of(code: &[CodeDeliverable], path: &RepoPath) -> Option<FileAt> {
        let mut found: Option<(usize, FileAt)> = None;
        for deliverable in code {
            let Some(within) = InDeliverable::within(&deliverable.dir, path) else {
                continue;
            };
            let depth = deliverable.dir.depth();
            if found.as_ref().is_none_or(|(best, _)| depth > *best) {
                found = Some((
                    depth,
                    FileAt {
                        deliverable: deliverable.key,
                        path: within,
                    },
                ));
            }
        }
        found.map(|(_, at)| at)
    }
}

#[derive(Clone, Debug, Default)]
pub(crate) struct DeliverableDirs(BTreeMap<NodeKey, RepoDir>);

impl DeliverableDirs {
    pub(crate) fn of(code: &[CodeDeliverable]) -> DeliverableDirs {
        let mut dirs = BTreeMap::new();
        for deliverable in code {
            // Duplicate deliverable keys keep the first entry's folder.
            dirs.entry(deliverable.key)
                .or_insert_with(|| deliverable.dir.clone());
        }
        DeliverableDirs(dirs)
    }

    pub(crate) fn dir(&self, key: NodeKey) -> Option<&RepoDir> {
        self.0.get(&key)
    }

    pub(crate) fn repo_path(&self, file: &FileAt) -> Option<RepoPath> {
        self.dir(file.deliverable).map(|dir| file.path.under(dir))
    }
}

/// A place in code: a file, and optionally one item in it.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Leaf)]
pub struct CodeAt {
    /// The file.
    pub file: FileAt,
    /// The item inside the file, or `None` for the whole file.
    pub item: Option<Cell>,
}
