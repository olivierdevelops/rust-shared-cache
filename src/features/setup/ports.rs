use crate::domain::ConfigError;
use std::path::Path;

// vhco:port CargoConfig { path() -> PathBuf; read() -> Result<Option<String>, ConfigError>; write_wrapper(Option<String>) -> Result<(), ConfigError> }
// vhco:about The user-level Cargo config, seen only through the one key this tool owns: `build.rustc-wrapper`. A write keeps every other byte, backs the file up first and replaces it atomically; any error leaves it unchanged (PROP-2026-0009 IO-01, IO-02).
pub trait CargoConfig {
    fn path(&self) -> &Path;
    fn read(&self) -> Result<Option<String>, ConfigError>;
    fn write_wrapper(&self, value: Option<&str>) -> Result<(), ConfigError>;
}
