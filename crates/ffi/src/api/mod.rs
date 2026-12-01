//! The flutter_rust_bridge surface. Every type here must stay FFI-friendly
//! (plain data, `Result<_, String>`); domain types are mapped, not leaked.

use flutter_rust_bridge::frb;

/// Disk overview row (maps `storage::DiskInfo`).
#[frb]
#[derive(Debug, Clone)]
pub struct ApiDiskInfo {
    pub mount_point: String,
    pub volume_name: Option<String>,
    pub filesystem: String,
    pub total_bytes: u64,
    pub available_bytes: u64,
    pub used_bytes: u64,
    pub platform: String,
}

impl From<storage::DiskInfo> for ApiDiskInfo {
    fn from(d: storage::DiskInfo) -> Self {
        Self {
            mount_point: d.mount_point,
            volume_name: d.volume_name,
            filesystem: d.filesystem,
            total_bytes: d.total_bytes,
            available_bytes: d.available_bytes,
            used_bytes: d.used_bytes,
            platform: d.platform,
        }
    }
}

/// List mounted disks — the F01 data source shown on the Flutter dashboard.
pub fn get_disk_infos() -> Vec<ApiDiskInfo> {
    storage::get_disk_infos().into_iter().map(ApiDiskInfo::from).collect()
}

/// Result of opening + migrating the SQLite database.
#[frb]
#[derive(Debug, Clone)]
pub struct ApiDbStatus {
    pub path: String,
    pub schema_version: i64,
    pub tables: i64,
    pub applied_migrations: Vec<i64>,
}

/// Open (creating if needed) the database at `path` and apply migrations.
/// Idempotent: re-running on a migrated database applies nothing.
pub fn init_database(path: String) -> Result<ApiDbStatus, String> {
    let conn = database::open(std::path::Path::new(&path)).map_err(|e| e.to_string())?;
    let applied = database::migrate(&conn).map_err(|e| e.to_string())?;
    let version = database::schema_version(&conn).map_err(|e| e.to_string())?;
    let tables = database::table_count(&conn).map_err(|e| e.to_string())?;
    Ok(ApiDbStatus {
        path,
        schema_version: version,
        tables: tables as i64,
        applied_migrations: applied,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn disk_infos_available_via_ffi_surface() {
        let disks = get_disk_infos();
        assert!(!disks.is_empty());
        assert!(disks.iter().all(|d| d.used_bytes <= d.total_bytes));
    }

    #[test]
    fn init_database_end_to_end() {
        let dir = std::env::temp_dir().join(format!("jc-ffi-{}", line!()));
        let path = dir.join("spacepilot.db").to_string_lossy().into_owned();

        let first = init_database(path.clone()).unwrap();
        assert_eq!(first.schema_version, database::SCHEMA_VERSION);
        assert_eq!(first.applied_migrations, vec![1]);
        assert_eq!(first.tables, 15);

        let second = init_database(path.clone()).unwrap();
        assert!(second.applied_migrations.is_empty());
        assert_eq!(second.tables, 15);

        std::fs::remove_dir_all(&dir).unwrap();
    }
}
