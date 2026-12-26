use fair_lang::LayerName;
use fair_layer::LayerError;
use fair_project::ProjectError;

/// Every error fair-propagate returns.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PropagateError(pub(crate) PropagateFailed);

/// Why propagation failed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum PropagateFailed {
    /// A layer failed.
    Layer(LayerName, LayerError),
    /// The contract's edge refuses the targets' kinds.
    Declared(LayerError),
    /// The project does not read.
    Project(ProjectError),
    /// A line of the carry record does not read.
    Record {
        /// Its number.
        line: usize,
        /// What is wrong.
        fault: RecordFault,
    },
    /// The file of open rows does not declare `# fair-findings 1` on line 1.
    FindingsVersion,
}

/// What is wrong with a line of the carry record.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum RecordFault {
    /// Line 1 does not declare `# fair-carry 2`.
    Version,
    /// It has the wrong number of cells.
    Cells,
    /// It names a layer no target in use provides.
    Layer,
    /// Its unit key does not read.
    Unit,
    /// Its digest does not read.
    Digest,
    /// Its path or blob does not read.
    Output,
    /// An agreement does not read or its node is repeated.
    Agreement,
}

// Each record fault has its own row: RecordFault has no Display to cite.
fair_base::error!(PropagateError(PropagateFailed): fair_lang::FindingCites {
    PropagateFailed::Layer(layer, error) => ["layer ", cite(layer), ": ", source(error)],
    PropagateFailed::Declared(error) => [source(error)],
    PropagateFailed::Project(error) => [source(error)],
    PropagateFailed::FindingsVersion => [
        "line 1 of the findings file must be `# fair-findings 1` (exact version match required)",
    ],
    PropagateFailed::Record { line, fault: RecordFault::Version } => [
        "line ", text(line), " of the carry record must be `# fair-carry 2` (exact version match required)",
    ],
    PropagateFailed::Record { line, fault: RecordFault::Cells } => [
        "line ", text(line), " of the carry record has the wrong number of cells",
    ],
    PropagateFailed::Record { line, fault: RecordFault::Layer } => [
        "line ", text(line), " of the carry record names a layer no target in use provides",
    ],
    PropagateFailed::Record { line, fault: RecordFault::Unit } => [
        "line ", text(line), " of the carry record names no unit",
    ],
    PropagateFailed::Record { line, fault: RecordFault::Digest } => [
        "line ", text(line), " of the carry record holds no digest",
    ],
    PropagateFailed::Record { line, fault: RecordFault::Output } => [
        "line ", text(line), " of the carry record holds no path or blob",
    ],
    PropagateFailed::Record { line, fault: RecordFault::Agreement } => [
        "line ", text(line), " of the carry record holds an invalid or repeated agreement",
    ],
});

/// A wrapped layer's, edge's or project's failure as theirs is, and a carry record that does not read is the engine's own.
impl fair_base::Fails for PropagateError {
    fn failure(&self) -> fair_base::Failure {
        match &self.0 {
            PropagateFailed::Layer(_, error) | PropagateFailed::Declared(error) => error.failure(),
            PropagateFailed::Project(error) => error.failure(),
            PropagateFailed::Record { .. } | PropagateFailed::FindingsVersion => {
                fair_base::Failure::BROKEN
            }
        }
    }
}

impl From<ProjectError> for PropagateError {
    fn from(error: ProjectError) -> PropagateError {
        PropagateError(PropagateFailed::Project(error))
    }
}
