use crate::domain::{CRoute, ConfigEdit, ConfigError};
use crate::features::setup::CargoConfig;
use std::io::Write;
use std::path::{Path, PathBuf};

const KEY: &str = "rustc-wrapper";

// vhco:infra TomlCargoConfig -- reads and edits `build.rustc-wrapper` and the C routing entries of `[env]` in the user-level Cargo config with toml_edit, keeping every other byte
// vhco:about The file is parsed before anything is written; an unparsable file is refused. A write copies the old file to `<path>.rust-shared-cache.bak`, writes a scratch file beside it and renames it into place, so the config is either the old bytes or the new ones.
// vhco:file readwrite `$CARGO_HOME/config.toml` (or legacy `config`), write `<path>.rust-shared-cache.bak` and `<path>.rust-shared-cache-<pid>.tmp`
pub struct TomlCargoConfig {
    path: PathBuf,
}

impl TomlCargoConfig {
    pub fn new(path: PathBuf) -> Self {
        TomlCargoConfig { path }
    }

    /// IO-01: `$CARGO_HOME` (default `$HOME/.cargo`), then `config.toml`; the
    /// legacy `config` only when `config.toml` is absent and it exists.
    pub fn locate() -> Self {
        let home = std::env::var_os("CARGO_HOME")
            .filter(|value| !value.is_empty())
            .map(PathBuf::from)
            .or_else(|| crate::infra::platform::home().map(|home| home.join(".cargo")))
            .unwrap_or_else(|| PathBuf::from(".cargo"));
        let modern = home.join("config.toml");
        let legacy = home.join("config");
        let path = if !modern.exists() && legacy.is_file() {
            legacy
        } else {
            modern
        };
        TomlCargoConfig { path }
    }

    fn document(&self) -> Result<Option<toml_edit::DocumentMut>, ConfigError> {
        let text = match std::fs::read_to_string(&self.path) {
            Ok(text) => text,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
            Err(error) => return Err(ConfigError::Io(error.to_string())),
        };
        text.parse::<toml_edit::DocumentMut>()
            .map(Some)
            .map_err(|error| ConfigError::Unparsable(error.to_string().trim().to_string()))
    }

    fn backup_path(&self) -> PathBuf {
        let mut name = self.path.as_os_str().to_owned();
        name.push(".rust-shared-cache.bak");
        PathBuf::from(name)
    }

    fn scratch_path(&self) -> PathBuf {
        let mut name = self.path.as_os_str().to_owned();
        name.push(format!(".rust-shared-cache-{}.tmp", std::process::id()));
        PathBuf::from(name)
    }

    fn publish(&self, text: &str, mode: u32) -> Result<(), ConfigError> {
        if let Some(parent) = self.path.parent() {
            std::fs::create_dir_all(parent).map_err(|e| ConfigError::Io(e.to_string()))?;
        }
        let scratch = self.scratch_path();
        let _ = std::fs::remove_file(&scratch);
        let written = (|| -> std::io::Result<()> {
            let mut file =
                crate::infra::platform::with_mode(&mut std::fs::OpenOptions::new(), mode)
                    .write(true)
                    .create_new(true)
                    .open(&scratch)?;
            file.write_all(text.as_bytes())?;
            file.sync_all()?;
            // `mode` above is filtered by the umask; set it exactly.
            crate::infra::platform::set_mode(&scratch, mode);
            std::fs::rename(&scratch, &self.path)
        })();
        written.map_err(|error| {
            let _ = std::fs::remove_file(&scratch);
            ConfigError::Io(error.to_string())
        })
    }
}

/// Set `[section] key`, creating the section, or remove it and a section left empty.
fn edit_key(
    document: &mut toml_edit::DocumentMut,
    section: &str,
    key: &str,
    value: Option<&str>,
) -> Result<(), ConfigError> {
    if value.is_some() && document.get(section).is_none() {
        document.insert(section, toml_edit::Item::Table(toml_edit::Table::new()));
    }
    let Some(item) = document.get_mut(section) else {
        return Ok(());
    };
    let table = item
        .as_table_like_mut()
        .ok_or_else(|| ConfigError::NotATable(format!("`{section}` is not a table")))?;
    match value {
        Some(value) => {
            table.insert(key, toml_edit::value(value));
        }
        None => {
            table.remove(key);
            if table.is_empty() {
                document.remove(section);
            }
        }
    }
    Ok(())
}

impl CargoConfig for TomlCargoConfig {
    fn path(&self) -> &Path {
        &self.path
    }

    fn read(&self) -> Result<Option<String>, ConfigError> {
        let Some(document) = self.document()? else {
            return Ok(None);
        };
        let Some(build) = document.get("build") else {
            return Ok(None);
        };
        let Some(table) = build.as_table_like() else {
            return Err(ConfigError::NotATable("`build` is not a table".to_string()));
        };
        match table.get(KEY) {
            None => Ok(None),
            Some(item) => item.as_str().map(|s| Some(s.to_string())).ok_or_else(|| {
                ConfigError::Unparsable("build.rustc-wrapper is not a string".to_string())
            }),
        }
    }

    fn read_c_route(&self) -> Result<CRoute, ConfigError> {
        let Some(document) = self.document()? else {
            return Ok(CRoute::default());
        };
        let Some(env) = document.get("env") else {
            return Ok(CRoute::default());
        };
        let table = env
            .as_table_like()
            .ok_or_else(|| ConfigError::NotATable("`env` is not a table".to_string()))?;
        // Cargo accepts `NAME = "value"` and `NAME = { value = "value", … }`.
        let entry = |name: &str| match table.get(name) {
            None => Ok(None),
            Some(item) => item
                .as_str()
                .or_else(|| item.as_table_like()?.get("value")?.as_str())
                .map(|value| Some(value.to_string()))
                .ok_or_else(|| ConfigError::Unparsable(format!("env.{name} is not a string"))),
        };
        Ok(CRoute {
            host_cc: entry("HOST_CC")?,
            host_cxx: entry("HOST_CXX")?,
            enabled: entry("RUST_CACHE_C")?,
        })
    }

    fn apply(&self, edit: &ConfigEdit) -> Result<(), ConfigError> {
        let existing = self.document()?;
        let existed = existing.is_some();
        let mut document = existing.unwrap_or_default();
        if let Some(wrapper) = &edit.wrapper {
            edit_key(&mut document, "build", KEY, wrapper.as_deref())?;
        }
        for (name, value) in &edit.env {
            edit_key(&mut document, "env", name, value.as_deref())?;
        }

        let mut mode = 0o644;
        if existed {
            mode = std::fs::metadata(&self.path)
                .map(|m| crate::infra::platform::mode_of(&m))
                .unwrap_or(0o644);
            std::fs::copy(&self.path, self.backup_path())
                .map_err(|error| ConfigError::Io(format!("could not back up: {error}")))?;
        }
        self.publish(&document.to_string(), mode)
    }
}
