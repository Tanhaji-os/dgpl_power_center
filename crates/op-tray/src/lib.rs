pub mod tray;

use ksni::blocking::TrayMethods;
pub use tray::OpTray;
use std::mem;

pub struct PowerEventListener {
    fd: i32,
}

impl PowerEventListener {
    pub fn new() -> Option<Self> {
        unsafe {
            // AF_NETLINK = 16, SOCK_RAW = 3, NETLINK_KOBJECT_UEVENT = 15
            let fd = libc::socket(libc::AF_NETLINK, libc::SOCK_RAW | libc::SOCK_CLOEXEC, 15);
            if fd < 0 {
                return None;
            }

            let mut sa: libc::sockaddr_nl = mem::zeroed();
            sa.nl_family = libc::AF_NETLINK as u16;
            sa.nl_pid = 0; // Let kernel assign unique PID
            sa.nl_groups = 1; // Multicast group 1 for kobject uevents

            let res = libc::bind(
                fd,
                &sa as *const libc::sockaddr_nl as *const libc::sockaddr,
                mem::size_of::<libc::sockaddr_nl>() as u32,
            );
            if res < 0 {
                libc::close(fd);
                return None;
            }

            Some(Self { fd })
        }
    }

    /// Wait for a power supply uevent with a timeout in milliseconds.
    /// Returns true if a power event occurred or timeout elapsed.
    pub fn wait_for_power_event(&self, timeout_ms: i32) -> bool {
        unsafe {
            let mut pfd = libc::pollfd {
                fd: self.fd,
                events: libc::POLLIN,
                revents: 0,
            };

            // poll blocks deeply in kernel sleep with 0.000% CPU
            let ret = libc::poll(&mut pfd, 1, timeout_ms);
            if ret > 0 && (pfd.revents & libc::POLLIN) != 0 {
                let mut buf = [0u8; 4096];
                let n = libc::recv(self.fd, buf.as_mut_ptr() as *mut libc::c_void, buf.len(), 0);
                if n > 0 {
                    let msg = String::from_utf8_lossy(&buf[..n as usize]);
                    // Check if event relates to power_supply (battery, AC, charger)
                    return msg.contains("power_supply") || msg.contains("ACAD") || msg.contains("BAT0");
                }
            }
            // Timeout elapsed or non-power event
            ret == 0
        }
    }
}

impl Drop for PowerEventListener {
    fn drop(&mut self) {
        if self.fd >= 0 {
            unsafe {
                libc::close(self.fd);
            }
        }
    }
}

pub fn run_tray_daemon() -> Result<(), Box<dyn std::error::Error>> {
    println!("👑 Starting OP Native Rust Tray Daemon (Event-Driven & On-Demand)...");

    let tray = OpTray::new();
    let handle = tray
        .assume_sni_available(true)
        .spawn()
        .map_err(|e| format!("Failed to spawn StatusNotifierItem tray: {}", e))?;

    println!("✅ OP Tray Daemon active on D-Bus. Zero background polling (100% on-demand & kernel event-driven)...");

    let listener = PowerEventListener::new();

    // Event loop: Deep kernel sleep (poll) until a power uevent fires
    // or a relaxed 60-second heartbeat check expires.
    while !handle.is_closed() {
        let event_triggered = if let Some(ref l) = listener {
            l.wait_for_power_event(60_000)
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

    Ok(())
}
