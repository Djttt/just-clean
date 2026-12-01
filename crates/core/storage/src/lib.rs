//! 磁盘和空间分析 (Claude.md §6.2)。
//!
//! Sprint 0 范围：枚举挂载点并读取容量信息（F01 磁盘空间分析的数据源）。

use serde::{Deserialize, Serialize};

/// One mounted volume. Field names mirror the `disks` table (Claude.md §5.3).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DiskInfo {
    /// e.g. `/`, `/home`, `C:\` (platform-native text).
    pub mount_point: String,
    /// Volume label when the platform provides one.
    pub volume_name: Option<String>,
    /// Filesystem name, e.g. `ext4`, `apfs`, `ntfs`.
    pub filesystem: String,
    pub total_bytes: u64,
    pub available_bytes: u64,
    pub used_bytes: u64,
    /// `linux` / `macos` / `windows` (std::env::consts::OS).
    pub platform: String,
}

impl DiskInfo {
    /// Usage ratio in `0.0..=1.0`; 0.0 for zero-capacity volumes.
    pub fn used_fraction(&self) -> f64 {
        if self.total_bytes == 0 {
            0.0
        } else {
            self.used_bytes as f64 / self.total_bytes as f64
        }
    }
}

/// Enumerate mounted disks with capacity information.
///
/// Virtual/pseudo filesystems (tmpfs, squashfs, …) are included as-is;
/// filtering by product policy happens in the rules layer, not here.
pub fn get_disk_infos() -> Vec<DiskInfo> {
    platform_from_os(std::env::consts::OS)
}

/// Split out for testability (`std::env::consts::OS` is compile-time).
fn platform_from_os(os: &str) -> Vec<DiskInfo> {
    sysinfo::Disks::new_with_refreshed_list()
        .iter()
        .map(|d| {
            let total = d.total_space();
            let available = d.available_space();
            let name = d.name().to_string_lossy().trim().to_string();
            DiskInfo {
                mount_point: d.mount_point().to_string_lossy().into_owned(),
                volume_name: (!name.is_empty()).then_some(name),
                filesystem: d.file_system().to_string_lossy().into_owned(),
                total_bytes: total,
                available_bytes: available,
                used_bytes: total.saturating_sub(available),
                platform: os.to_string(),
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lists_at_least_one_mount_with_consistent_sizes() {
        let disks = get_disk_infos();
        assert!(!disks.is_empty(), "expected at least one mounted disk");
        for d in &disks {
            assert!(!d.mount_point.is_empty());
            assert!(d.used_bytes <= d.total_bytes, "{d:?}");
            assert!(d.used_fraction() <= 1.0);
        }
    }

    #[test]
    fn root_mount_present_on_unix() {
        let disks = get_disk_infos();
        if cfg!(unix) {
            assert!(
                disks.iter().any(|d| d.mount_point == "/"),
                "no root mount in {disks:?}"
            );
        }
    }

    #[test]
    fn used_fraction_edge_cases() {
        let zero = DiskInfo {
            total_bytes: 0,
            available_bytes: 0,
            used_bytes: 0,
            mount_point: "/x".into(),
            volume_name: None,
            filesystem: "test".into(),
            platform: "test".into(),
        };
        assert_eq!(zero.used_fraction(), 0.0);
    }
}
