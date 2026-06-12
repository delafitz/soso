//! Read-only system facts for the info panel.
//!
//! Everything here is best-effort: a greeter must never crash because a file is
//! missing or oddly formatted, so each reader falls back to a placeholder. All
//! sources (`/proc`, `/sys`, `/etc/os-release`, `statvfs`) are readable by an
//! unprivileged user, which the greeter is.

use std::ffi::CString;

/// Machine hostname (also used as the login card title).
pub fn hostname() -> String {
    read_trimmed("/proc/sys/kernel/hostname").unwrap_or_else(|| "localhost".to_string())
}

/// Distro name plus kernel release, e.g. "Arch Linux · 7.0.11-arch1-1".
pub fn os_version() -> String {
    let pretty = std::fs::read_to_string("/etc/os-release")
        .ok()
        .and_then(|text| {
            text.lines()
                .find_map(|l| l.strip_prefix("PRETTY_NAME=").map(str::to_string))
        })
        .map(|v| v.trim().trim_matches('"').to_string());
    let kernel = read_trimmed("/proc/sys/kernel/osrelease");
    match (pretty, kernel) {
        (Some(p), Some(k)) => format!("{p} · {k}"),
        (Some(p), None) => p,
        (None, Some(k)) => k,
        (None, None) => "Linux".to_string(),
    }
}

/// CPU model from `/proc/cpuinfo`, lightly tidied of marketing noise.
pub fn cpu_model() -> String {
    std::fs::read_to_string("/proc/cpuinfo")
        .ok()
        .and_then(|text| {
            text.lines().find_map(|line| {
                let (key, value) = line.split_once(':')?;
                (key.trim() == "model name").then(|| value.trim().to_string())
            })
        })
        .map(|m| m.replace("(R)", "").replace("(TM)", "").replace("  ", " "))
        .unwrap_or_else(|| "Unknown CPU".to_string())
}

/// Total installed RAM.
pub fn memory_total() -> String {
    std::fs::read_to_string("/proc/meminfo")
        .ok()
        .and_then(|text| {
            text.lines().find_map(|line| {
                let rest = line.strip_prefix("MemTotal:")?;
                let kb = rest.trim().strip_suffix("kB")?.trim().parse::<u64>().ok()?;
                Some(format!("{} mem", human_bytes(kb * 1024)))
            })
        })
        .unwrap_or_else(|| "—".to_string())
}

/// Used and available space on the root filesystem.
pub fn storage() -> String {
    let path = match CString::new("/") {
        Ok(p) => p,
        Err(_) => return "—".to_string(),
    };
    // SAFETY: `stat` is zero-initialised and `path` is a valid C string that
    // outlives the call; statvfs only reads through the pointer.
    let mut stat: libc::statvfs = unsafe { std::mem::zeroed() };
    if unsafe { libc::statvfs(path.as_ptr(), &mut stat) } != 0 {
        return "—".to_string();
    }
    let frsize = stat.f_frsize as u64;
    let total = stat.f_blocks as u64 * frsize;
    let used = (stat.f_blocks as u64).saturating_sub(stat.f_bfree as u64) * frsize;
    // Both figures in GB, with the unit shown once: "10.4 / 865 GB storage".
    let gb = |bytes: u64| {
        let value = bytes as f64 / (1024.0 * 1024.0 * 1024.0);
        if value >= 100.0 || value.fract() < 0.05 {
            format!("{value:.0}")
        } else {
            format!("{value:.1}")
        }
    };
    format!("{} / {} GB storage", gb(used), gb(total))
}

/// Battery charge and status, or a note when there's no battery.
pub fn battery() -> String {
    let entries = match std::fs::read_dir("/sys/class/power_supply") {
        Ok(e) => e,
        Err(_) => return "—".to_string(),
    };
    for entry in entries.flatten() {
        let dir = entry.path();
        if read_trimmed(dir.join("type")).as_deref() != Some("Battery") {
            continue;
        }
        let Some(capacity) = read_trimmed(dir.join("capacity")) else {
            continue;
        };
        return format!("{capacity}% battery");
    }
    "No battery".to_string()
}

/// Current local date and time, e.g. "Sunday, May 1 14:24" (updated live by the
/// UI's timer).
pub fn time_now() -> String {
    chrono::Local::now().format("%A, %B %-d %-I:%M %P").to_string()
}

/// Read a file and trim surrounding whitespace, or `None` on any error.
fn read_trimmed(path: impl AsRef<std::path::Path>) -> Option<String> {
    std::fs::read_to_string(path).ok().map(|s| s.trim().to_string())
}

/// Format a byte count with binary units, dropping the decimal for large or
/// whole values (e.g. "31.2 GiB", "811 GiB").
fn human_bytes(bytes: u64) -> String {
    const UNITS: [&str; 6] = ["B", "KB", "MB", "GB", "TB", "PB"];
    let mut value = bytes as f64;
    let mut unit = 0;
    while value >= 1024.0 && unit < UNITS.len() - 1 {
        value /= 1024.0;
        unit += 1;
    }
    if value >= 100.0 || value.fract() < 0.05 {
        format!("{value:.0} {}", UNITS[unit])
    } else {
        format!("{value:.1} {}", UNITS[unit])
    }
}
