use std::fs;
use std::path::Path;
use std::process::Command;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProcessTuneResult {
    pub compositor_pids: Vec<u32>,
    pub interactive_pids: Vec<u32>,
    pub background_pids: Vec<u32>,
}

pub struct SchedulerOptimizer;

impl SchedulerOptimizer {
    const INTERACTIVE_COMM_NAMES: &'static [&'static str] = &[
        "plasmashell",
        "pipewire",
        "wireplumber",
        "pipewire-pulse",
        "brave",
        "brave-bin",
        "chrome",
        "google-chrome",
        "chromium",
        "firefox",
        "antigravity-ide",
        "code",
        "dolphin",
        "konsole",
        "alacritty",
        "kitty",
        "kate",
        "vlc",
        "mpv",
    ];

    const BACKGROUND_COMM_NAMES: &'static [&'static str] = &[
        "llama-server",
        "ollama",
        "containerd-shim",
    ];

    /// Find PIDs matching a binary name by reading /proc directly
    fn find_pids_by_name(target_name: &str) -> Vec<u32> {
        let mut pids = Vec::new();
        let proc_dir = Path::new("/proc");

        if let Ok(entries) = fs::read_dir(proc_dir) {
            for entry in entries.flatten() {
                if let Ok(name) = entry.file_name().into_string() {
                    if let Ok(pid) = name.parse::<u32>() {
                        // Check comm
                        let comm_path = entry.path().join("comm");
                        if let Ok(comm) = fs::read_to_string(comm_path) {
                            if comm.trim() == target_name {
                                pids.push(pid);
                                continue;
                            }
                        }
                        // Check cmdline fallback
                        let cmdline_path = entry.path().join("cmdline");
                        if let Ok(cmdline) = fs::read_to_string(cmdline_path) {
                            if cmdline.contains(target_name) {
                                pids.push(pid);
                            }
                        }
                    }
                }
            }
        }
        pids
    }

    /// Set nice priority and IO scheduling class
    fn set_priorities(pid: u32, nice_val: i32, io_class: Option<u32>, io_prio: Option<u32>) {
        let _ = Command::new("renice")
            .args(["-n", &nice_val.to_string(), "-p", &pid.to_string()])
            .output();

        if let Some(class) = io_class {
            let mut args = vec!["-c".to_string(), class.to_string()];
            if let Some(prio) = io_prio {
                args.push("-n".to_string());
                args.push(prio.to_string());
            }
            args.push("-p".to_string());
            args.push(pid.to_string());

            let _ = Command::new("ionice").args(&args).output();
        }
    }

    pub fn apply_priorities() -> ProcessTuneResult {
        let mut compositor_pids = Vec::new();
        let mut interactive_pids = Vec::new();
        let mut background_pids = Vec::new();

        // 1. KWin Wayland Compositor (Real-Time Sub-millisecond nice -11, IO BestEffort 0)
        let kwin_pids = Self::find_pids_by_name("kwin_wayland");
        for pid in kwin_pids {
            Self::set_priorities(pid, -11, Some(2), Some(0));
            compositor_pids.push(pid);
        }

        // 2. Interactive Desktop Applications (nice -5, IO BestEffort 0)
        for name in Self::INTERACTIVE_COMM_NAMES {
            let pids = Self::find_pids_by_name(name);
            for pid in pids {
                Self::set_priorities(pid, -5, Some(2), Some(0));
                interactive_pids.push(pid);
            }
        }

        // 3. Background LLMs & Heavy Jobs (nice +10, IO Idle class 3)
        for name in Self::BACKGROUND_COMM_NAMES {
            let pids = Self::find_pids_by_name(name);
            for pid in pids {
                Self::set_priorities(pid, 10, Some(3), None);
                background_pids.push(pid);
            }
        }

        ProcessTuneResult {
            compositor_pids,
            interactive_pids,
            background_pids,
        }
    }
}

