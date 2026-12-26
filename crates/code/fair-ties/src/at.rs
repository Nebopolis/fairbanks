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

/// Where on its deliverable's pages a page row's node is written, as the row's cell spells it: `Heading` for a deliverable of one page, and `rel/file.md#Heading` for a folder of pages.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum DocPlace {
    /// A section heading in a single-file deliverable.
    Heading(Cell),
    /// A relative Markdown file and section heading in a folder deliverable.
    FileHeading {
        /// Relative `.md` file path inside the deliverable folder.
        file: InDeliverable,
        /// Heading text inside that file.
        heading: Cell,
    },
}

impl DocPlace {
    /// Returns the place of `heading` in the page at `rel`, which counts only in a folder of pages.
    #[must_use]
    pub fn new(is_folder: bool, rel: &str, heading: &str) -> Option<DocPlace> {
        let heading = heading.trim().parse::<Cell>().ok()?;
        if is_folder {
            let file = rel.trim().parse::<InDeliverable>().ok()?;
            Some(DocPlace::FileHeading { file, heading })
        } else {
            Some(DocPlace::Heading(heading))
        }
    }

    /// Reads a page row's cell, by whether its deliverable is a folder of pages.
    #[must_use]
    pub fn parse(cell: &Cell, is_folder: bool) -> Option<DocPlace> {
        let raw = cell.as_str();
        if is_folder {
            let (file_raw, heading_raw) = raw.split_once('#')?;
            let file = file_raw.parse::<InDeliverable>().ok()?;
            let heading = heading_raw.trim().parse::<Cell>().ok()?;
            Some(DocPlace::FileHeading { file, heading })
        } else {
            Some(DocPlace::Heading(cell.clone()))
        }
    }

    /// Returns the cell a page row holds for this place.
    #[must_use]
    pub fn to_cell(&self) -> Option<Cell> {
        match self {
            DocPlace::Heading(heading) => Some(heading.clone()),
            DocPlace::FileHeading { file, heading } => {
                format!("{file}#{heading}").parse::<Cell>().ok()
            }
        }
    }

    /// Returns the heading.
    #[must_use]
    pub const fn heading(&self) -> &Cell {
        match self {
            DocPlace::Heading(heading) | DocPlace::FileHeading { heading, .. } => heading,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cell_of(place: Option<DocPlace>) -> Option<String> {
        place
            .and_then(|place| place.to_cell())
            .map(|cell| cell.as_str().to_owned())
    }

    #[test]
    fn a_new_place_trims_its_parts_and_names_a_file_only_in_a_folder() {
        assert_eq!(
            cell_of(DocPlace::new(false, "../unused", " Job states ")).as_deref(),
            Some("Job states")
        );
        assert_eq!(
            cell_of(DocPlace::new(true, " jobs/states.md ", " Job states ")).as_deref(),
            Some("jobs/states.md#Job states")
        );
        assert_eq!(DocPlace::new(true, "../states.md", "Job states"), None);
        assert_eq!(DocPlace::new(true, "", "Job states"), None);
        assert_eq!(DocPlace::new(false, "states.md", "  "), None);
        assert_eq!(DocPlace::new(true, "states.md", "Job\tstates"), None);
    }
}
