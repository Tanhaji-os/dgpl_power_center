pub mod tray;

use ksni::blocking::TrayMethods;
pub use tray::OpTray;
use std::mem;
use std::sync::atomic::{AtomicI32, Ordering};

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
            })
        }
    }

    /// Wait for either a power supply uevent or user hover wakeup with a timeout in milliseconds.
    pub fn wait_for_event(&self, timeout_ms: i32) -> bool {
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
            let ret = libc::poll(pfds.as_mut_ptr(), nfds, timeout_ms);
            if ret > 0 {
                // Clear eventfd counter if triggered by mouse hover
                if self.event_fd >= 0 && (pfds[1].revents & libc::POLLIN) != 0 {
                    let mut val: u64 = 0;
                    let _ = libc::read(self.event_fd, &mut val as *mut u64 as *mut libc::c_void, 8);
                    return true;
                }

                // Check kernel netlink hardware event
                if (pfds[0].revents & libc::POLLIN) != 0 {
                    let mut buf = [0u8; 4096];
                    let n = libc::recv(self.netlink_fd, buf.as_mut_ptr() as *mut libc::c_void, buf.len(), 0);
                    if n > 0 {
                        let msg = String::from_utf8_lossy(&buf[..n as usize]);
                        return msg.contains("power_supply") || msg.contains("ACAD") || msg.contains("BAT0");
                    }
                }
            }
            ret == 0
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
    println!("👑 Starting OP Native Rust Tray Daemon (Event-Driven + Live Hover Stream)...");

    let tray = OpTray::new();
    let handle = tray
        .assume_sni_available(true)
        .spawn()
        .map_err(|e| format!("Failed to spawn StatusNotifierItem tray: {}", e))?;

    println!("✅ OP Tray Daemon active on D-Bus. Dormant in 0.0% CPU kernel sleep, 500ms live auto-refresh on hover...");

    let listener = PowerEventListener::new();

    // Event loop:
    // 1. When actively hovered: streams live telemetry every 500ms (1/2 second) so tooltip auto-updates
    // 2. When dormant: sleeps deeply in kernel poll (0.0% CPU) until hover or power event
    while !handle.is_closed() {
        if OpTray::is_hover_active() {
            std::thread::sleep(std::time::Duration::from_millis(500));
            handle.update(|t| {
                let _ = t.update_power_state();
            });
        } else {
            let event_triggered = if let Some(ref l) = listener {
                l.wait_for_event(60_000)
            } else {
                std::thread::sleep(std::time::Duration::from_secs(60));
                true
            };

            if event_triggered {
                handle.update(|t| {
                    let _ = t.update_power_state();
                });
            }
        }
    }

    Ok(())
}
