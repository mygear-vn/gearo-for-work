//! `llama-server` chạy như tiến trình con: chỉ nghe Unix socket trong thư mục 0700,
//! có khóa riêng mỗi lần chạy, và nằm trong sandbox nếu hệ điều hành hỗ trợ.

use crate::chat::{self, Delta, Outcome, Turn};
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

const BASE: &str = "http://localhost";
const LOG_LINES: usize = 400;
const LOAD_TIMEOUT: Duration = Duration::from_secs(300);

/// Dấu hiệu nhận ra engine do ứng dụng này mở, dùng để dọn tiến trình mồ côi.
pub const RUN_DIR_PREFIX: &str = "gfw-run-";

struct RunDir(PathBuf);

impl Drop for RunDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

type Log = Arc<Mutex<VecDeque<String>>>;

pub struct LlamaServer {
    child: Child,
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
    pub async fn start(exe: &Path, model: &Path, context: u32, on_spawn: impl FnOnce(u32, &Path)) -> Result<Self> {
        let exe = exe.canonicalize().map_err(|_| Error::EngineMissing)?;
        let real_model =
            model.canonicalize().map_err(|_| Error::InvalidFile(format!("{} (not found)", model.display())))?;
        let run_dir = std::env::temp_dir()
            .canonicalize()?
            .join(format!("{RUN_DIR_PREFIX}{}", &uuid::Uuid::new_v4().simple().to_string()[..12]));
        private_dir(&run_dir)?;
        let guard = RunDir(run_dir.clone());

        let socket = run_dir.join("e.sock");
        let key = uuid::Uuid::new_v4().simple().to_string();
        let key_file = run_dir.join("key");
        write_private(&key_file, &key)?;

        let (mut cmd, isolation) = sandbox::command(&Spec {
            exe: &exe,
            engine_dir: exe.parent().unwrap_or(&exe),
            model: &real_model,
            run_dir: &run_dir,
            socket: &socket,
        });
        cmd.arg("--model").arg(&real_model);
        cmd.arg("--host").arg(&socket);
        cmd.arg("--api-key-file").arg(&key_file);
        cmd.args(["--ctx-size", &context.to_string(), "--parallel", "1"]);
        cmd.args(["--offline", "--no-ui", "--no-slots"]);
        // Mặc định engine giữ tới 8 GB RAM cho prompt cũ; máy văn phòng không có chỗ cho việc đó.
        cmd.args(["--cache-ram", "0"]);
        // Mức 4 là mức thấp nhất có ghi số lớp chạy trên GPU.
        cmd.args(["--log-verbosity", "4"]);
        // Môi trường trống: không lộ token của người dùng, không nhận cờ LLAMA_* lạ.
        cmd.env_clear().env("HOME", &run_dir).env("TMPDIR", &run_dir).current_dir(&run_dir);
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

        let client = reqwest::Client::builder()
            .unix_socket(socket.as_path())
            .no_proxy()
            .build()
            .map_err(|e| Error::Engine(e.to_string()))?;
        let mut server = Self {
            child,
            client,
            key,
            log,
            log_task,
            run_dir,
            _guard: guard,
            pid,
            model: model.to_path_buf(),
            requested_context: context,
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
            if let Ok(r) = self.client.get(format!("{BASE}/health")).send().await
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
            .get(format!("{BASE}/props"))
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
            .post(format!("{BASE}/tokenize"))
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
        let r = chat::stream(&self.client, BASE, &self.key, turns, max_tokens, thinking, on).await;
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
    use std::os::unix::fs::OpenOptionsExt;
    let mut f = std::fs::OpenOptions::new().write(true).create_new(true).mode(0o600).open(path)?;
    Ok(f.write_all(text.as_bytes())?)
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
        let oom = ["ok", "ggml_metal: error: failed to allocate buffer", "exiting due to error"];
        assert!(matches!(classify_exit("exit status: 1", oom.into_iter()), Error::OutOfMemory(_)));
        assert!(matches!(classify_exit("signal: 9", ["ok"].into_iter()), Error::EngineExited(m) if m == "signal: 9"));
    }
}
