use std::cmp::Ordering;
use std::collections::BTreeSet;
use std::fmt;
use std::hash::{Hash, Hasher};
use std::sync::Arc;

use fair_base::{NodeKey, RepoDir, RepoPath, StatedFinding, Word};
use fair_lang::{Design, FindingCites, KindName, LayerName};

use crate::engine::AnyLayer;
use crate::{AuditPolicy, ChangeId, Gone, LayerError, LayerFacts, Noted, Runs};

/// A stage named by its deliverable's key and its layer's name, as saved files and the wire hold it: `KEY/layer`.
#[derive(
    Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, fair_base::Spelled, fair_base::Leaf,
)]
#[spelled(sep = "/", what = "stage")]
pub struct StageKey {
    /// The deliverable's key.
    pub deliverable: NodeKey,
    /// The layer's name.
    pub layer: LayerName,
}

/// One layer of a kind in use: its implementation, its kind's name, its kind's kept folder and its place among its kind's layers. Only [`crate::engine::InUse`] makes one, so every value of it is a layer in use.
#[derive(Clone)]
pub struct LayerInUse(Arc<LayerData>);

struct LayerData {
    layer: Arc<dyn AnyLayer>,
    kind: KindName,
    kept: RepoDir,
    rank: usize,
}

impl LayerInUse {
    /// Builds one layer handle for a kind in use.
    pub(crate) fn new(
        layer: Arc<dyn AnyLayer>,
        kind: KindName,
        kept: RepoDir,
        rank: usize,
    ) -> LayerInUse {
        LayerInUse(Arc::new(LayerData {
            layer,
            kind,
            kept,
            rank,
        }))
    }

    /// Its name, unique among the layers in use.
    #[must_use]
    pub fn name(&self) -> &LayerName {
        &self.0.layer.facts().name
    }

    /// Its facts.
    #[must_use]
    pub fn facts(&self) -> &LayerFacts {
        self.0.layer.facts()
    }

    /// How it runs: as a pass where it decides as one, else planned.
    #[must_use]
    pub fn runs(&self) -> Runs {
        self.0.layer.runs()
    }

    /// Whether it carries its outputs back to the design.
    #[must_use]
    pub fn carries_back(&self) -> bool {
        self.0.layer.carries_back()
    }

    /// Whether its layer reports units referring to moved shapes.
    #[must_use]
    pub fn tracks_referrers(&self) -> bool {
        self.0.layer.tracks_referrers()
    }

    /// Post-carry adversarial audit policy for this layer, or `None` when it does not audit.
    #[must_use]
    pub fn audit_policy(&self) -> Option<AuditPolicy> {
        self.0.layer.audit_policy()
    }

    /// Whether its layer supports post-carry adversarial critic + consolidator auditing.
    #[must_use]
    pub fn has_audits(&self) -> bool {
        self.audit_policy().is_some()
    }

    /// The name of the kind whose layers hold it.
    #[must_use]
    pub fn kind(&self) -> &KindName {
        &self.0.kind
    }

    /// Its place among its kind's layers in the order they run.
    #[must_use]
    pub fn rank(&self) -> usize {
        self.0.rank
    }

    /// The part of the stage over `deliverable` in its kind's kept folder, `.fair/NAME/KEY/LAYER/`.
    pub(crate) fn kept_of(&self, deliverable: NodeKey) -> RepoDir {
        let part = self.0.kept.below(&RepoDir::from(&deliverable));
        crate::over::stage_part(&part, self.name())
    }

    /// The rows it opens of `gone`, a stage whose deliverable the landed design lacks.
    pub(crate) fn removed(&self, gone: &Gone<'_>) -> Result<Vec<Noted>, LayerError> {
        self.0.layer.removed(gone)
    }

    /// What it finds of `design` as a whole, whether or not a deliverable of its kind is declared.
    pub(crate) fn check_design(&self, design: &Design) -> Vec<StatedFinding<FindingCites>> {
        self.0.layer.check_design(design)
    }
}

impl fmt::Debug for LayerInUse {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_tuple("LayerInUse").field(self.name()).finish()
    }
}

impl fmt::Display for LayerInUse {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Display::fmt(self.name(), f)
    }
}

impl Word for LayerInUse {
    fn word(&self) -> impl fmt::Display + '_ {
        self.name().word()
    }
}

impl PartialEq for LayerInUse {
    fn eq(&self, other: &LayerInUse) -> bool {
        self.name() == other.name()
    }
}

impl Eq for LayerInUse {}

impl PartialOrd for LayerInUse {
    fn partial_cmp(&self, other: &LayerInUse) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for LayerInUse {
    fn cmp(&self, other: &LayerInUse) -> Ordering {
        self.name().cmp(other.name())
    }
}

impl Hash for LayerInUse {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.name().hash(state);
    }
}

/// A layer's stage over one deliverable: the deliverable's key, and the layer, one of its kind's. A revision keeps each stage by it, and a layer's work, its tiles, what the carry record holds of it and a seat are kept by it, so each follows a rename of the deliverable's folder.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Stage {
    /// The deliverable's key.
    pub deliverable: NodeKey,
    /// The layer.
    pub layer: LayerInUse,
}

impl Stage {
    /// Its persisted and wire key, `KEY/layer`.
    #[must_use]
    pub fn key(&self) -> StageKey {
        StageKey {
            deliverable: self.deliverable,
            layer: self.layer.name().clone(),
        }
    }

    /// Its part in its kind's kept folder, `.fair/NAME/KEY/LAYER/`: the one part under the shared folder the engine lets the stage write, and the part a land removes with the stage.
    #[must_use]
    pub fn kept(&self) -> RepoDir {
        self.layer.kept_of(self.deliverable)
    }

    /// The rows its layer opens of this stage, whose deliverable the landed design lacks, as `change` lands and leaves its outputs `left`.
    ///
    /// # Errors
    /// The layer fails.
    pub fn removed(
        &self,
        change: ChangeId,
        left: &BTreeSet<RepoPath>,
    ) -> Result<Vec<Noted>, LayerError> {
        self.layer.removed(&Gone::new(change, left))
    }
}

impl fmt::Display for Stage {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}/{}", self.deliverable, self.layer)
    }
}

impl Word for Stage {
    fn word(&self) -> impl fmt::Display + '_ {
        fmt::from_fn(move |f| write!(f, "{}/{}", self.deliverable.word(), self.layer.word()))
    }
}
