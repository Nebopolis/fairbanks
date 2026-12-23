use fair_lang::LayerName;
use fair_layer::LayerError;
use fair_propagate::PropagateError;

/// Every error fair-schedule returns.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ScheduleError(pub(crate) ScheduleFault);

/// Why scheduling failed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum ScheduleFault {
    /// A stage's work or the record did not read.
    Propagate(PropagateError),
    /// A layer's order failed.
    Layer(LayerName, LayerError),
}

fair_base::error!(ScheduleError(ScheduleFault): fair_lang::FindingCites {
    ScheduleFault::Propagate(error) => [source(error)],
    ScheduleFault::Layer(layer, error) => ["layer ", cite(layer), ": ", source(error)],
});

/// A wrapped propagation's or layer's failure as theirs is.
impl fair_base::Fails for ScheduleError {
    fn failure(&self) -> fair_base::Failure {
        match &self.0 {
            ScheduleFault::Propagate(error) => error.failure(),
            ScheduleFault::Layer(_, error) => error.failure(),
        }
    }
}

impl From<PropagateError> for ScheduleError {
    fn from(error: PropagateError) -> ScheduleError {
        ScheduleError(ScheduleFault::Propagate(error))
    }
}
