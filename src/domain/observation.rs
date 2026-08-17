use super::duplication::DuplicationReport;
use serde::{Deserialize, Serialize};

// vhco:domain ObservationId { value: i64 }
// vhco:about Identifies one recorded observation in the store.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct ObservationId {
    pub value: i64,
}

// vhco:domain Observation { id: ObservationId; project: String; observed_at: i64; report: DuplicationReport }
// vhco:about One project's report, stamped with a time and identity so observations can be aggregated machine-wide.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Observation {
    pub id: ObservationId,
    pub project: String,
    pub observed_at: i64,
    pub report: DuplicationReport,
}
