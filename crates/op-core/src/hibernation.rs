//! DGPL Enterprise App Hibernation & Cgroup v2 Deep-Sleep Optimizer
//! High-performance background application freezer for Linux workstations.
//!
//! Enforces:
//! - DGPL-LAW-POWER-001 / DGPL-LAW-DESK-002: Zero-wake idle background freezing via Linux cgroup.freeze
//! - PipeWire Audio-Immunity Shield: Never freeze applications actively playing audio
//! - Sub-millisecond (<1ms) responsive unfreeze upon focus or user command
//! - Minimize-Driven Freezing Law: Only applications whose windows are explicitly minimized enter deep sleep

use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::RwLock;
use std::time::{Duration, Instant};
use serde::{Deserialize, Serialize};

use crate::hibernation_db::{HibernationDb, HibernationPolicyRecord};

static LAST_AUDIO_CHECK: RwLock<Option<(HashSet<u32>, Instant)>> = RwLock::new(None);
static CGROUP_ACTIVITY: RwLock<Option<HashMap<String, (u64, Instant)>>> = RwLock::new(None);
static HIBERNATION_DB: RwLock<Option<HibernationDb>> = RwLock::new(None);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum HibernationMode {
    Disabled,
    Auto,
    Always,
}

impl HibernationMode {
    pub fn as_str(&self) -> &'static str {
        match self {
            HibernationMode::Disabled => "disabled",
            HibernationMode::Auto => "auto",
            HibernationMode::Always => "always",
        }
    }

    pub fn from_str_loose(s: &str) -> Self {
        match s.trim().to_lowercase().as_str() {
            "auto" | "automatic" => HibernationMode::Auto,
            "always" | "force" | "forced" => HibernationMode::Always,
            _ => HibernationMode::Disabled,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FrozenAppInfo {
    pub cgroup_name: String,
    pub display_name: String,
    pub pids: Vec<u32>,
    pub memory_mb: f32,
    pub frozen_duration_secs: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HibernationTelemetry {
    pub enabled: bool,
    pub mode: HibernationMode,
    pub inactivity_threshold_secs: u64,
    pub frozen_count: usize,
    pub frozen_apps: Vec<FrozenAppInfo>,
    pub total_frozen_memory_mb: f32,
    pub est_watts_saved: f32,
}

pub struct HibernationController;

impl HibernationController {
    /// Return the canonical user application cgroup slice directory
    pub fn get_app_slice_dir() -> PathBuf {
        let uid = unsafe { libc::getuid() };
        let candidate = PathBuf::from(format!(
            "/sys/fs/cgroup/user.slice/user-{}.slice/user@{}.service/app.slice",
            uid, uid
        ));
        if candidate.exists() {
            return candidate;
        }
        // Fallback to generic systemd user slice
        PathBuf::from("/sys/fs/cgroup/user.slice/app.slice")
    }

    /// Read the persistent user hibernation policy mode
    pub fn get_mode() -> HibernationMode {
        let rt = crate::get_runtime_dir();
        let path = rt.join("op-hibernation-mode");
        if let Ok(content) = fs::read_to_string(&path) {
            return HibernationMode::from_str_loose(&content);
        }
        // Default to Auto on DGPL workstations
        HibernationMode::Auto
    }

    /// Persist the hibernation policy mode
    pub fn set_mode(mode: HibernationMode) -> Result<(), String> {
        let rt = crate::get_runtime_dir();
        let path = rt.join("op-hibernation-mode");
        fs::write(&path, mode.as_str()).map_err(|e| format!("Failed to write hibernation mode: {}", e))?;

        if mode == HibernationMode::Disabled {
            // Immediately resume all frozen apps when disabled
            let _ = Self::resume_all();
        }
        Ok(())
    }

    /// Read inactivity threshold in seconds (default 300s = 5 minutes)
    pub fn get_inactivity_threshold() -> u64 {
        let rt = crate::get_runtime_dir();
        let path = rt.join("op-hibernation-timeout");
        if let Ok(content) = fs::read_to_string(&path) {
            if let Ok(val) = content.trim().parse::<u64>() {
                if val >= 30 && val <= 3600 {
                    return val;
                }
            }
        }
        300 // 5 minutes default
    }

    /// Retrieve the SQLite database connection
    pub fn get_db() -> Option<HibernationDb> {
        if let Ok(guard) = HIBERNATION_DB.read() {
            if let Some(ref db) = *guard {
                return Some(db.clone());
            }
        }
        if let Ok(db) = HibernationDb::open_default() {
            if let Ok(mut guard) = HIBERNATION_DB.write() {
                *guard = Some(db.clone());
            }
            return Some(db);
        }
        None
    }

    /// Whitelist an application permanently ('never_freeze') and resume if currently frozen
    pub fn whitelist_app(app_id: &str, display_name: &str) -> Result<(), String> {
        let db = Self::get_db().ok_or_else(|| "Failed to open SQLite database".to_string())?;
        db.set_policy(app_id, display_name, "never_freeze")?;

        // If cgroup is currently frozen, immediately resume it
        let app_slice = Self::get_app_slice_dir();
        if app_slice.exists() {
            if let Ok(entries) = fs::read_dir(&app_slice) {
                for entry in entries.flatten() {
                    let path = entry.path();
                    if let Some(name) = path.file_name().and_then(|n| n.to_str()) {
                        let pids = Self::get_cgroup_pids(&path);
                        let dname = Self::resolve_display_name(name, &pids);
                        let name_low = name.to_lowercase();
                        let dname_low = dname.to_lowercase();
                        let target_low = app_id.to_lowercase();

                        if name_low.contains(&target_low) || dname_low.contains(&target_low) || target_low.contains(&dname_low) {
                            let _ = Self::resume_cgroup(&path);
                        }
                    }
                }
            }
        }

        // Remove from tracking activity map so it's not marked for freezing
        if let Ok(mut guard) = CGROUP_ACTIVITY.write() {
            if let Some(ref mut map) = *guard {
                map.retain(|cgroup_name, _| {
                    let name_low = cgroup_name.to_lowercase();
                    !name_low.contains(&app_id.to_lowercase())
                });
            }
        }

        Ok(())
    }

    /// Remove an application from the whitelist
    pub fn remove_from_whitelist(app_id: &str) -> Result<(), String> {
        let db = Self::get_db().ok_or_else(|| "Failed to open SQLite database".to_string())?;
        db.remove_policy(app_id)
    }

    /// List all currently whitelisted applications from SQLite
    pub fn list_whitelisted_apps() -> Vec<HibernationPolicyRecord> {
        Self::get_db().map(|db| db.list_whitelisted()).unwrap_or_default()
    }

    /// Persist inactivity threshold in seconds
    pub fn set_inactivity_threshold(secs: u64) -> Result<(), String> {
        let clamped = secs.clamp(30, 3600);
        let rt = crate::get_runtime_dir();
        let path = rt.join("op-hibernation-timeout");
        fs::write(&path, clamped.to_string())
            .map_err(|e| format!("Failed to write hibernation timeout: {}", e))
    }

    /// Query PIDs currently outputting audio via PipeWire (cached for 2.0s)
    pub fn get_audio_playing_pids() -> HashSet<u32> {
        if let Ok(guard) = LAST_AUDIO_CHECK.read() {
            if let Some((ref pids, instant)) = *guard {
                if instant.elapsed() < Duration::from_millis(2000) {
                    return pids.clone();
                }
            }
        }

        let mut active_pids = HashSet::new();

        // Fast single-pass PipeWire stream nodes query via pw-dump JSON inspection
        // Eliminates inner-loop subprocess executions, preventing CPU spikes and PipeWire control socket contention
        let mut cmd = Command::new("pw-dump");
        crate::DisplayController::configure_env(&mut cmd);
        if let Ok(output) = cmd.output() {
            if output.status.success() {
                if let Ok(json) = serde_json::from_slice::<serde_json::Value>(&output.stdout) {
                    if let Some(items) = json.as_array() {
                        let mut client_pids: HashMap<u64, u32> = HashMap::new();
                        // Pass 1: Index PipeWire Client objects (client.id -> PID)
                        for item in items {
                            if item["type"].as_str() == Some("PipeWire:Interface:Client") {
                                let cid = item["id"].as_u64().unwrap_or(0);
                                if cid > 0 {
                                    let props = &item["info"]["props"];
                                    let pid = props["application.process.id"]
                                        .as_u64()
                                        .or_else(|| props["pipewire.sec.pid"].as_u64())
                                        .or_else(|| props["application.process.id"].as_str().and_then(|s| s.parse().ok()))
                                        .or_else(|| props["pipewire.sec.pid"].as_str().and_then(|s| s.parse().ok()))
                                        .unwrap_or(0) as u32;
                                    if pid > 0 {
                                        client_pids.insert(cid, pid);
                                    }
                                }
                            }
                        }
                        // Pass 2: Inspect active media stream nodes (Audio Output, Audio Input, Video Input, ScreenCast)
                        for item in items {
                            if item["type"].as_str() == Some("PipeWire:Interface:Node") {
                                let props = &item["info"]["props"];
                                let media_class = props["media.class"].as_str().unwrap_or("");
                                let is_active_media = media_class == "Stream/Output/Audio"
                                    || media_class == "Stream/Input/Audio"
                                    || media_class == "Stream/Input/Video"
                                    || media_class == "Stream/Output/Video";

                                if is_active_media {
                                    let state = item["info"]["state"].as_str().unwrap_or("");
                                    if state != "unlinked" && state != "error" {
                                        let pid = props["application.process.id"]
                                            .as_u64()
                                            .or_else(|| props["pipewire.sec.pid"].as_u64())
                                            .or_else(|| props["application.process.id"].as_str().and_then(|s| s.parse().ok()))
                                            .or_else(|| props["pipewire.sec.pid"].as_str().and_then(|s| s.parse().ok()))
                                            .map(|p| p as u32)
                                            .filter(|&p| p > 0)
                                            .or_else(|| {
                                                let cid = props["client.id"]
                                                    .as_u64()
                                                    .or_else(|| props["client.id"].as_str().and_then(|s| s.parse().ok()))
                                                    .unwrap_or(0);
                                                client_pids.get(&cid).copied()
                                            });

                                        if let Some(p) = pid {
                                            active_pids.insert(p);
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }

        if let Ok(mut guard) = LAST_AUDIO_CHECK.write() {
            *guard = Some((active_pids.clone(), Instant::now()));
        }

        active_pids
    }

    /// Check if an application binary or cgroup name is strictly exempt from deep sleep
    pub fn is_exempt(cgroup_name: &str, pids: &[u32], audio_pids: &HashSet<u32>) -> bool {
        // 0. SQLite User Whitelist Invariant
        if let Some(db) = Self::get_db() {
            if db.is_whitelisted(cgroup_name) {
                return true;
            }
            let display_name = Self::resolve_display_name(cgroup_name, pids);
            if db.is_whitelisted(&display_name) {
                return true;
            }
            for pid in pids {
                let comm_path = format!("/proc/{}/comm", pid);
                if let Ok(comm) = fs::read_to_string(&comm_path) {
                    if db.is_whitelisted(comm.trim()) {
                        return true;
                    }
                }
            }
        }

        // 1. Audio Playback Exemption Shield: NEVER freeze applications actively playing audio
        for pid in pids {
            if audio_pids.contains(pid) {
                return true;
            }
        }

        let lower = cgroup_name.to_lowercase();

        // 2. Core System Services, Hotkey Handlers & Background Daemons Exemption
        let system_exemptions = [
            "systemd", "dbus", "portal", "kwin", "plasma", "pipewire",
            "wireplumber", "op-power", "op-core", "dgpl-perm", "dgpl_perm",
            "ydotool", "geoclue", "dconf", "gnome-keyring", "kwallet", "kdeconnect",
            "rclone", "at-spi", "pulseaudio", "bluetooth",
            // Hotkey & Background Utilities that hide in background
            "spectacle", "flameshot", "krunner", "kglobalaccel", "klipper",
            "copyq", "gpaste", "clipman", "polkit", "kscreen", "powerdevil",
            "notification", "dunst", "mako", "syncthing", "warpinator",
            "gpg-agent", "ssh-agent", "networkmanager", "wpa_supplicant",
            "iio-sensor-proxy", "upower", "slurp", "grim", "swappy",
            "peek", "simplescreenrecorder", "obs", "missioncenter",
            "ksysguard", "btop", "htop", "systemsettings", "xwaylandvideobridge"
        ];
        for ex in &system_exemptions {
            if lower.contains(ex) {
                return true;
            }
        }

        // 3. Developer & Interactive Tool Exemption
        let dev_exemptions = [
            "antigravity", "code", "vscode", "rustc", "cargo", "git",
            "bash", "zsh", "qterminal", "konsole", "alacritty", "kitty",
            "wezterm", "gnome-terminal", "tmux"
        ];
        for ex in &dev_exemptions {
            if lower.contains(ex) {
                return true;
            }
        }

        // 4. Inspect each process binary comm and cmdline in cgroup for system/dev exemptions
        for pid in pids {
            let comm_path = format!("/proc/{}/comm", pid);
            if let Ok(comm) = fs::read_to_string(&comm_path) {
                let comm_low = comm.trim().to_lowercase();
                for ex in &system_exemptions {
                    if comm_low.contains(ex) {
                        return true;
                    }
                }
                for ex in &dev_exemptions {
                    if comm_low.contains(ex) {
                        return true;
                    }
                }
            }

            let cmdline_path = format!("/proc/{}/cmdline", pid);
            if let Ok(cmd) = fs::read_to_string(&cmdline_path) {
                let cmd_low = cmd.to_lowercase();
                for ex in &system_exemptions {
                    if cmd_low.contains(ex) {
                        return true;
                    }
                }
                for ex in &dev_exemptions {
                    if cmd_low.contains(ex) {
                        return true;
                    }
                }
            }
        }

        false
    }

    /// Inspect a cgroup directory and return its currently frozen state
    pub fn is_cgroup_frozen(cgroup_dir: &Path) -> bool {
        let events_path = cgroup_dir.join("cgroup.events");
        if let Ok(content) = fs::read_to_string(&events_path) {
            for line in content.lines() {
                if line.trim() == "frozen 1" {
                    return true;
                }
            }
        }
        false
    }

    /// Read all PIDs associated with a cgroup
    pub fn get_cgroup_pids(cgroup_dir: &Path) -> Vec<u32> {
        let procs_path = cgroup_dir.join("cgroup.procs");
        let mut pids = Vec::new();
        if let Ok(content) = fs::read_to_string(&procs_path) {
            for line in content.lines() {
                if let Ok(pid) = line.trim().parse::<u32>() {
                    pids.push(pid);
                }
            }
        }
        pids
    }

    /// Read memory usage in Megabytes for a cgroup
    pub fn get_cgroup_memory_mb(cgroup_dir: &Path) -> f32 {
        let mem_path = cgroup_dir.join("memory.current");
        if let Ok(content) = fs::read_to_string(&mem_path) {
            if let Ok(bytes) = content.trim().parse::<u64>() {
                return (bytes as f32) / (1024.0 * 1024.0);
            }
        }
        0.0
    }

    /// Read accumulated CPU usage in microseconds from cpu.stat
    pub fn get_cgroup_cpu_usage_usec(cgroup_dir: &Path) -> u64 {
        let stat_path = cgroup_dir.join("cpu.stat");
        if let Ok(content) = fs::read_to_string(&stat_path) {
            for line in content.lines() {
                if line.starts_with("usage_usec ") {
                    if let Some(val_str) = line.strip_prefix("usage_usec ") {
                        if let Ok(val) = val_str.trim().parse::<u64>() {
                            return val;
                        }
                    }
                }
            }
        }
        0
    }

    /// Extract human-readable application name from cgroup scope directory name
    pub fn resolve_display_name(cgroup_name: &str, pids: &[u32]) -> String {
        // First try to read process comm from the leading PID
        if let Some(&first_pid) = pids.first() {
            let comm_path = format!("/proc/{}/comm", first_pid);
            if let Ok(comm) = fs::read_to_string(comm_path) {
                let trimmed = comm.trim();
                if !trimmed.is_empty() && trimmed != "unknown" {
                    return trimmed.to_string();
                }
            }
        }

        // Clean up systemd scope name: app-org.chromium.Chromium-6767.scope -> Chromium
        let unescaped = cgroup_name.replace(r"\x2d", "-");
        let mut name = unescaped.as_str();
        if let Some(stripped) = name.strip_prefix("app-flatpak-") {
            name = stripped;
        } else if let Some(stripped) = name.strip_prefix("app-") {
            name = stripped;
        }
        if let Some(idx) = name.rfind('-') {
            name = &name[..idx];
        }
        if let Some(stripped) = name.strip_suffix(".scope") {
            name = stripped;
        }
        if let Some(idx) = name.rfind('.') {
            name = &name[idx + 1..];
        }

        if name.is_empty() {
            cgroup_name.to_string()
        } else {
            name.to_string()
        }
    }

    /// Freeze an application cgroup (writes 1 to cgroup.freeze)
    pub fn freeze_cgroup(cgroup_dir: &Path) -> Result<(), String> {
        let freeze_file = cgroup_dir.join("cgroup.freeze");
        if !freeze_file.exists() {
            return Err(format!("cgroup.freeze does not exist at {:?}", freeze_file));
        }
        fs::write(&freeze_file, "1")
            .map_err(|e| format!("Failed to freeze cgroup at {:?}: {}", cgroup_dir, e))
    }

    /// Resume a frozen application cgroup (writes 0 to cgroup.freeze)
    pub fn resume_cgroup(cgroup_dir: &Path) -> Result<(), String> {
        let freeze_file = cgroup_dir.join("cgroup.freeze");
        if !freeze_file.exists() {
            return Err(format!("cgroup.freeze does not exist at {:?}", freeze_file));
        }
        fs::write(&freeze_file, "0")
            .map_err(|e| format!("Failed to resume cgroup at {:?}: {}", cgroup_dir, e))
    }

    /// Immediately thaw/unfreeze a cgroup given a process PID (e.g. from KWin window focus event)
    pub fn thaw_by_pid(pid: u32) -> bool {
        if pid == 0 {
            return false;
        }

        // 1. Fast Path: Read /proc/<pid>/cgroup to resolve exact cgroup slice subpath (<0.01ms)
        let cgroup_file = format!("/proc/{}/cgroup", pid);
        if let Ok(content) = fs::read_to_string(&cgroup_file) {
            for line in content.lines() {
                let subpath = if let Some(stripped) = line.strip_prefix("0::") {
                    stripped
                } else if let Some(idx) = line.rfind(':') {
                    &line[idx + 1..]
                } else {
                    continue;
                };

                let subpath_clean = subpath.trim();
                if subpath_clean.is_empty() || subpath_clean == "/" {
                    continue;
                }

                let full_cgroup = PathBuf::from(format!("/sys/fs/cgroup{}", subpath_clean));
                if full_cgroup.exists() {
                    let freeze_file = full_cgroup.join("cgroup.freeze");
                    if freeze_file.exists() {
                        let _ = fs::write(&freeze_file, "0");
                        return true;
                    }
                }
            }
        }

        // 2. Fallback Path: scan app.slice scopes directly for matching PID (<0.1ms)
        let app_slice = Self::get_app_slice_dir();
        if app_slice.exists() {
            if let Ok(entries) = fs::read_dir(&app_slice) {
                for entry in entries.flatten() {
                    let path = entry.path();
                    if path.is_dir() {
                        let pids = Self::get_cgroup_pids(&path);
                        if pids.contains(&pid) {
                            let _ = Self::resume_cgroup(&path);
                            return true;
                        }
                    }
                }
            }
        }

        false
    }

    /// Immediately freeze a cgroup given a process PID (e.g. from KWin window minimize event)
    pub fn freeze_by_pid(pid: u32) -> bool {
        if pid == 0 {
            return false;
        }

        let mode = Self::get_mode();
        if mode == HibernationMode::Disabled {
            return false;
        }

        // Check audio immunity
        let audio_pids = Self::get_audio_playing_pids();
        if audio_pids.contains(&pid) {
            return false;
        }

        // Read /proc/<pid>/cgroup to resolve exact cgroup slice subpath
        let cgroup_file = format!("/proc/{}/cgroup", pid);
        if let Ok(content) = fs::read_to_string(&cgroup_file) {
            for line in content.lines() {
                let subpath = if let Some(stripped) = line.strip_prefix("0::") {
                    stripped
                } else if let Some(idx) = line.rfind(':') {
                    &line[idx + 1..]
                } else {
                    continue;
                };

                let subpath_clean = subpath.trim();
                if subpath_clean.is_empty() || subpath_clean == "/" {
                    continue;
                }

                // Verify it's an app scope or service (never freeze system slice roots)
                if !subpath_clean.contains("app.slice") && !subpath_clean.contains("app-") {
                    continue;
                }

                let full_cgroup = PathBuf::from(format!("/sys/fs/cgroup{}", subpath_clean));
                if full_cgroup.exists() {
                    let cgroup_name = full_cgroup.file_name().and_then(|n| n.to_str()).unwrap_or("");
                    let pids = Self::get_cgroup_pids(&full_cgroup);

                    // Check if exempt (system services, hotkey tools, whitelisted apps)
                    if Self::is_exempt(cgroup_name, &pids, &audio_pids) {
                        return false;
                    }

                    let freeze_file = full_cgroup.join("cgroup.freeze");
                    if freeze_file.exists() {
                        if let Ok(cur) = fs::read_to_string(&freeze_file) {
                            if cur.trim() == "0" {
                                if fs::write(&freeze_file, "1").is_ok() {
                                    let display_name = Self::resolve_display_name(cgroup_name, &pids);

                                    // Record event in SQLite database
                                    if let Some(db) = Self::get_db() {
                                        db.record_freeze_event(cgroup_name, &display_name);
                                    }

                                    // Desktop notification
                                    let _ = Command::new("notify-send")
                                        .args([
                                            "-a", "OP Power",
                                            "-i", "preferences-system-power-symbolic",
                                            "-u", "low",
                                            "❄️ App Deep Sleep",
                                            &format!("[{}] enters deep sleep while minimized. Click window to wake.", display_name),
                                        ])
                                        .spawn();

                                    return true;
                                }
                            }
                        }
                    }
                }
            }
        }

        false
    }

    /// Resume all currently frozen application cgroups across the host
    pub fn resume_all() -> usize {
        let app_slice = Self::get_app_slice_dir();
        if !app_slice.exists() {
            return 0;
        }

        let mut resumed_count = 0;
        if let Ok(entries) = fs::read_dir(&app_slice) {
            for entry in entries.flatten() {
                let path = entry.path();
                if path.is_dir() && Self::is_cgroup_frozen(&path) {
                    if Self::resume_cgroup(&path).is_ok() {
                        resumed_count += 1;
                    }
                }
            }
        }
        resumed_count
    }

    /// Periodic telemetry and safety synchronization loop
    /// Monitors frozen applications and resumes them if policies change or audio begins.
    /// In accordance with the Minimize-Driven Freezing Law, this supervisor NEVER freezes
    /// active, unminimized, or visible application windows based on idle CPU.
    pub fn evaluate_and_sync(power_dial_level: u8, is_ac_online: bool) -> HibernationTelemetry {
        let mode = Self::get_mode();
        let timeout_secs = Self::get_inactivity_threshold();
        let app_slice = Self::get_app_slice_dir();

        let mut frozen_apps = Vec::new();
        let mut total_memory_mb = 0.0f32;

        if !app_slice.exists() {
            return HibernationTelemetry {
                enabled: mode != HibernationMode::Disabled,
                mode,
                inactivity_threshold_secs: timeout_secs,
                frozen_count: 0,
                frozen_apps: vec![],
                total_frozen_memory_mb: 0.0,
                est_watts_saved: 0.0,
            };
        }

        if mode == HibernationMode::Disabled {
            let _ = Self::resume_all();
            return HibernationTelemetry {
                enabled: false,
                mode,
                inactivity_threshold_secs: timeout_secs,
                frozen_count: 0,
                frozen_apps: vec![],
                total_frozen_memory_mb: 0.0,
                est_watts_saved: 0.0,
            };
        }

        // Under Auto mode, if user is on AC Max Unleashed (Level 10), do not freeze apps
        let should_freeze = match mode {
            HibernationMode::Disabled => false,
            HibernationMode::Always => true,
            HibernationMode::Auto => {
                // Freeze on Battery OR when CPU dial <= 7
                !is_ac_online || power_dial_level <= 7
            }
        };

        let audio_pids = Self::get_audio_playing_pids();

        if let Ok(entries) = fs::read_dir(&app_slice) {
            for entry in entries.flatten() {
                let path = entry.path();
                if !path.is_dir() {
                    continue;
                }

                let cgroup_name = match path.file_name().and_then(|n| n.to_str()) {
                    Some(name) => name.to_string(),
                    None => continue,
                };

                let pids = Self::get_cgroup_pids(&path);
                if pids.is_empty() {
                    continue;
                }

                let is_exempt = Self::is_exempt(&cgroup_name, &pids, &audio_pids);
                let is_frozen = Self::is_cgroup_frozen(&path);
                let memory_mb = Self::get_cgroup_memory_mb(&path);
                let display_name = Self::resolve_display_name(&cgroup_name, &pids);

                if is_exempt {
                    if is_frozen {
                        // Immediately unfreeze if app became exempt (e.g. started playing music)
                        let _ = Self::resume_cgroup(&path);
                    }
                    continue;
                }

                if is_frozen {
                    if !should_freeze {
                        // Auto mode on AC Max Unleashed -> resume
                        let _ = Self::resume_cgroup(&path);
                    } else {
                        total_memory_mb += memory_mb;
                        frozen_apps.push(FrozenAppInfo {
                            cgroup_name: cgroup_name.clone(),
                            display_name,
                            pids,
                            memory_mb,
                            frozen_duration_secs: timeout_secs,
                        });
                    }
                }
            }
        }

        // Each frozen background application saves approximately 0.3W - 0.7W in context switches & wakeups
        let est_watts_saved = (frozen_apps.len() as f32) * 0.45;

        HibernationTelemetry {
            enabled: should_freeze,
            mode,
            inactivity_threshold_secs: timeout_secs,
            frozen_count: frozen_apps.len(),
            frozen_apps,
            total_frozen_memory_mb: total_memory_mb,
            est_watts_saved,
        }
    }
}
