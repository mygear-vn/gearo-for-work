//! Danh mục, tải, kiểm tra và cài đặt model cùng engine.

pub mod download;
pub mod engine;
pub mod gguf;
pub mod hardware;

use serde::Deserialize;
use std::sync::LazyLock;

#[derive(Clone, Debug, Deserialize)]
pub struct EngineEntry {
    pub id: String,
    pub os: String,
    pub arch: String,
    pub version: String,
    /// Đã chạy thật trên thiết bị thuộc nền tảng này hay chưa.
    pub tested: bool,
    pub license: String,
    #[serde(flatten)]
    pub source: Source,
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
    pub context_max: u32,
    pub kv_bytes_per_token: u64,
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
    pub fn engine_for_this_machine(&self) -> Option<&EngineEntry> {
        self.engines.iter().find(|e| e.os == std::env::consts::OS && e.arch == std::env::consts::ARCH)
    }

    pub fn model(&self, id: &str) -> Option<&ModelEntry> {
        self.models.iter().find(|m| m.id == id)
    }
}

impl ModelEntry {
    /// Ước lượng bộ nhớ: trọng số + KV cache + phần đệm tính toán. Không phải số đo.
    pub fn estimated_memory(&self, context: u32) -> u64 {
        self.source.size + self.kv_bytes_per_token * u64::from(context.min(self.context_max)) + 400_000_000
    }
}

/// Model lớn nhất dùng không quá nửa RAM và còn đủ chỗ trên ổ đĩa.
pub fn recommend(models: &[ModelEntry], ram: u64, free_disk: u64, context: u32) -> Option<&ModelEntry> {
    models
        .iter()
        .filter(|m| m.estimated_memory(context) <= ram / 2 && download::required_space(m.source.size) <= free_disk)
        .max_by_key(|m| m.source.size)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn catalog_is_pinned_and_https() {
        let c = catalog();
        for s in c.engines.iter().map(|e| &e.source).chain(c.models.iter().map(|m| &m.source)) {
            assert!(s.url.starts_with("https://"), "{}", s.url);
            assert_eq!(s.sha256.len(), 64);
            assert!(!s.url.contains("/main/"), "phải ghim revision: {}", s.url);
        }
    }

    #[test]
    fn recommendation_follows_ram_and_disk() {
        let models = &catalog().models;
        let pick = |ram_gib: u64, disk_gb: u64| {
            recommend(models, ram_gib << 30, disk_gb * 1_000_000_000, 8192).map(|m| m.id.as_str())
        };
        assert_eq!(pick(16, 100), Some("qwen3-8b-q4"));
        assert_eq!(pick(8, 100), Some("qwen3-4b-q4"));
        assert_eq!(pick(16, 3), Some("qwen3-1.7b-q8"));
        assert_eq!(pick(2, 100), None);
    }
}
