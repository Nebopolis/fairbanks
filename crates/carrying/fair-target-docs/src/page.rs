use fair_base::{NodeKey, RepoPath};
use fair_layer::{LayerError, Over};

/// The outline's file in the page's part of the kept folder.
static OUTLINE: RepoPath = fair_base::fixed!(RepoPath, "outline.md");

/// A page deliverable: its key, its Markdown file and its outline. Only [`Page::of`] makes one, from the one Markdown file the deliverable ships.
#[derive(Clone, Debug)]
pub(crate) struct Page {
    key: NodeKey,
    file: RepoPath,
    outline: RepoPath,
    about: String,
}

impl Page {
    /// The page `over` holds, which ships `file`.
    pub(crate) fn of(over: &Over<'_>, file: &RepoPath) -> Page {
        let about = over.deliverable().text(&crate::target::ABOUT).to_owned();
        Page {
            key: over.deliverable().key,
            file: file.clone(),
            outline: over.kept().join(&OUTLINE),
            about,
        }
    }

    /// What the page is for, as its `about` field states, or empty.
    pub(crate) fn about(&self) -> &str {
        &self.about
    }

    /// The page's file.
    pub(crate) fn file(&self) -> &RepoPath {
        &self.file
    }

    /// The deliverable's key.
    pub(crate) fn key(&self) -> NodeKey {
        self.key
    }

    /// Its outline, `.fair/docs/KEY/document/outline.md`.
    pub(crate) fn outline(&self) -> &RepoPath {
        &self.outline
    }
}

/// The text of a page or its outline as the tree holds it, the target's one read of a Markdown file it writes, and the one print of one it writes.
pub(crate) struct PageText(pub(crate) String);

impl fair_form::Format for PageText {
    type Fault = LayerError;

    fn read(raw: fair_form::Raw<'_>) -> Result<PageText, LayerError> {
        Ok(PageText(raw.text()?.to_owned()))
    }
}

impl fair_form::Print for PageText {
    fn print(&self, out: &mut fair_form::Printer<'_>) -> std::io::Result<()> {
        out.text(&self.0);
        Ok(())
    }
}

/// The text of the page or outline at `path` of `files`; none where there is none.
pub(crate) fn page_text(
    files: &dyn fair_base::Files,
    path: &RepoPath,
) -> Result<Option<String>, LayerError> {
    use fair_base::FilesAs as _;
    Ok((files.read_as::<PageText>(path)?)
        .present()?
        .map(|PageText(text)| text))
}
