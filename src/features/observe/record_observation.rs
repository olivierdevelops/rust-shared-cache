use super::ports::{Clock, ObservationStore};
use crate::domain::{DuplicationReport, Observation, ObservationId};

// vhco:usecase observe.record_observation(project: String, report: DuplicationReport) -> ObservationId needs ObservationStore, Clock
// vhco:label Record an observation
// vhco:about Persists one project's report so duplication can later be aggregated across the whole machine.
pub fn record_observation(
    project: &str,
    report: &DuplicationReport,
    store: &dyn ObservationStore,
    clock: &dyn Clock,
) -> Result<ObservationId, String> {
    // vhco:todo persist-report -- stamp the report with the current time and project identity, hand it to the store, return the new id
    let observation = Observation {
        id: ObservationId { value: 0 },
        project: project.to_string(),
        observed_at: clock.now_unix(),
        report: report.clone(),
    };
    store.insert(&observation)
}
