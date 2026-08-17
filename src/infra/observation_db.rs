use crate::domain::{Observation, ObservationId};
use crate::features::observe::ObservationStore;
use rusqlite::Connection;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

// vhco:infra ObservationDb -- SQLite record of past observations
// vhco:db store and read duplication observations
// vhco:file create the observation database under the user cache directory
pub struct ObservationDb {
    connection: Mutex<Connection>,
}

impl ObservationDb {
    /// The store is an index, not authority: if it is lost, observing again
    /// rebuilds it. So opening always creates the schema if absent.
    pub fn open(path: &Path) -> Result<Self, String> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
        let connection = Connection::open(path).map_err(|e| e.to_string())?;
        connection
            .execute_batch(
                "CREATE TABLE IF NOT EXISTS observations (
                     id           INTEGER PRIMARY KEY AUTOINCREMENT,
                     project      TEXT    NOT NULL,
                     observed_at  INTEGER NOT NULL,
                     report_json  TEXT    NOT NULL
                 );
                 CREATE INDEX IF NOT EXISTS observations_project
                     ON observations(project, observed_at);",
            )
            .map_err(|e| e.to_string())?;
        Ok(ObservationDb {
            connection: Mutex::new(connection),
        })
    }

    /// Default location, platform-appropriate per the specification's §10.
    pub fn default_path() -> PathBuf {
        let base = std::env::var_os("XDG_CACHE_HOME")
            .map(PathBuf::from)
            .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".cache")))
            .unwrap_or_else(|| PathBuf::from("."));
        base.join("rust-cache").join("observations.sqlite")
    }
}

impl ObservationStore for ObservationDb {
    fn insert(&self, observation: &Observation) -> Result<ObservationId, String> {
        let report_json = serde_json::to_string(&observation.report).map_err(|e| e.to_string())?;
        let connection = self.connection.lock().map_err(|e| e.to_string())?;
        connection
            .execute(
                "INSERT INTO observations (project, observed_at, report_json)
                 VALUES (?1, ?2, ?3)",
                rusqlite::params![observation.project, observation.observed_at, report_json],
            )
            .map_err(|e| e.to_string())?;
        Ok(ObservationId {
            value: connection.last_insert_rowid(),
        })
    }

    fn all(&self) -> Result<Vec<Observation>, String> {
        let connection = self.connection.lock().map_err(|e| e.to_string())?;
        let mut statement = connection
            .prepare("SELECT id, project, observed_at, report_json FROM observations")
            .map_err(|e| e.to_string())?;
        let rows = statement
            .query_map([], |row| {
                let id: i64 = row.get(0)?;
                let project: String = row.get(1)?;
                let observed_at: i64 = row.get(2)?;
                let report_json: String = row.get(3)?;
                Ok((id, project, observed_at, report_json))
            })
            .map_err(|e| e.to_string())?;

        let mut observations = Vec::new();
        for row in rows {
            let (id, project, observed_at, report_json) = row.map_err(|e| e.to_string())?;
            // A row whose JSON no longer parses is skipped, not fatal: the store
            // is an index and a stale schema must never block a build.
            if let Ok(report) = serde_json::from_str(&report_json) {
                observations.push(Observation {
                    id: ObservationId { value: id },
                    project,
                    observed_at,
                    report,
                });
            }
        }
        Ok(observations)
    }
}
