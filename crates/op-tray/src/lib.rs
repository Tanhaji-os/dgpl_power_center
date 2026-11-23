pub mod tray;
pub mod dbus_thaw;

use ksni::blocking::TrayMethods;
pub use tray::OpTray;
use std::mem;
use std::sync::atomic::{AtomicI32, AtomicU64, Ordering};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

static WAKEUP_EFD: AtomicI32 = AtomicI32::new(-1);

/// Signal the dormant background event loop to wake up immediately (e.g. on mouse hover)
pub fn wake_up_loop() {
    let fd = WAKEUP_EFD.load(Ordering::Relaxed);
    if fd >= 0 {
        let val: u64 = 1;
        unsafe {
            let _ = libc::write(fd, &val as *const u64 as *const libc::c_void, 8);
        }
    }
}

pub struct PowerEventListener {
    netlink_fd: i32,
    event_fd: i32,
    last_bat_wakeup_ms: AtomicU64,
}

impl PowerEventListener {
    pub fn new() -> Option<Self> {
        unsafe {
            // 1. Raw Linux Netlink socket for kernel kobject uevents
            // AF_NETLINK = 16, SOCK_RAW = 3, NETLINK_KOBJECT_UEVENT = 15
            let netlink_fd = libc::socket(libc::AF_NETLINK, libc::SOCK_RAW | libc::SOCK_CLOEXEC, 15);
            if netlink_fd < 0 {
                return None;
            }

            let mut sa: libc::sockaddr_nl = mem::zeroed();
            sa.nl_family = libc::AF_NETLINK as u16;
            sa.nl_pid = 0; // Let kernel assign unique PID
            sa.nl_groups = 1; // Multicast group 1 for kobject uevents

            let res = libc::bind(
                netlink_fd,
                &sa as *const libc::sockaddr_nl as *const libc::sockaddr,
                mem::size_of::<libc::sockaddr_nl>() as u32,
            );
            if res < 0 {
                libc::close(netlink_fd);
                return None;
            }

            // 2. Linux eventfd for instant sub-millisecond user-hover wakeups
            let event_fd = libc::eventfd(0, libc::EFD_NONBLOCK | libc::EFD_CLOEXEC);
            if event_fd >= 0 {
                WAKEUP_EFD.store(event_fd, Ordering::Relaxed);
            }

            Some(Self {
                netlink_fd,
                event_fd,
                last_bat_wakeup_ms: AtomicU64::new(0),
            })
        }
    }

    /// Wait for either a power supply uevent or user hover wakeup with a timeout in milliseconds.
    pub fn wait_for_event(&self, timeout_ms: i32) -> bool {
        let deadline = Instant::now() + Duration::from_millis(timeout_ms.max(0) as u64);
        unsafe {
            let mut pfds = [
                libc::pollfd {
                    fd: self.netlink_fd,
                    events: libc::POLLIN,
                    revents: 0,
                },
                libc::pollfd {
                    fd: self.event_fd,
                    events: if self.event_fd >= 0 { libc::POLLIN } else { 0 },
                    revents: 0,
                },
            ];

            let nfds = if self.event_fd >= 0 { 2 } else { 1 };

            loop {
                let remaining = deadline.saturating_duration_since(Instant::now());
                let rem_ms = remaining.as_millis().min(i32::MAX as u128) as i32;
                if rem_ms <= 0 {
                    return false; // Timeout expired: periodic heartbeat
                }

                pfds[0].revents = 0;
                pfds[1].revents = 0;

                let ret = libc::poll(pfds.as_mut_ptr(), nfds, rem_ms);
                if ret <= 0 {
                    return false; // Timeout or signal
                }

                // 1. Clear eventfd counter if triggered by mouse hover
                if self.event_fd >= 0 && (pfds[1].revents & libc::POLLIN) != 0 {
                    let mut val: u64 = 0;
                    let _ = libc::read(self.event_fd, &mut val as *mut u64 as *mut libc::c_void, 8);
                    return true;
                }

                // 2. Check kernel netlink hardware event
                if (pfds[0].revents & libc::POLLIN) != 0 {
                    let mut buf = [0u8; 4096];
                    let n = libc::recv(self.netlink_fd, buf.as_mut_ptr() as *mut libc::c_void, buf.len(), 0);
                    if n > 0 {
                        let msg = String::from_utf8_lossy(&buf[..n as usize]);
                        // Instant wakeup on AC adapter connect/disconnect
                        if msg.contains("ACAD") || msg.contains("ADP") || msg.contains("POWER_SUPPLY_NAME=AC") || msg.contains("POWER_SUPPLY_ONLINE") {
                            return true;
                        }

                        // Battery uevents are sent continuously by HP ACPI driver (every second while charging/discharging)
                        // To prevent continuous ACPI AML D-state thrashing, throttle battery-triggered wakeups to at most once per 10s when unhovered
                        if msg.contains("BAT0") || msg.contains("power_supply") {
                            if OpTray::is_hover_active() {
                                return true;
                            }
                            let now_ms = SystemTime::now()
                                .duration_since(UNIX_EPOCH)
                                .map(|d| d.as_millis() as u64)
                                .unwrap_or(0);
                            let last = self.last_bat_wakeup_ms.load(Ordering::Relaxed);
                            if now_ms.saturating_sub(last) >= 10000 {
                                self.last_bat_wakeup_ms.store(now_ms, Ordering::Relaxed);
                                return true;
                            }
                        }
                    }
                }
                // Throttled or irrelevant uevent: continue polling for remainder of timeout window
            }
        }
    }
}

impl Drop for PowerEventListener {
    fn drop(&mut self) {
        unsafe {
            if self.netlink_fd >= 0 {
                libc::close(self.netlink_fd);
            }
            if self.event_fd >= 0 {
                WAKEUP_EFD.store(-1, Ordering::Relaxed);
                libc::close(self.event_fd);
            }
        }
    }
}

pub fn run_tray_daemon() -> Result<(), Box<dyn std::error::Error>> {
    println!("👑 Starting OP Native Rust Tray Daemon (Event-Driven Watcher)...");

    // Start OpThaw D-Bus server for instant KWin focus auto-unfreeze (<0.1ms)
    dbus_thaw::start_thaw_dbus_server();

    let mut handle_opt = None;
    for attempt in 1..=10 {
        let tray = OpTray::new();
        match tray.assume_sni_available(true).spawn() {
            Ok(h) => {
                handle_opt = Some(h);
                break;
            }
            Err(e) => {
                if attempt == 10 {
                    return Err(format!("Failed to spawn StatusNotifierItem tray after 10 attempts: {}", e).into());
                }
                eprintln!("⚠️ Desktop StatusNotifierWatcher not ready yet (attempt {}/10). Retrying in 1.5s...", attempt);
                std::thread::sleep(std::time::Duration::from_millis(1500));
            }
        }
    }
    let handle = handle_opt.unwrap();

    println!("✅ OP Tray Daemon active on D-Bus (Linux Netlink & eventfd watchers, 0.0% idle CPU)...");

    let listener = PowerEventListener::new();
    use op_core::PowerController;

    // Event-Driven Refresh Loop with Netlink hardware uevent and eventfd hover watchers
    while !handle.is_closed() {
        let is_ac = PowerController::is_ac_online();
        let timeout_ms = if is_ac { 10000 } else { 15000 };

        if let Some(ref l) = listener {
            // Blocks efficiently in kernel poll() on Netlink kobject uevents and eventfd wakeups
            let triggered = l.wait_for_event(timeout_ms);
            if triggered {
                // Netlink uevent or hover eventfd arrived: invalidate cache for instant live read
                PowerController::invalidate_hardware_cache();
            }
        } else {
            std::thread::sleep(std::time::Duration::from_millis(timeout_ms as u64));
        }

        handle.update(|t| {
            t.update_power_state();
        });
    }

    Ok(())
}
