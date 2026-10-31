use std::fs;
use std::path::Path;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SysctlResult {
    pub key: String,
    pub target_value: String,
    pub applied: bool,
    pub error: Option<String>,
}

pub struct SysctlOptimizer;

impl SysctlOptimizer {
    /// Kernel parameters for zero-thrash, ultra-low latency desktop responsiveness
    const SYSCTL_PARAMS: &'static [(&'static str, &'static str, &'static str)] = &[
        // (sysctl key, procfs relative path, value)
        ("vm.swappiness", "vm/swappiness", "15"),
        ("vm.vfs_cache_pressure", "vm/vfs_cache_pressure", "50"),
        ("vm.dirty_background_ratio", "vm/dirty_background_ratio", "5"),
        ("vm.dirty_ratio", "vm/dirty_ratio", "10"),
        ("vm.watermark_boost_factor", "vm/watermark_boost_factor", "0"),
        ("vm.watermark_scale_factor", "vm/watermark_scale_factor", "150"),
        ("vm.page-cluster", "vm/page-cluster", "0"),
        ("vm.compaction_proactiveness", "vm/compaction_proactiveness", "0"),
        ("kernel.split_lock_mitigate", "kernel/split_lock_mitigate", "0"),
        ("kernel.sysrq", "kernel/sysrq", "1"),
        ("net.ipv4.tcp_fastopen", "net/ipv4/tcp_fastopen", "3"),
        ("net.ipv4.tcp_tw_reuse", "net/ipv4/tcp_tw_reuse", "1"),
        ("net.core.netdev_max_backlog", "net/core/netdev_max_backlog", "16384"),
        ("fs.inotify.max_user_watches", "fs/inotify/max_user_watches", "524288"),
        ("fs.inotify.max_user_instances", "fs/inotify/max_user_instances", "1024"),
    ];

    pub fn apply_all() -> Vec<SysctlResult> {
        let mut results = Vec::new();
        let proc_sys = Path::new("/proc/sys");

        for (key, rel_path, val) in Self::SYSCTL_PARAMS {
            let full_path = proc_sys.join(rel_path);
            let (applied, error) = match fs::write(&full_path, val.as_bytes()) {
                Ok(_) => (true, None),
                Err(e) => (false, Some(e.to_string())),
            };
            results.push(SysctlResult {
                key: key.to_string(),
                target_value: val.to_string(),
                applied,
                error,
            });
        }

        // Apply THP madvise
        let thp_enabled = Path::new("/sys/kernel/mm/transparent_hugepage/enabled");
        if thp_enabled.exists() {
            let (applied, error) = match fs::write(thp_enabled, "madvise") {
                Ok(_) => (true, None),
                Err(e) => (false, Some(e.to_string())),
            };
            results.push(SysctlResult {
                key: "thp.enabled".to_string(),
                target_value: "madvise".to_string(),
                applied,
                error,
            });
        }

        let thp_defrag = Path::new("/sys/kernel/mm/transparent_hugepage/defrag");
        if thp_defrag.exists() {
            let (applied, error) = match fs::write(thp_defrag, "defer+madvise") {
                Ok(_) => (true, None),
                Err(e) => (false, Some(e.to_string())),
            };
            results.push(SysctlResult {
                key: "thp.defrag".to_string(),
                target_value: "defer+madvise".to_string(),
                applied,
                error,
            });
        }

        // Disable zswap to prevent double compression conflict with ZRAM
        let zswap_enabled = Path::new("/sys/module/zswap/parameters/enabled");
        if zswap_enabled.exists() {
            let (applied, error) = match fs::write(zswap_enabled, "0") {
                Ok(_) => (true, None),
                Err(e) => (false, Some(e.to_string())),
            };
            results.push(SysctlResult {
                key: "zswap.enabled".to_string(),
                target_value: "0".to_string(),
                applied,
                error,
            });
        }

        results
    }
}

