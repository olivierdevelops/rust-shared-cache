// vhco:domain ObserveError { message: String }
// vhco:about Every way observation can fail. The observer is inert by design, so these are all reported, never fatal to a user's build.
#[derive(Debug, thiserror::Error)]
pub enum ObserveError {
    #[error("cargo build failed with exit code {0}")]
    CargoFailed(i32),
    #[error("could not run cargo: {0}")]
    CargoUnavailable(String),
    #[error("observation store error: {0}")]
    Store(String),
    #[error("io error: {0}")]
    Io(String),
}
