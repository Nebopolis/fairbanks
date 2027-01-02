use std::sync::Arc;

use fair_base::NamedPath;
use fair_layer::engine::InUse;
use fair_layer::{RowKind, Target};
use fair_os::Runner;

use crate::{PropagateError, RowKinds};
use fair_lang::Kinds;

/// The kinds of deliverable the targets in use declare, as the contract's edge reads and checks them beside the engine's own kinds of rows and files and those the host raises.
#[derive(Clone)]
pub struct Layers {
    in_use: Arc<InUse>,
}

impl Layers {
    /// The kinds of `targets`, in order, with `raised`, the kinds of rows the host raises.
    ///
    /// # Errors
    /// The contract's edge refuses the kinds (`InUse::new`).
    pub fn new(
        targets: &[Box<dyn Target>],
        raised: &[&'static RowKind],
    ) -> Result<Layers, PropagateError> {
        let declared = targets.iter().flat_map(|target| target.kinds()).collect();
        let derived = targets.iter().flat_map(|target| target.derived()).collect();
        let mut own: Vec<&'static RowKind> = crate::rows::kinds::ALL.to_vec();
        own.extend(raised.iter().copied());
        let shared = crate::engine_files().map(NamedPath::from);
        let in_use = InUse::new(declared, derived, &own, &shared)
            .map_err(|error| PropagateError(crate::PropagateFailed::Declared(error)))?;
        Ok(Layers {
            in_use: Arc::new(in_use),
        })
    }

    /// The same kinds for a project whose checks this machine gives the environment `env`.
    #[must_use]
    pub fn with_check_env(&self, env: &[(String, String)]) -> Layers {
        Layers {
            in_use: Arc::new(self.in_use.with_check_env(env)),
        }
    }

    /// The same kinds for a project whose checks `runner` runs.
    #[must_use]
    pub fn with_check_runner(&self, runner: Arc<dyn Runner>) -> Layers {
        Layers {
            in_use: Arc::new(self.in_use.with_check_runner(runner)),
        }
    }

    /// The same kinds for a host that works on the deliverables `active` names, all where none.
    #[must_use]
    pub fn with_active(&self, active: Option<&fair_layer::Active>) -> Layers {
        Layers {
            in_use: Arc::new(self.in_use.with_active(active)),
        }
    }

    /// The kinds in use as the contract's edge read them: the one way to a layer, and to a revision's stages. A job's checks hold them too, for the design check.
    #[must_use]
    pub fn in_use(&self) -> &Arc<InUse> {
        &self.in_use
    }

    /// The kinds as the language loads over them, which a repository reads designs over.
    #[must_use]
    pub fn kinds(&self) -> &Kinds {
        self.in_use.language()
    }

    /// The kinds of rows: the engine's own, then those the host raises, then those the kinds declare.
    #[must_use]
    pub fn row_kinds(&self) -> RowKinds {
        RowKinds::of(self.in_use.rows().to_vec())
    }
}
