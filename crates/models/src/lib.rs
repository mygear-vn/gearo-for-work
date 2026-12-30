//! Danh mục, tải, kiểm tra và cài đặt model cùng engine.

pub mod download;
pub mod engine;
pub mod gguf;
pub mod hardware;
pub mod local;
pub mod select;

use serde::Deserialize;
use std::sync::LazyLock;

#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Backend {
    Metal,
    Cuda13,
    Cuda12,
    OpenCl,
    Vulkan,
    Cpu,
}

impl Backend {
    pub fn name(self) -> &'static str {
        match self {
            Backend::Metal => "Metal",
            Backend::Cuda13 => "CUDA 13",
            Backend::Cuda12 => "CUDA 12",
            Backend::OpenCl => "OpenCL",
            Backend::Vulkan => "Vulkan",
            Backend::Cpu => "CPU",
        }
    }
}

#[derive(Clone, Debug, Deserialize)]
pub struct EngineEntry {
    pub id: String,
    pub os: String,
    pub arch: String,
    pub backend: Backend,
    pub version: String,
    /// Đã chạy thật trên thiết bị thuộc nền tảng này hay chưa.
    pub tested: bool,
    pub license: String,
    /// Gói chính, và thư viện chạy kèm nếu có. Tất cả giải nén vào cùng một chỗ.
    pub files: Vec<Source>,
}

#[derive(Clone, Debug, Deserialize)]
pub struct ModelEntry {
    pub id: String,
    pub name: String,
    pub quantization: String,
    pub license: String,
    pub note_vi: String,
    pub note_en: String,
    pub file: String,
    #[serde(flatten)]
    pub source: Source,
    /// Các phần còn lại của model chia nhiều file; engine tự tìm chúng cạnh file đầu.
    #[serde(default)]
    pub parts: Vec<Part>,
    /// Model nhỏ đoán trước vài chữ để model chính chỉ phải kiểm tra lại. Câu trả lời không đổi.
    pub draft: Option<Part>,
    pub context_max: u32,
    pub kv_bytes_per_token: u64,
    /// Phần KV cache cố định của các lớp chỉ nhìn một cửa sổ ngắn.
    pub fixed_bytes: u64,
    /// Số byte trọng số phải đọc cho mỗi chữ; nhỏ hơn file nhiều nếu là model MoE.
    pub active_bytes: u64,
    /// Thứ tự chất lượng trong danh mục, lớn hơn là tốt hơn.
    pub rank: u32,
}

#[derive(Clone, Debug, Deserialize)]
pub struct Part {
    pub file: String,
    #[serde(flatten)]
    pub source: Source,
}

#[derive(Clone, Debug, Deserialize)]
pub struct Source {
    pub url: String,
    pub hosts: Vec<String>,
    pub size: u64,
    pub sha256: String,
}

#[derive(Deserialize)]
pub struct Catalog {
    pub engines: Vec<EngineEntry>,
    pub models: Vec<ModelEntry>,
}

/// Danh mục là dữ liệu, không phải logic: thêm model chỉ cần sửa `catalog.json`.
pub fn catalog() -> &'static Catalog {
    static CATALOG: LazyLock<Catalog> =
        LazyLock::new(|| serde_json::from_str(include_str!("../catalog.json")).expect("catalog.json is valid"));
    &CATALOG
}

impl Catalog {
    pub fn engine(&self, id: &str) -> Option<&EngineEntry> {
        self.engines.iter().find(|e| e.id == id)
    }

    pub fn model(&self, id: &str) -> Option<&ModelEntry> {
        self.models.iter().find(|m| m.id == id)
    }
}

impl EngineEntry {
    pub fn size(&self) -> u64 {
        self.files.iter().map(|f| f.size).sum()
    }
}

impl ModelEntry {
    /// Mọi file cần tải, file chính đứng đầu.
    pub fn files(&self) -> impl Iterator<Item = (&str, &Source)> {
        let rest = self.parts.iter().chain(&self.draft).map(|p| (p.file.as_str(), &p.source));
        std::iter::once((self.file.as_str(), &self.source)).chain(rest)
    }

    pub fn size(&self) -> u64 {
        self.files().map(|(_, s)| s.size).sum()
    }

    /// Ước lượng bộ nhớ: trọng số + KV cache + phần đệm tính toán. Không phải số đo.
    pub fn estimated_memory(&self, context: u32) -> u64 {
        self.size()
            + self.kv_bytes_per_token * u64::from(context.min(self.context_max))
            + self.fixed_bytes
            + 400_000_000
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn catalog_is_pinned_and_https() {
        let c = catalog();
        for s in c.engines.iter().flat_map(|e| &e.files).chain(c.models.iter().flat_map(|m| m.files().map(|(_, s)| s)))
        {
            assert!(s.url.starts_with("https://"), "{}", s.url);
            assert_eq!(s.sha256.len(), 64);
            assert!(!s.url.contains("/main/"), "phải ghim revision: {}", s.url);
        }
    }
}
