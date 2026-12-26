use crate::domain::{CRoute, ConfigEdit, ConfigError};
use std::path::Path;

// vhco:port CargoConfig { path() -> PathBuf; read() -> Result<Option<String>, ConfigError>; read_c_route() -> Result<CRoute, ConfigError>; apply(ConfigEdit) -> Result<(), ConfigError> }
// vhco:about The user-level Cargo config, seen only through the keys this tool owns: `build.rustc-wrapper`, and HOST_CC, HOST_CXX and RUST_CACHE_C in `[env]`. A write keeps every other byte, backs the file up first and replaces it atomically; any error leaves it unchanged (PROP-2026-0009 IO-01, IO-02; PROP-2026-0022 API-05).
pub trait CargoConfig {
    fn path(&self) -> &Path;
    fn read(&self) -> Result<Option<String>, ConfigError>;
    fn read_c_route(&self) -> Result<CRoute, ConfigError>;
    fn apply(&self, edit: &ConfigEdit) -> Result<(), ConfigError>;
}
