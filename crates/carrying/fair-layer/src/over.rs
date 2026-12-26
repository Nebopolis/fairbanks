use std::collections::BTreeSet;

use fair_base::{Cell, Files, NodeKey, PartKey, RepoDir, RepoPath};
use fair_code::{CodeFiles, ItemKey};
use fair_lang::{CheckCode, Deliverable, Design, LayerName, Part};
use fair_os::Runner;
use fair_project::ProjectAt;
use fair_ties::{ResolvedRow, TieRole, TieRows as _};

use crate::engine::sealed::CheckRuns;
use crate::{Found, LayerError};

/// One deliverable of a layer's kind at one revision: what every position of the layer reads. Only the engine's face makes one, for a deliverable of the layer's own kind, so a layer reads no deliverable it was not handed and holds no project of its own. What the deliverable ships and its scope the layer is handed once, typed by its kind's declaration ([`crate::Layer::shape`]).
///
/// A layer cannot make one:
///
/// ```compile_fail,E0451
/// fn forged<'a>(
///     at: &'a fair_project::ProjectAt<'a>,
///     deliverable: &'a fair_lang::Deliverable,
///     kept: &'a fair_base::RepoDir,
/// ) -> fair_layer::Over<'a> {
///     fair_layer::Over { at, deliverable, part: kept, kept, found: fair_layer::Found::none(), runs: todo!() }
/// }
/// ```
pub struct Over<'a> {
    at: &'a ProjectAt<'a>,
    deliverable: &'a Deliverable,
    part: &'a RepoDir,
    kept: &'a RepoDir,
    found: &'a Found,
    runs: CheckRuns<'a>,
}

impl<'a> Over<'a> {
    /// `deliverable` at `at`, with its part of its kind's kept folder, `part`, the part of that its reader writes, `kept`, the findings `found` of the settle's check, and `runs`, how this machine runs a check.
    pub(crate) fn new(
        at: &'a ProjectAt<'a>,
        deliverable: &'a Deliverable,
        part: &'a RepoDir,
        kept: &'a RepoDir,
        found: &'a Found,
        runs: CheckRuns<'a>,
    ) -> Over<'a> {
        Over {
            at,
            deliverable,
            part,
            kept,
            found,
            runs,
        }
    }

    /// The lines of the findings of the check on `node` whose code one of `shows` takes, in sorted order: none where no check ran.
    pub fn found(
        &self,
        node: NodeKey,
        shows: &'a BTreeSet<CheckCode>,
    ) -> impl Iterator<Item = &'a str> + use<'a> {
        self.found.lines(node, shows)
    }

    /// The environment this machine gives each check of the project, which a program a layer runs itself gets too.
    #[must_use]
    pub fn check_env(&self) -> &'a [(String, String)] {
        self.runs.env
    }

    /// What runs each check of the project, which runs a program a layer runs itself too.
    #[must_use]
    pub fn check_runner(&self) -> &'a dyn Runner {
        self.runs.runner
    }

    /// The deliverable.
    #[must_use]
    pub fn deliverable(&self) -> &'a Deliverable {
        self.deliverable
    }

    /// The design of the revision. Holds on a stage are resolved by the engine and handed one at a time to [`crate::HoldsItems`].
    #[must_use]
    pub fn design(&self) -> &'a Design {
        self.at.design()
    }

    /// The files of the revision, by paths from the repository's top, which [`Files::text`] reads as text.
    ///
    /// A row's file is no path from the top:
    ///
    /// ```compile_fail,E0308
    /// use fair_base::Files as _;
    ///
    /// fn read(over: &fair_layer::Over<'_>, row: &fair_ties::Tie) {
    ///     let _ = over.files().text(&row.file().unwrap().path);
    /// }
    /// ```
    #[must_use]
    pub fn files(&self) -> &'a dyn Files {
        self.at.files()
    }

    /// The design's nodes in the deliverable's scope, in the design's order, each a node's part: the one rule of which nodes are the deliverable's own, whether held by folder or named in `covers`.
    pub fn nodes(&self) -> impl Iterator<Item = &'a Part> + use<'a> {
        let design = self.design();
        let deliverable = self.deliverable;
        (design.parts().iter()).filter(move |part| design.holds_part(deliverable, part))
    }

    /// Whether `node` is one of [`Over::nodes`].
    #[must_use]
    pub fn holds_node(&self, node: NodeKey) -> bool {
        (self.design().part(&PartKey::Section(node)))
            .is_some_and(|part| self.design().holds_part(self.deliverable, part))
    }

    /// The stage's own part of its kind's kept folder, `FOLDER/KEY/LAYER/`, the one part of the shared folder the engine lets its positions write.
    #[must_use]
    pub fn kept(&self) -> &'a RepoDir {
        self.kept
    }

    /// The part of the deliverable's stage of `layer`, another layer of its kind, `.fair/FOLDER/KEY/LAYER/`, which the stage reads and the engine refuses it to write.
    #[must_use]
    pub fn kept_of(&self, layer: &LayerName) -> RepoDir {
        stage_part(self.part, layer)
    }

    /// The resolved ties of this revision, including the crates a deliverable uses by path.
    ///
    /// # Errors
    /// A file a row names does not read.
    pub fn ties(&self) -> Result<&'a fair_ties::TiesAt, LayerError> {
        Ok(self.at.ties_at()?)
    }

    /// The deliverable's rows of the revision's ties, each resolved once against the design and the revision's one reading of its code: the rows of the deliverable, whatever their role ([`Tie::is_of`]). The one read of the rows; which of them stale the layer's units is the roles its facts read.
    ///
    /// # Errors
    /// A file a row names does not read.
    pub fn rows(&self) -> Result<impl Iterator<Item = ResolvedRow<'a>> + use<'a>, LayerError> {
        Ok(self.ties()?.of_deliverable(self.deliverable.key))
    }

    /// The rows of `role` among [`Over::rows`].
    ///
    /// # Errors
    /// A file a row names does not read.
    pub fn rows_of(
        &self,
        role: TieRole,
    ) -> Result<impl Iterator<Item = ResolvedRow<'a>> + use<'a>, LayerError> {
        Ok(self.rows()?.filter(move |row| row.tie().role() == role))
    }

    /// The rows of `role` belonging to `deliverable` in the revision's ties.
    ///
    /// # Errors
    /// A file a row names does not read.
    pub fn deliverable_rows_of(
        &self,
        deliverable: NodeKey,
        role: TieRole,
    ) -> Result<impl Iterator<Item = ResolvedRow<'a>> + use<'a>, LayerError> {
        Ok((self.ties()?.of_deliverable(deliverable)).filter(move |row| row.tie().role() == role))
    }

    /// The rows of `node` among [`Over::rows`], read by the node.
    ///
    /// # Errors
    /// A file a row names does not read.
    pub fn of_node(
        &self,
        node: NodeKey,
    ) -> Result<impl Iterator<Item = ResolvedRow<'a>> + use<'a>, LayerError> {
        let deliverable = self.deliverable.key;
        Ok((self.ties()?.of_node(node)).filter(move |row| row.tie().is_of(deliverable)))
    }

    /// The rows among [`Over::rows`] whose item resolved to the source item of `key`, however each spells it.
    ///
    /// # Errors
    /// A file a row names does not read.
    pub fn of_item<'k>(
        &self,
        key: &'k ItemKey,
    ) -> Result<impl Iterator<Item = ResolvedRow<'a>> + use<'a, 'k>, LayerError> {
        let deliverable = self.deliverable.key;
        Ok((self.ties()?.of_item(key)).filter(move |row| row.tie().is_of(deliverable)))
    }

    /// Every row of `node`, of any deliverable or none, whatever its role.
    ///
    /// # Errors
    /// A file a row names does not read.
    pub fn node_rows(
        &self,
        node: NodeKey,
    ) -> Result<impl Iterator<Item = ResolvedRow<'a>> + use<'a>, LayerError> {
        Ok(self.ties()?.of_node(node))
    }

    /// The code rows of `node`, of any deliverable, each with the path of its code file and resolved against the revision's one reading of its code: what a reader of the node's code needs written.
    ///
    /// # Errors
    /// A file a row names does not read.
    pub fn code_rows(
        &self,
        node: NodeKey,
    ) -> Result<impl Iterator<Item = (&'a RepoPath, ResolvedRow<'a>)> + use<'a>, LayerError> {
        Ok((self.ties()?.of_node(node)).filter_map(|row| Some((row.code_path()?, row))))
    }

    /// The deliverable's page rows, each node with its section's heading.
    ///
    /// # Errors
    /// A file a row names does not read.
    pub fn pages(&self) -> Result<Vec<(NodeKey, &'a Cell)>, LayerError> {
        Ok(self.ties()?.pages_of(self.deliverable.key).collect())
    }

    /// The deliverable's page rows as a land that places them from `pages` and `headings` would leave them ([`crate::TiesOf::place_pages`]), each node with its heading. Nothing is written.
    #[must_use]
    pub fn pages_placed(
        &self,
        pages: &[(NodeKey, Cell)],
        headings: Option<&[Cell]>,
    ) -> Vec<(NodeKey, Cell)> {
        let mut trial = self.at.editing();
        trial.place_pages(self.deliverable.key, pages, headings);
        (trial.pages_of(self.deliverable.key))
            .map(|(node, heading)| (node, heading.clone()))
            .collect()
    }

    /// The revision's one reading of its code, by paths from the repository's top.
    #[must_use]
    pub fn reading(&self) -> &'a CodeFiles {
        self.at.reading()
    }

    /// The directory of the git submodule the folder `dir` lies in, the innermost where submodules nest; `None` where it lies in none.
    ///
    /// # Errors
    /// Git fails, or `dir` lies in a submodule whose commit no repository here holds.
    pub fn submodule(&self, dir: &RepoDir) -> Result<Option<RepoDir>, LayerError> {
        Ok(self.at.submodule(dir)?)
    }

    /// The notes a view of the design shows under each node, as the revision's ties give them.
    #[must_use]
    pub fn notes(&self) -> fair_lang::Notes {
        self.at.notes()
    }
}

/// The part of the stage of `layer` in `part`, a deliverable's part of its kind's kept folder: the one place a stage's part is named.
pub(crate) fn stage_part(part: &RepoDir, layer: &LayerName) -> RepoDir {
    part.below(&RepoDir::from(layer.name()))
}
