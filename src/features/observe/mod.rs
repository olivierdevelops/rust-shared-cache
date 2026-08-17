pub mod analyze_duplication;
pub mod collect_artifacts;
pub mod hash_artifacts;
pub mod ports;
pub mod record_observation;
pub mod summarize_machine;

pub use analyze_duplication::analyze_duplication;
pub use collect_artifacts::{collect_artifacts, Collected};
pub use hash_artifacts::hash_artifacts;
pub use ports::{ArtifactLister, Clock, ContentHasher, ObservationStore};
pub use record_observation::record_observation;
pub use summarize_machine::summarize_machine;
