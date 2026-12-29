//! Nhận diện phần cứng bằng thông tin hệ điều hành, không gửi đi đâu.

use std::path::Path;
use sysinfo::{Disks, System};

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Hardware {
    pub cpu: String,
    pub cores: usize,
    pub ram: u64,
    /// Apple Silicon: GPU dùng chung RAM.
    pub unified_memory: bool,
    /// Tên và VRAM của GPU rời, chỉ có khi trình điều khiển NVIDIA trả lời.
    pub gpu: Option<(String, u64)>,
}

pub fn detect() -> Hardware {
    let sys = System::new().ok().map(|mut s| {
        s.refresh_memory();
        s.refresh_cpu_all();
        s
    });
    let cpus = sys.as_ref().map_or(&[][..], |s| s.cpus());
    Hardware {
        cpu: cpus.first().map(|c| c.brand().trim().to_string()).unwrap_or_default(),
        cores: cpus.len(),
        ram: sys.as_ref().map_or(0, System::total_memory),
        unified_memory: cfg!(all(target_os = "macos", target_arch = "aarch64")),
        gpu: nvidia(),
    }
}

fn nvidia() -> Option<(String, u64)> {
    if cfg!(target_os = "macos") {
        return None;
    }
    let out = std::process::Command::new("nvidia-smi")
        .args(["--query-gpu=name,memory.total", "--format=csv,noheader,nounits"])
        .output()
        .ok()?;
    let text = String::from_utf8_lossy(&out.stdout);
    let (name, mib) = text.lines().next()?.rsplit_once(',')?;
    Some((name.trim().into(), mib.trim().parse::<u64>().ok()? << 20))
}

/// Dung lượng trống của ổ chứa `path`.
pub fn free_disk(path: &Path) -> u64 {
    let real = path.canonicalize().unwrap_or_else(|_| path.to_path_buf());
    let disks = Disks::new_with_refreshed_list().ok();
    disks
        .iter()
        .flat_map(|d| d.iter())
        .filter(|d| real.starts_with(d.mount_point()))
        .max_by_key(|d| d.mount_point().as_os_str().len())
        .map_or(0, |d| d.available_space())
}
