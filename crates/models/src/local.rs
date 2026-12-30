//! Tìm model GGUF mà ứng dụng khác đã tải về máy này, để dùng ngay thay vì tải lại.
//! Chỉ đọc phần đầu file ở các thư mục model quen thuộc; không sao chép, không sửa gì.
//! Không quét Desktop, Tài liệu hay Tải về: ở đó macOS sẽ hỏi quyền mà người dùng không hiểu vì sao.

use crate::gguf;
use serde_json::Value;
use std::collections::HashSet;
use std::path::{Path, PathBuf};

const MAX_DEPTH: usize = 7;
const MAX_ENTRIES: usize = 20_000;
/// Nhỏ hơn mức này không phải model trò chuyện.
const MIN_SIZE: u64 = 50_000_000;

#[derive(Clone, Debug, PartialEq)]
pub struct Found {
    /// Đường dẫn thật, đã qua mọi liên kết.
    pub path: PathBuf,
    pub name: String,
    /// Ứng dụng đã tải model này.
    pub app: &'static str,
    pub size: u64,
    pub context_max: u32,
}

/// Các thư mục cần xem.
pub struct Places {
    /// Quét mọi file GGUF bên trong.
    pub folders: Vec<(&'static str, PathBuf)>,
    /// Thư mục `models` của Ollama, nơi file không mang tên model.
    pub ollama: Vec<PathBuf>,
}

impl Places {
    pub fn standard(own: PathBuf) -> Self {
        let var = |k: &str| std::env::var_os(k).filter(|v| !v.is_empty()).map(PathBuf::from);
        let mut p = Self { folders: vec![("Gearo", own)], ollama: vec![] };
        p.ollama.extend(var("OLLAMA_MODELS"));
        p.folders
            .extend(var("HF_HUB_CACHE").or_else(|| var("HF_HOME").map(|h| h.join("hub"))).map(|h| ("Hugging Face", h)));
        p.folders.extend(var("LLAMA_CACHE").map(|h| ("llama.cpp", h)));
        let Some(home) = var("HOME").or_else(|| var("USERPROFILE")) else { return p };
        p.ollama.push(home.join(".ollama/models"));
        let (cache, data) = if cfg!(target_os = "macos") {
            (home.join("Library/Caches"), home.join("Library/Application Support"))
        } else if cfg!(windows) {
            let of = |k, d: &str| var(k).unwrap_or_else(|| home.join(d));
            (of("LOCALAPPDATA", "AppData/Local"), of("APPDATA", "AppData/Roaming"))
        } else {
            p.ollama.push("/usr/share/ollama/.ollama/models".into());
            (home.join(".cache"), home.join(".config"))
        };
        // Người dùng có thể đã dời kho của LM Studio sang chỗ khác.
        let moved = std::fs::read(home.join(".lmstudio/settings.json")).ok();
        let moved = moved.and_then(|b| serde_json::from_slice::<Value>(&b).ok());
        p.folders.extend(moved.and_then(|v| Some(("LM Studio", v["downloadsFolder"].as_str()?.into()))));
        p.folders.extend([
            ("LM Studio", home.join(".lmstudio/models")),
            ("LM Studio", home.join(".cache/lm-studio/models")),
            ("Hugging Face", home.join(".cache/huggingface/hub")),
            ("llama.cpp", cache.join("llama.cpp")),
            ("Jan", data.join("Jan/data/llamacpp/models")),
            ("GPT4All", data.join("nomic.ai/GPT4All")),
        ]);
        p
    }
}

/// Model trò chuyện tìm thấy, lớn trước. Mỗi file chỉ hiện một lần.
pub fn find(places: &Places) -> Vec<Found> {
    let mut files = vec![];
    for dir in &places.ollama {
        ollama(dir, &mut files);
    }
    for (app, dir) in &places.folders {
        let mut paths = vec![];
        walk(dir, 0, &mut 0, &mut paths);
        files.extend(paths.into_iter().map(|p| (*app, p.file_stem().unwrap_or_default().to_string_lossy().into(), p)));
    }
    let mut seen = HashSet::new();
    let mut found: Vec<_> =
        files.into_iter().filter_map(|(app, name, path)| usable(app, name, &path, &mut seen)).collect();
    found.sort_by(|a, b| b.size.cmp(&a.size).then_with(|| a.name.cmp(&b.name)));
    found
}

fn usable(app: &'static str, name: String, path: &Path, seen: &mut HashSet<PathBuf>) -> Option<Found> {
    let low = name.to_lowercase();
    // Phần đọc ảnh, phần tăng tốc, model tìm kiếm và model chia nhiều file không tự trò chuyện được.
    if ["mmproj", "mtp-"].iter().any(|p| low.starts_with(p))
        || ["embed", "rerank", "-of-0"].iter().any(|w| low.contains(w))
    {
        return None;
    }
    let path = path.canonicalize().ok()?;
    let size = path.metadata().ok()?.len();
    if size < MIN_SIZE || !seen.insert(path.clone()) {
        return None;
    }
    let info = gguf::inspect(&path).ok()?;
    // `gptoss` là dạng riêng của Ollama, llama.cpp không đọc được.
    if ["bert", "embed", "clip"].iter().any(|w| info.architecture.contains(w)) || info.architecture == "gptoss" {
        return None;
    }
    Some(Found { path, name, app, size, context_max: info.context_max })
}

fn walk(dir: &Path, depth: usize, count: &mut usize, out: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else { return };
    for e in entries.flatten() {
        *count += 1;
        if *count > MAX_ENTRIES {
            return;
        }
        let Ok(kind) = e.file_type() else { continue };
        let path = e.path();
        // Không theo liên kết thư mục. Hugging Face để file sau liên kết nên file thì theo.
        if kind.is_dir() {
            if depth < MAX_DEPTH {
                walk(&path, depth + 1, count, out);
            }
        } else if path.extension().is_some_and(|x| x.eq_ignore_ascii_case("gguf")) {
            out.push(path);
        }
    }
}

/// Ollama ghi tên model trong `manifests/<máy chủ>/<chủ>/<model>/<nhãn>`, trỏ tới file trong `blobs`.
fn ollama(dir: &Path, out: &mut Vec<(&'static str, String, PathBuf)>) {
    let names = |p: &Path| -> Vec<(String, PathBuf)> {
        let list = std::fs::read_dir(p).into_iter().flatten().flatten();
        list.map(|e| (e.file_name().to_string_lossy().into_owned(), e.path()))
            .filter(|(n, _)| !n.starts_with('.'))
            .collect()
    };
    for (host, p) in names(&dir.join("manifests")) {
        for (owner, p) in names(&p) {
            for (model, p) in names(&p) {
                for (tag, p) in names(&p) {
                    let Some(blob) = blob(&p) else { continue };
                    let name = match (host.as_str(), owner.as_str()) {
                        ("registry.ollama.ai", "library") => format!("{model}:{tag}"),
                        _ => format!("{owner}/{model}:{tag}"),
                    };
                    out.push(("Ollama", name, dir.join("blobs").join(blob)));
                }
            }
        }
    }
}

fn blob(manifest: &Path) -> Option<String> {
    if manifest.metadata().ok()?.len() > 1 << 20 {
        return None;
    }
    let v: Value = serde_json::from_slice(&std::fs::read(manifest).ok()?).ok()?;
    let layer = v["layers"].as_array()?.iter().find(|l| l["mediaType"] == "application/vnd.ollama.image.model")?;
    let hash = layer["digest"].as_str()?.strip_prefix("sha256:")?;
    // Mã băm thành tên file, nên không được chứa gì khác.
    (hash.len() == 64 && hash.bytes().all(|b| b.is_ascii_hexdigit())).then(|| format!("sha256-{hash}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// File GGUF rỗng ruột đủ lớn; phần sau là vùng trống nên không chiếm ổ đĩa.
    fn model(path: &Path, arch: &str, size: u64) {
        let s = |v: &str| [&(v.len() as u64).to_le_bytes()[..], v.as_bytes()].concat();
        let mut b = b"GGUF".to_vec();
        b.extend([3u32.to_le_bytes().to_vec(), 0u64.to_le_bytes().to_vec(), 2u64.to_le_bytes().to_vec()].concat());
        b.extend([s("general.architecture"), 8u32.to_le_bytes().into(), s(arch)].concat());
        b.extend(
            [s(&format!("{arch}.context_length")), 4u32.to_le_bytes().into(), 4096u32.to_le_bytes().into()].concat(),
        );
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, b).unwrap();
        std::fs::OpenOptions::new().write(true).open(path).unwrap().set_len(size).unwrap();
    }

    #[test]
    fn finds_what_other_apps_downloaded() {
        let dir = tempfile::tempdir().unwrap();
        let d = dir.path();
        let (big, small) = (300_000_000, 60_000_000);
        model(&d.join("lm/chủ/kho/Qwen3-8B-Q4_K_M.gguf"), "qwen3", big);
        // Không trò chuyện được.
        model(&d.join("lm/chủ/kho/mmproj-Qwen3.gguf"), "qwen3", small);
        model(&d.join("lm/nomic/nomic-embed-text.gguf"), "nomic-bert", small);
        model(&d.join("lm/bge/bge-m3.gguf"), "bert", small);
        model(&d.join("lm/x/to-00001-of-00002.gguf"), "llama", small);
        model(&d.join("lm/x/nhỏ.gguf"), "llama", 1000);
        std::fs::write(d.join("lm/x/hỏng.gguf"), vec![0; 60_000_000]).unwrap();

        let hash = "ab".repeat(32);
        model(&d.join("ollama/blobs").join(format!("sha256-{hash}")), "gemma3", small + 1);
        let manifest = d.join("ollama/manifests/registry.ollama.ai/library/gemma3");
        std::fs::create_dir_all(&manifest).unwrap();
        let layer = |digest: &str| {
            format!(r#"{{"layers":[{{"mediaType":"application/vnd.ollama.image.model","digest":"sha256:{digest}"}}]}}"#)
        };
        std::fs::write(manifest.join("4b"), layer(&hash)).unwrap();
        std::fs::write(manifest.join("xấu"), layer("../../../etc/passwd")).unwrap();
        std::fs::write(manifest.join("hỏng"), "{").unwrap();

        #[cfg(unix)]
        {
            // Hugging Face: tên nằm ở liên kết, file thật mang mã băm.
            model(&d.join("hf/models--a/blobs/1234"), "llama", small);
            let snap = d.join("hf/models--a/snapshots/r1");
            std::fs::create_dir_all(&snap).unwrap();
            std::os::unix::fs::symlink("../../blobs/1234", snap.join("Llama-Q4.gguf")).unwrap();
            // Liên kết vòng không làm quét mãi.
            std::os::unix::fs::symlink(d, d.join("lm/vòng")).unwrap();
        }
        let places = Places {
            folders: vec![
                ("LM Studio", d.join("lm")),
                ("LM Studio", d.join("lm")),
                ("Hugging Face", d.join("hf")),
                ("Jan", d.join("không có")),
            ],
            ollama: vec![d.join("ollama")],
        };
        let found: Vec<_> = find(&places).into_iter().map(|f| (f.app, f.name)).collect();
        let expect = |a: &'static str, n: &str| (a, n.to_string());
        let mut want = vec![expect("LM Studio", "Qwen3-8B-Q4_K_M"), expect("Ollama", "gemma3:4b")];
        if cfg!(unix) {
            want.push(expect("Hugging Face", "Llama-Q4"));
        }
        assert_eq!(found, want);
    }
}
