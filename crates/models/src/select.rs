//! Chọn bộ chạy và model theo máy. Đây là ước lượng trước khi tải;
//! bộ chạy được chạy thử sau khi cài, xem `gfw_inference::llama::probe`.

use crate::download::required_space;
use crate::hardware::{Hardware, Vendor};
use crate::{Backend, Catalog, EngineEntry, ModelEntry};

/// Dưới mức này chữ hiện chậm hơn tốc độ đọc.
const COMFORTABLE: f64 = 8.0;
/// Phần băng thông bộ nhớ dùng được thật, ước lượng thận trọng.
const EFFICIENCY: f64 = 0.7;
const GIB: u64 = 1 << 30;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Fit {
    TooBig,
    Slow,
    Good,
}

impl Catalog {
    /// Các bộ chạy dùng được trên máy này, hợp nhất đứng đầu, CPU luôn đứng cuối.
    pub fn engines_for(&self, hw: &Hardware) -> Vec<&EngineEntry> {
        let mut list: Vec<_> = self
            .engines
            .iter()
            .filter(|e| e.os == hw.os && e.arch == hw.arch)
            .filter_map(|e| Some((priority(e.backend, hw)?, e)))
            .collect();
        list.sort_by_key(|(p, _)| *p);
        list.into_iter().map(|(_, e)| e).collect()
    }
}

/// `None` là không chạy được. Số nhỏ hơn được ưu tiên hơn.
fn priority(backend: Backend, hw: &Hardware) -> Option<u8> {
    let gpu = hw.gpu.as_ref();
    let vendor = gpu.map(|g| g.vendor);
    let nvidia = |driver: u32, compute: u32| {
        gpu.is_some_and(|g| g.vendor == Vendor::Nvidia && g.driver >= driver && g.compute >= compute)
    };
    match backend {
        Backend::Metal => (vendor == Some(Vendor::Apple)).then_some(0),
        // CUDA 13 cần trình điều khiển 580 và bỏ các đời trước Turing (7.5).
        Backend::Cuda13 => nvidia(580, 75).then_some(0),
        Backend::Cuda12 => nvidia(528, 50).then_some(1),
        Backend::OpenCl => (vendor == Some(Vendor::Qualcomm)).then_some(2),
        Backend::Vulkan => gpu.map(|_| 3),
        Backend::Cpu => Some(4),
    }
}

/// Băng thông bộ nhớ theo công bố của hãng, GB/s. Tốc độ sinh chữ gần như tỷ lệ với số này.
fn shared_bandwidth(hw: &Hardware) -> f64 {
    let cpu = hw.cpu.as_str();
    // GPU rời không làm RAM của máy nhanh hơn.
    match hw.gpu.as_ref().filter(|g| g.memory.is_none()).map(|g| g.vendor) {
        Some(Vendor::Apple) => match cpu {
            c if c.contains("Ultra") => 800.0,
            c if c.contains("Max") => 300.0,
            c if c.contains("Pro") => 150.0,
            "Apple M1" => 68.0,
            _ => 100.0,
        },
        Some(Vendor::Nvidia) => 273.0, // GB10
        _ if cpu.contains("Ryzen AI Max") => 256.0,
        _ => 50.0, // DDR5 hai kênh, đã trừ hao cho máy DDR4
    }
}

/// GPU rời chậm nhất còn đáng dùng; đủ để phân biệt với RAM.
const VRAM_BANDWIDTH: f64 = 250.0;

/// RAM dành cho AI: nửa máy tới 16 GB, tối đa 70% ở máy lớn hơn.
fn shared_budget(hw: &Hardware) -> u64 {
    hw.ram - (hw.ram / 10 * 3).max((8 * GIB).min(hw.ram / 2))
}

pub fn fit(m: &ModelEntry, hw: &Hardware, context: u32) -> Fit {
    fit_size(m.estimated_memory(context), m.active_bytes, hw)
}

/// Model ngoài danh mục: không biết KV cache và có phải MoE không, nên ước lượng dè dặt theo cỡ file.
pub fn fit_file(size: u64, hw: &Hardware) -> Fit {
    fit_size(size + size / 10 + 800_000_000, size, hw)
}

fn fit_size(need: u64, active: u64, hw: &Hardware) -> Fit {
    let vram = hw.gpu.as_ref().and_then(|g| g.memory).unwrap_or(0) / 10 * 9;
    if need > vram + shared_budget(hw) {
        return Fit::TooBig;
    }
    // Phần không vừa VRAM nằm ở RAM và chạy với tốc độ của RAM.
    let spilled = need.saturating_sub(vram) as f64 / need as f64;
    let active = active as f64 / 1e9;
    let seconds = active * ((1.0 - spilled) / VRAM_BANDWIDTH + spilled / shared_bandwidth(hw));
    if EFFICIENCY / seconds >= COMFORTABLE { Fit::Good } else { Fit::Slow }
}

/// Model tốt nhất vừa bộ nhớ, đủ nhanh và đủ chỗ trên ổ đĩa.
/// Máy quá yếu cho mọi model thì lấy model nhẹ nhất còn chạy được.
pub fn recommend<'a>(models: &'a [ModelEntry], hw: &Hardware, free_disk: u64, context: u32) -> Option<&'a ModelEntry> {
    let usable =
        |want: Fit| models.iter().filter(move |m| fit(m, hw, context) == want && required_space(m.size()) <= free_disk);
    usable(Fit::Good).max_by_key(|m| m.rank).or_else(|| usable(Fit::Slow).min_by_key(|m| m.active_bytes))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::catalog;
    use crate::hardware::Gpu;

    fn pc(os: &str, arch: &str, ram: u64, gpu: Option<Gpu>) -> Hardware {
        Hardware { os: os.into(), arch: arch.into(), ram: ram * GIB, gpu, ..Default::default() }
    }

    fn gpu(vendor: Vendor, vram: Option<u64>, driver: u32, compute: u32) -> Option<Gpu> {
        Some(Gpu { vendor, name: String::new(), memory: vram.map(|g| g * GIB), driver, compute })
    }

    fn mac(chip: &str, ram: u64) -> Hardware {
        Hardware { cpu: chip.into(), ..pc("macos", "aarch64", ram, gpu(Vendor::Apple, None, 0, 0)) }
    }

    #[test]
    fn engine_order_follows_the_machine() {
        use Backend::*;
        let order = |hw: &Hardware| catalog().engines_for(hw).iter().map(|e| e.backend).collect::<Vec<_>>();
        let nv = |v, d, c| gpu(Vendor::Nvidia, v, d, c);
        assert_eq!(order(&mac("Apple M1", 16)), [Metal]);
        // GB10: ARM64, CUDA, bộ nhớ hợp nhất.
        assert_eq!(order(&pc("linux", "aarch64", 119, nv(None, 580, 121))), [Cuda13, Vulkan, Cpu]);
        assert_eq!(order(&pc("windows", "x86_64", 32, nv(Some(12), 581, 89))), [Cuda13, Cuda12, Vulkan, Cpu]);
        // Trình điều khiển cũ, rồi card đời Pascal.
        assert_eq!(order(&pc("windows", "x86_64", 32, nv(Some(12), 551, 89))), [Cuda12, Vulkan, Cpu]);
        assert_eq!(order(&pc("linux", "x86_64", 32, nv(Some(8), 580, 61))), [Cuda12, Vulkan, Cpu]);
        assert_eq!(order(&pc("linux", "x86_64", 32, nv(Some(8), 470, 61))), [Vulkan, Cpu]);
        assert_eq!(order(&pc("linux", "x86_64", 32, gpu(Vendor::Amd, Some(16), 0, 0))), [Vulkan, Cpu]);
        assert_eq!(order(&pc("windows", "x86_64", 16, gpu(Vendor::Intel, None, 0, 0))), [Vulkan, Cpu]);
        assert_eq!(order(&pc("windows", "aarch64", 16, gpu(Vendor::Qualcomm, None, 0, 0))), [OpenCl, Vulkan, Cpu]);
        assert_eq!(order(&pc("linux", "aarch64", 8, None)), [Cpu]);
        assert!(order(&pc("macos", "x86_64", 16, None)).is_empty());
        assert!(order(&pc("freebsd", "x86_64", 16, None)).is_empty());
    }

    #[test]
    fn model_follows_memory_speed_and_disk() {
        let pick = |hw: &Hardware, disk_gb: u64| {
            recommend(&catalog().models, hw, disk_gb * 1_000_000_000, 8192).map(|m| m.id.as_str())
        };
        let nv = |v| gpu(Vendor::Nvidia, v, 580, 121);
        // Bộ nhớ hợp nhất.
        assert_eq!(pick(&mac("Apple M1", 8), 200), Some("qwen3-4b-q4"));
        assert_eq!(pick(&mac("Apple M1", 16), 200), Some("gemma-4-e4b-q4"));
        assert_eq!(pick(&mac("Apple M2", 24), 200), Some("gemma-4-26b-a4b-q4"));
        assert_eq!(pick(&mac("Apple M4 Pro", 24), 200), Some("gemma-4-26b-a4b-q4"));
        assert_eq!(pick(&mac("Apple M4 Pro", 48), 200), Some("qwen4-35b-a3b-q4"));
        assert_eq!(pick(&mac("Apple M4 Max", 36), 200), Some("gemma-4-31b-q4"));
        assert_eq!(pick(&mac("Apple M4 Max", 64), 200), Some("qwen4-35b-a3b-q4"));
        assert_eq!(pick(&pc("linux", "aarch64", 119, nv(None)), 500), Some("gpt-oss-120b"));
        // GPU rời.
        assert_eq!(pick(&pc("windows", "x86_64", 32, nv(Some(8))), 200), Some("gemma-4-26b-a4b-q4"));
        assert_eq!(pick(&pc("windows", "x86_64", 16, nv(Some(12))), 200), Some("gemma-4-26b-a4b-q4"));
        assert_eq!(pick(&pc("linux", "x86_64", 32, gpu(Vendor::Amd, Some(24), 0, 0)), 200), Some("qwen4-35b-a3b-q4"));
        // Chỉ CPU: model MoE chỉ đọc một phần nhỏ trọng số mỗi chữ nên vẫn nhanh.
        assert_eq!(pick(&pc("linux", "x86_64", 32, None), 200), Some("gemma-4-26b-a4b-q4"));
        assert_eq!(pick(&pc("linux", "x86_64", 16, None), 200), Some("gemma-4-e4b-q4"));
        // Hết ổ đĩa, hết RAM.
        assert_eq!(pick(&mac("Apple M4 Max", 64), 5), Some("qwen3-4b-q4"));
        assert_eq!(pick(&mac("Apple M4 Max", 64), 1), None);
        assert_eq!(pick(&pc("linux", "x86_64", 1, None), 200), None);
    }
}
