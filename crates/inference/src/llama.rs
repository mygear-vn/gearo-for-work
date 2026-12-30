//! `llama-server` chạy như tiến trình con, có khóa riêng mỗi lần chạy và nằm trong sandbox nếu
//! hệ điều hành hỗ trợ. Kênh nói chuyện là Unix socket trong thư mục 0700; riêng Windows dùng
//! cổng 127.0.0.1 do hệ điều hành chọn, đọc từ log của chính tiến trình con.

use crate::chat::{self, Ask, Delta, Outcome, Turn};
use gfw_core::{Error, Result, private_dir};
use gfw_security::sandbox::{self, Isolation, Spec};
use serde::Deserialize;
use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::io::{AsyncBufReadExt, BufReader};
use tokio::process::Child;
use tokio::task::JoinHandle;

const LOG_LINES: usize = 400;
const PROBE_TIMEOUT: Duration = Duration::from_secs(60);
const LOAD_TIMEOUT: Duration = Duration::from_secs(300);

/// Dấu hiệu nhận ra engine do ứng dụng này mở, dùng để dọn tiến trình mồ côi.
pub const RUN_DIR_PREFIX: &str = "gfw-run-";

struct RunDir(PathBuf);

impl Drop for RunDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

impl RunDir {
    fn new() -> Result<Self> {
        let name = format!("{RUN_DIR_PREFIX}{}", &uuid::Uuid::new_v4().simple().to_string()[..12]);
        // Không canonicalize trên Windows: đường dẫn dạng \\?\ làm engine không mở được file.
        let base = std::env::temp_dir();
        let base = if cfg!(windows) { base } else { base.canonicalize()? };
        let dir = Self(base.join(name));
        private_dir(&dir.0)?;
        Ok(dir)
    }
}

/// Môi trường gần như trống: không lộ token của người dùng, không nhận cờ LLAMA_* lạ.
fn clean_env(cmd: &mut tokio::process::Command, engine_dir: &Path, run_dir: &Path) {
    cmd.env_clear().env("HOME", run_dir).env("TMPDIR", run_dir).current_dir(run_dir);
    if cfg!(target_os = "linux") {
        // Thư viện CUDA nằm cạnh engine.
        cmd.env("LD_LIBRARY_PATH", engine_dir);
    }
    #[cfg(windows)]
    {
        // Thiếu các biến này Windows không nạp được trình điều khiển GPU.
        for key in ["SystemRoot", "SystemDrive", "windir", "ProgramData", "ProgramFiles"] {
            if let Some(v) = std::env::var_os(key) {
                cmd.env(key, v);
            }
        }
        cmd.env("TEMP", run_dir).env("TMP", run_dir).env("LOCALAPPDATA", run_dir);
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
}

/// Chạy thử bộ chạy vừa cài và trả về các GPU nó thấy: (tên, bộ nhớ).
/// Lỗi nếu nó không khởi động được, ví dụ thiếu thư viện hệ thống.
pub async fn probe(exe: &Path) -> Result<Vec<(String, u64)>> {
    let exe = resolve(exe).map_err(|_| Error::EngineMissing)?;
    let dir = RunDir::new()?;
    let engine_dir = exe.parent().unwrap_or(&exe);
    let (mut cmd, _) = sandbox::command(&Spec {
        exe: &exe,
        engine_dir,
        files: &[],
        run_dir: &dir.0,
        cache: None,
        socket: Some(&dir.0),
    });
    clean_env(&mut cmd, engine_dir, &dir.0);
    cmd.arg("--list-devices").stdin(Stdio::null()).kill_on_drop(true);
    let out = tokio::time::timeout(PROBE_TIMEOUT, cmd.output())
        .await
        .map_err(|_| Error::Engine("the engine did not respond".into()))??;
    let text = |b: &[u8]| String::from_utf8_lossy(b).into_owned();
    if !out.status.success() {
        let stderr = text(&out.stderr);
        return Err(classify_exit(&out.status.to_string(), stderr.lines()));
    }
    Ok(format!("{}\n{}", text(&out.stdout), text(&out.stderr)).lines().filter_map(parse_device).collect())
}

/// Đường dẫn thật, vì luật sandbox khớp theo đường dẫn thật.
fn resolve(path: &Path) -> std::io::Result<PathBuf> {
    if cfg!(windows) {
        path.metadata()?;
        return std::path::absolute(path);
    }
    path.canonicalize()
}

type Log = Arc<Mutex<VecDeque<String>>>;

/// Những gì cần nạp cho một lần chạy.
pub struct Load<'a> {
    pub model: &'a Path,
    /// Các phần còn lại của model chia nhiều file, nằm cạnh file đầu.
    pub parts: Vec<PathBuf>,
    /// Model đoán trước chữ (MTP), nếu có.
    pub draft: Option<PathBuf>,
    pub context: u32,
}

pub struct LlamaServer {
    child: Child,
    base: String,
    client: reqwest::Client,
    key: String,
    log: Log,
    log_task: JoinHandle<()>,
    pub run_dir: PathBuf,
    _guard: RunDir,
    pub pid: u32,
    pub model: PathBuf,
    pub requested_context: u32,
    /// Ngữ cảnh engine thực sự cấp.
    pub context: usize,
    pub isolation: Isolation,
    /// (số lớp trên GPU, tổng số lớp), đọc từ log của engine.
    pub gpu_layers: Option<(u32, u32)>,
}

impl LlamaServer {
    /// Mở engine và đợi nạp xong model. Bỏ future giữa chừng sẽ tắt tiến trình.
    /// `on_spawn` được gọi ngay khi có PID, trước khi nạp model.
    pub async fn start(exe: &Path, load: &Load<'_>, on_spawn: impl FnOnce(u32, &Path)) -> Result<Self> {
        Self::start_on(cfg!(windows), exe, load, on_spawn).await
    }

    async fn start_on(tcp: bool, exe: &Path, load: &Load<'_>, on_spawn: impl FnOnce(u32, &Path)) -> Result<Self> {
        let exe = resolve(exe).map_err(|_| Error::EngineMissing)?;
        let find = |p: &Path| resolve(p).map_err(|_| Error::InvalidFile(format!("{} (not found)", p.display())));
        let model = find(load.model)?;
        let parts = load.parts.iter().map(|p| find(p)).collect::<Result<Vec<_>>>()?;
        let draft = load.draft.as_deref().map(find).transpose()?;
        let files: Vec<&Path> = [&model].into_iter().chain(&parts).chain(&draft).map(PathBuf::as_path).collect();
        let guard = RunDir::new()?;
        let run_dir = guard.0.clone();

        let socket = run_dir.join("e.sock");
        let key = uuid::Uuid::new_v4().simple().to_string();
        let key_file = run_dir.join("key");
        write_private(&key_file, &key)?;

        let (mut cmd, isolation) = sandbox::command(&Spec {
            exe: &exe,
            engine_dir: exe.parent().unwrap_or(&exe),
            files: &files,
            run_dir: &run_dir,
            cache: None,
            socket: (!tcp).then_some(socket.as_path()),
        });
        cmd.arg("--model").arg(&model);
        // Đoán trước chữ không đổi câu trả lời, chỉ đổi tốc độ; số đo ở docs/adr/0006.
        match &draft {
            Some(d) => cmd.args(["--spec-type", "draft-mtp", "--spec-draft-model"]).arg(d),
            None => cmd.args(["--spec-type", "ngram-simple"]),
        };
        if tcp {
            cmd.args(["--host", "127.0.0.1", "--port", "0"]);
        } else {
            cmd.arg("--host").arg(&socket);
        }
        cmd.arg("--api-key-file").arg(&key_file);
        cmd.args(["--ctx-size", &load.context.to_string(), "--parallel", "1"]);
        cmd.args(["--offline", "--no-ui", "--no-slots"]);
        // Mặc định engine giữ tới 8 GB RAM cho prompt cũ; máy văn phòng không có chỗ cho việc đó.
        cmd.args(["--cache-ram", "0"]);
        // Mức 4 là mức thấp nhất có ghi số lớp chạy trên GPU.
        cmd.args(["--log-verbosity", "4"]);
        clean_env(&mut cmd, exe.parent().unwrap_or(&exe), &run_dir);
        cmd.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::piped()).kill_on_drop(true);
        let mut child = cmd.spawn()?;
        let pid = child.id().unwrap_or_default();
        on_spawn(pid, &run_dir);

        let log = Log::default();
        let stderr = child.stderr.take().ok_or_else(|| Error::Engine("no stderr".into()))?;
        let sink = log.clone();
        // Log chỉ nằm trong RAM, không ghi ra đĩa.
        let log_task = tokio::spawn(async move {
            let mut lines = BufReader::new(stderr).split(b'\n');
            while let Ok(Some(line)) = lines.next_segment().await {
                let mut l = lock(&sink);
                if l.len() == LOG_LINES {
                    l.pop_front();
                }
                l.push_back(String::from_utf8_lossy(&line).chars().take(500).collect());
            }
        });

        let builder = reqwest::Client::builder().no_proxy();
        #[cfg(unix)]
        let builder = if tcp { builder } else { builder.unix_socket(socket.as_path()) };
        let client = builder.build().map_err(|e| Error::Engine(e.to_string()))?;
        let mut server = Self {
            child,
            base: if tcp { String::new() } else { "http://localhost".into() },
            client,
            key,
            log,
            log_task,
            run_dir,
            _guard: guard,
            pid,
            model: load.model.to_path_buf(),
            requested_context: load.context,
            context: 0,
            isolation,
            gpu_layers: None,
        };
        tokio::time::timeout(LOAD_TIMEOUT, server.wait_ready())
            .await
            .map_err(|_| Error::Engine("the model took too long to load".into()))??;
        Ok(server)
    }

    async fn wait_ready(&mut self) -> Result<()> {
        loop {
            if let Some(e) = self.exit_error().await {
                return Err(e);
            }
            if self.base.is_empty()
                && let Some(base) = lock(&self.log).iter().find_map(|l| parse_address(l))
            {
                self.base = base;
            }
            if !self.base.is_empty()
                && let Ok(r) = self.client.get(format!("{}/health", self.base)).send().await
                && r.status().is_success()
            {
                break;
            }
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
        #[derive(Deserialize)]
        struct Props {
            default_generation_settings: Generation,
        }
        #[derive(Deserialize)]
        struct Generation {
            n_ctx: usize,
        }
        let props: Props = self
            .client
            .get(format!("{}/props", self.base))
            .bearer_auth(&self.key)
            .send()
            .await
            .and_then(reqwest::Response::error_for_status)
            .map_err(engine_error)?
            .json()
            .await
            .map_err(engine_error)?;
        self.context = props.default_generation_settings.n_ctx;
        self.gpu_layers = lock(&self.log).iter().rev().find_map(|l| parse_offload(l));
        Ok(())
    }

    /// `Some` nếu tiến trình đã thoát, kèm nguyên nhân suy từ log.
    pub async fn exit_error(&mut self) -> Option<Error> {
        let status = self.child.try_wait().ok()??;
        // Đợi đọc nốt stderr để có dòng lỗi cuối cùng.
        let _ = tokio::time::timeout(Duration::from_secs(1), &mut self.log_task).await;
        let log = lock(&self.log);
        Some(classify_exit(&status.to_string(), log.iter().map(String::as_str)))
    }

    /// Tắt engine và đợi hệ điều hành thu hồi xong tiến trình.
    pub async fn shutdown(mut self) {
        let _ = self.child.kill().await;
    }

    pub async fn count_tokens(&self, text: &str) -> Result<usize> {
        #[derive(Deserialize)]
        struct Tokens {
            tokens: Vec<serde::de::IgnoredAny>,
        }
        let t: Tokens = self
            .client
            .post(format!("{}/tokenize", self.base))
            .bearer_auth(&self.key)
            .json(&serde_json::json!({ "content": text }))
            .send()
            .await
            .and_then(reqwest::Response::error_for_status)
            .map_err(engine_error)?
            .json()
            .await
            .map_err(engine_error)?;
        Ok(t.tokens.len())
    }

    pub async fn chat(
        &mut self,
        turns: &[Turn],
        max_tokens: usize,
        thinking: bool,
        on: impl FnMut(Delta),
    ) -> Result<Outcome> {
        self.ask(Ask { turns, max_tokens, thinking, tools: None }, on).await
    }

    pub async fn ask(&mut self, ask: Ask<'_>, on: impl FnMut(Delta)) -> Result<Outcome> {
        let r = chat::stream(&self.client, &self.base, &self.key, ask, on).await;
        if r.is_err() {
            // Kết nối thường đứt trước khi hệ điều hành báo tiến trình đã thoát.
            for _ in 0..10 {
                if let Some(e) = self.exit_error().await {
                    return Err(e);
                }
                tokio::time::sleep(Duration::from_millis(50)).await;
            }
        }
        r
    }
}

fn engine_error(e: reqwest::Error) -> Error {
    Error::Engine(e.without_url().to_string())
}

fn lock(log: &Log) -> std::sync::MutexGuard<'_, VecDeque<String>> {
    log.lock().unwrap_or_else(|e| e.into_inner())
}

fn write_private(path: &Path, text: &str) -> Result<()> {
    use std::io::Write;
    let mut opts = std::fs::OpenOptions::new();
    opts.write(true).create_new(true);
    // Trên Windows, thư mục tạm của người dùng đã chỉ cho chính họ đọc.
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut opts, 0o600);
    let mut f = opts.open(path)?;
    Ok(f.write_all(text.as_bytes())?)
}

/// "... listening on http://127.0.0.1:52137". Chỉ nhận loopback.
fn parse_address(line: &str) -> Option<String> {
    let at = line.find("http://127.0.0.1:").filter(|_| line.contains("listening on"))?;
    let port: String = line[at + 17..].chars().take_while(char::is_ascii_digit).collect();
    let port: u16 = port.parse().ok().filter(|p| *p > 0)?;
    Some(format!("http://127.0.0.1:{port}"))
}

/// "  MTL0: Apple M1 (12124 MiB, 12123 MiB free)". Mục 0 MiB là thư viện CPU, bỏ qua.
fn parse_device(line: &str) -> Option<(String, u64)> {
    let (head, tail) = line.strip_prefix("  ")?.rsplit_once(" (")?;
    let mib: u64 = tail.split_once(" MiB, ")?.0.parse().ok()?;
    Some((head.split_once(": ")?.1.into(), mib << 20)).filter(|d| d.1 > 0)
}

fn parse_offload(line: &str) -> Option<(u32, u32)> {
    let (on, all) = line.split_once("offloaded ")?.1.split_once(" layers to GPU")?.0.split_once('/')?;
    Some((on.parse().ok()?, all.parse().ok()?))
}

fn classify_exit<'a>(status: &str, log: impl DoubleEndedIterator<Item = &'a str> + Clone) -> Error {
    const MEMORY: [&str; 4] = ["out of memory", "failed to allocate", "insufficient memory", "outofmemory"];
    let is_memory = |l: &str| MEMORY.iter().any(|m| l.to_lowercase().contains(m));
    if let Some(l) = log.clone().rev().find(|l| is_memory(l)) {
        return Error::OutOfMemory(l.trim().into());
    }
    let detail = log.rev().find(|l| l.to_lowercase().contains("error")).unwrap_or_default().trim();
    Error::EngineExited(if detail.is_empty() { status.into() } else { format!("{status}; {detail}") })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_engine_log() {
        assert_eq!(parse_offload("load_tensors: offloaded 29/29 layers to GPU"), Some((29, 29)));
        assert_eq!(parse_offload("nothing"), None);
        assert_eq!(
            parse_device("  MTL0: Apple M1 (12124 MiB, 12123 MiB free)"),
            Some(("Apple M1".into(), 12124 << 20))
        );
        assert_eq!(parse_device("  BLAS: Accelerate (0 MiB, 0 MiB free)"), None);
        assert_eq!(parse_device("Available devices:"), None);
        let up = "I srv  main: server is listening on http://127.0.0.1:52137";
        assert_eq!(parse_address(up).as_deref(), Some("http://127.0.0.1:52137"));
        assert_eq!(parse_address("server is listening on http://0.0.0.0:80"), None);
        assert_eq!(parse_address("see http://127.0.0.1:80"), None);
        let oom = ["ok", "ggml_metal: error: failed to allocate buffer", "exiting due to error"];
        assert!(matches!(classify_exit("exit status: 1", oom.into_iter()), Error::OutOfMemory(_)));
        assert!(matches!(classify_exit("signal: 9", ["ok"].into_iter()), Error::EngineExited(m) if m == "signal: 9"));
    }

    /// Kênh của Windows, chạy thử ở đây với engine thật:
    /// GEARO_ENGINE=<llama-server> GEARO_MODEL=<file.gguf> cargo test -p gfw-inference -- --ignored
    #[tokio::test]
    #[ignore = "cần engine và model thật"]
    async fn loopback_channel_with_a_real_engine() {
        let path = |k: &str| PathBuf::from(std::env::var(k).unwrap());
        let (exe, model) = (path("GEARO_ENGINE"), path("GEARO_MODEL"));
        let load = Load { model: &model, parts: vec![], draft: None, context: 2048 };
        println!("thiết bị: {:?}", probe(&exe).await.unwrap());
        let mut s = LlamaServer::start_on(true, &exe, &load, |_, _| {}).await.unwrap();
        assert!(s.base.starts_with("http://127.0.0.1:"));
        let bare = s.client.post(format!("{}/tokenize", s.base)).body("{}").send().await.unwrap();
        assert_eq!(bare.status(), 401, "không có khóa thì không được phục vụ");
        let turns = [Turn::new("user", "Xin chào")];
        let mut text = String::new();
        s.chat(&turns, 32, false, |d| {
            if let Delta::Text(t) = d {
                text += &t;
            }
        })
        .await
        .unwrap();
        assert!(!text.is_empty());
        s.shutdown().await;
    }
}
