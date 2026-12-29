//! Nhận diện phần cứng bằng thông tin hệ điều hành, không gửi đi đâu.
//! Phần đọc hệ thống tách khỏi phần hiểu dữ liệu, để kiểm tra được cả những máy không có ở đây.

use std::path::Path;
use sysinfo::{Disks, System};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Vendor {
    Apple,
    Nvidia,
    Amd,
    Intel,
    Qualcomm,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Gpu {
    pub vendor: Vendor,
    pub name: String,
    /// VRAM riêng. `None` nghĩa là GPU dùng chung RAM: Apple Silicon, GB10, GPU tích hợp.
    pub memory: Option<u64>,
    /// Số chính của trình điều khiển NVIDIA, 0 nếu không phải NVIDIA.
    pub driver: u32,
    /// Đời kiến trúc NVIDIA nhân 10: 7.5 thành 75.
    pub compute: u32,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Hardware {
    pub os: String,
    pub arch: String,
    pub cpu: String,
    pub cores: usize,
    pub ram: u64,
    pub gpu: Option<Gpu>,
}

impl Hardware {
    pub fn shared_memory(&self) -> bool {
        self.gpu.as_ref().is_some_and(|g| g.memory.is_none())
    }
}

pub fn detect() -> Hardware {
    let sys = System::new().ok().map(|mut s| {
        s.refresh_memory();
        s.refresh_cpu_all();
        s
    });
    let cpus = sys.as_ref().map_or(&[][..], |s| s.cpus());
    let cpu = cpus.first().map(|c| c.brand().trim().to_string()).unwrap_or_default();
    Hardware {
        os: std::env::consts::OS.into(),
        arch: std::env::consts::ARCH.into(),
        gpu: gpus(&cpu).into_iter().max_by_key(|g| (g.vendor == Vendor::Nvidia, g.memory)),
        cores: cpus.len(),
        ram: sys.as_ref().map_or(0, System::total_memory),
        cpu,
    }
}

fn gpus(cpu: &str) -> Vec<Gpu> {
    if cfg!(target_os = "macos") {
        let apple = cfg!(target_arch = "aarch64");
        return apple.then(|| other(Vendor::Apple, cpu.into(), None)).into_iter().collect();
    }
    let mut found = nvidia(&run(
        "nvidia-smi",
        &["--query-gpu=name,memory.total,driver_version,compute_cap", "--format=csv,noheader,nounits"],
    ));
    if cfg!(windows) {
        const CLASS: &str = r"HKLM\SYSTEM\CurrentControlSet\Control\Class\{4d36e968-e325-11ce-bfc1-08002be10318}";
        let names = run("reg", &["query", CLASS, "/s", "/v", "DriverDesc"]);
        let sizes = run("reg", &["query", CLASS, "/s", "/v", "HardwareInformation.qwMemorySize"]);
        found.extend(windows(&names, &sizes));
    } else {
        found.extend(drm(Path::new("/sys/class/drm")));
    }
    found
}

/// Kết quả rỗng nếu máy không có chương trình này.
fn run(program: &str, args: &[&str]) -> String {
    let mut cmd = std::process::Command::new(program);
    cmd.args(args);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    cmd.output().map(|o| String::from_utf8_lossy(&o.stdout).into_owned()).unwrap_or_default()
}

fn other(vendor: Vendor, name: String, memory: Option<u64>) -> Gpu {
    Gpu { vendor, name, memory, driver: 0, compute: 0 }
}

/// GB10 và các chip NVIDIA dùng chung RAM trả lời "[N/A]" hoặc "Not Supported" ở cột bộ nhớ.
fn nvidia(csv: &str) -> Vec<Gpu> {
    csv.lines()
        .filter_map(|line| {
            let mut cols = line.rsplitn(4, ',').map(str::trim);
            let (compute, driver, memory, name) = (cols.next()?, cols.next()?, cols.next()?, cols.next()?);
            let driver = driver.split('.').next()?.parse().ok()?;
            let (major, minor) = compute.split_once('.').unwrap_or((compute, "0"));
            let compute = major.parse::<u32>().unwrap_or(0) * 10 + minor.parse::<u32>().unwrap_or(0);
            let memory = memory.parse::<u64>().ok().filter(|m| *m > 0).map(|mib| mib << 20);
            Some(Gpu { vendor: Vendor::Nvidia, name: name.into(), memory, driver, compute })
        })
        .collect()
}

/// GPU tích hợp cũng khai vài trăm MB đến 2 GB "VRAM", thực ra là RAM chia sẻ.
fn dedicated(memory: u64) -> Option<u64> {
    (memory >= 3_500_000_000).then_some(memory)
}

/// AMD và Intel trên Linux, đọc từ sysfs. NVIDIA đã có `nvidia-smi`; thiếu trình điều khiển
/// của hãng thì không dùng GPU đó.
fn drm(root: &Path) -> Vec<Gpu> {
    let Ok(cards) = std::fs::read_dir(root) else { return vec![] };
    let read = |p: std::path::PathBuf| std::fs::read_to_string(p).unwrap_or_default().trim().to_string();
    cards
        .flatten()
        .filter(|c| {
            // Bỏ các đầu nối màn hình như card0-HDMI-A-1.
            c.file_name().to_str().and_then(|n| n.strip_prefix("card")).is_some_and(|n| n.parse::<u32>().is_ok())
        })
        .filter_map(|c| {
            let dev = c.path().join("device");
            match read(dev.join("vendor")).as_str() {
                "0x1002" => {
                    let vram = read(dev.join("mem_info_vram_total")).parse().unwrap_or(0);
                    Some(other(Vendor::Amd, "AMD".into(), dedicated(vram)))
                }
                "0x8086" => Some(other(Vendor::Intel, "Intel".into(), None)),
                _ => None,
            }
        })
        .collect()
}

/// AMD, Intel và Qualcomm trên Windows, đọc từ registry của trình điều khiển màn hình.
fn windows(names: &str, sizes: &str) -> Vec<Gpu> {
    let sizes = registry(sizes);
    registry(names)
        .into_iter()
        .filter_map(|(key, name)| {
            let lower = name.to_lowercase();
            let vendor = if lower.contains("adreno") || lower.contains("qualcomm") {
                Vendor::Qualcomm
            } else if lower.contains("amd") || lower.contains("radeon") {
                Vendor::Amd
            } else if lower.contains("intel") {
                Vendor::Intel
            } else {
                return None;
            };
            let size = sizes
                .iter()
                .find(|s| s.0 == key)
                .and_then(|s| u64::from_str_radix(s.1.trim_start_matches("0x"), 16).ok());
            Some(other(vendor, name, size.and_then(dedicated)))
        })
        .collect()
}

/// `reg query` in khóa ở đầu dòng, giá trị thụt vào: tên, kiểu REG_, dữ liệu.
fn registry(text: &str) -> Vec<(String, String)> {
    let mut key = String::new();
    let mut out = vec![];
    for line in text.lines() {
        if line.starts_with("HKEY_") {
            key = line.trim().into();
        } else if let Some((_, rest)) = line.split_once("REG_")
            && let Some((_, value)) = rest.split_once(char::is_whitespace)
        {
            out.push((key.clone(), value.trim().into()));
        }
    }
    out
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nvidia_with_and_without_its_own_memory() {
        let g = nvidia("NVIDIA GeForce RTX 4070, 12282, 581.29, 8.9\nNVIDIA GB10, [N/A], 580.95.05, 12.1\n");
        assert_eq!((g[0].memory, g[0].driver, g[0].compute), (Some(12282 << 20), 581, 89));
        assert_eq!((g[1].name.as_str(), g[1].memory, g[1].compute), ("NVIDIA GB10", None, 121));
        assert_eq!(nvidia("NVIDIA GB10, Not Supported, 580.95.05, 12.1")[0].memory, None);
        assert!(nvidia("NVIDIA-SMI has failed because it couldn't communicate with the driver").is_empty());
        assert!(nvidia("").is_empty());
    }

    #[test]
    fn windows_registry_tells_shared_from_dedicated() {
        let names = "\r\nHKEY_LOCAL_MACHINE\\X\\0000\r\n    DriverDesc    REG_SZ    Intel(R) UHD Graphics 770\r\n\r\n\
                     HKEY_LOCAL_MACHINE\\X\\0001\r\n    DriverDesc    REG_SZ    AMD Radeon RX 7800 XT\r\n\
                     HKEY_LOCAL_MACHINE\\X\\0002\r\n    DriverDesc    REG_SZ    Qualcomm(R) Adreno(TM) X1-85 GPU\r\n\
                     HKEY_LOCAL_MACHINE\\X\\0003\r\n    DriverDesc    REG_SZ    Microsoft Basic Display Adapter\r\n";
        let sizes = "HKEY_LOCAL_MACHINE\\X\\0000\r\n    HardwareInformation.qwMemorySize    REG_QWORD    0x40000000\r\n\
                     HKEY_LOCAL_MACHINE\\X\\0001\r\n    HardwareInformation.qwMemorySize    REG_QWORD    0x3ff000000\r\n";
        let g = windows(names, sizes);
        assert_eq!(g.iter().map(|g| g.vendor).collect::<Vec<_>>(), [Vendor::Intel, Vendor::Amd, Vendor::Qualcomm]);
        assert_eq!(g[0].memory, None);
        assert_eq!(g[1].memory, Some(0x3_ff00_0000));
        assert_eq!(g[2].memory, None);
    }

    #[test]
    fn linux_sysfs_skips_connectors_and_unknown_vendors() {
        let dir = tempfile::tempdir().unwrap();
        let card = |name: &str, vendor: &str, vram: &str| {
            let d = dir.path().join(name).join("device");
            std::fs::create_dir_all(&d).unwrap();
            std::fs::write(d.join("vendor"), vendor).unwrap();
            std::fs::write(d.join("mem_info_vram_total"), vram).unwrap();
        };
        card("card0", "0x8086\n", "");
        card("card1", "0x1002\n", "17163091968\n");
        card("card2", "0x1002\n", "536870912\n");
        card("card3", "0x10de\n", "");
        card("card1-HDMI-A-1", "0x1002\n", "17163091968\n");
        let mut g: Vec<_> = drm(dir.path()).into_iter().map(|g| (g.vendor as u8, g.memory)).collect();
        g.sort();
        let (amd, intel) = (Vendor::Amd as u8, Vendor::Intel as u8);
        assert_eq!(g, [(amd, None), (amd, Some(17_163_091_968)), (intel, None)]);
    }
}
