pub mod artifact;
pub mod cargo_message;
pub mod duplication;
pub mod error;
pub mod observation;

pub use artifact::{
    ArtifactKind, ArtifactRef, ContentHash, FileIdentity, HashedArtifact, HashedFile,
};
pub use cargo_message::CargoMessage;
pub use duplication::{
    ContentFingerprint, DuplicationReport, KindBreakdown, MachineSummary, PackageDuplication,
};
pub use error::ObserveError;
pub use observation::{Observation, ObservationId};
