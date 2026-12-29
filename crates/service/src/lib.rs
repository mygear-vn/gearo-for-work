//! Lớp ứng dụng: nối giao diện với lưu trữ, model và engine.
//! Giao diện chỉ đi qua `bus`; `Service` là lõi chạy phía sau.

#[cfg(not(unix))]
compile_error!("Milestone 1 chỉ hỗ trợ macOS và Linux; Windows cần kênh loopback có xác thực, xem docs/adr/0002.");

pub mod bus;
mod generate;

pub use gfw_core as core;
pub use gfw_models as models;
pub use gfw_security::sandbox::Isolation;
pub use gfw_storage::{AuditEntry, Conversation, Message, Metrics, ModelRecord, Role, Status};

use gfw_core::{Error, Paths, Result, Settings};
use gfw_inference::llama::{LlamaServer, RUN_DIR_PREFIX};
use gfw_models::download::{self, Progress, part_path};
use gfw_models::hardware::{self, Hardware};
use gfw_models::{ModelEntry, Source, catalog, gguf};
use gfw_security::net::NetGate;
use gfw_storage::Storage;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};
use sysinfo::{Pid, ProcessRefreshKind, ProcessesToUpdate, System, UpdateKind};
use tokio::runtime::Runtime;
use tokio_util::sync::CancellationToken;

#[derive(Clone, Debug, Default, PartialEq)]
pub enum Engine {
    #[default]
    Stopped,
    Loading,
    Ready {
        model: PathBuf,
        context: usize,
        isolation: Isolation,
        gpu_layers: Option<(u32, u32)>,
    },
}

#[derive(Clone, Debug)]
pub enum Phase {
    Running,
    Verifying,
    Paused,
    Failed(Arc<Error>),
}

#[derive(Clone, Debug, PartialEq)]
pub struct Transfer {
    pub phase: Phase,
    pub done: u64,
    pub total: u64,
    pub bytes_per_sec: f64,
}

#[derive(Clone, Debug)]
pub struct Generation {
    pub conversation: String,
    pub message_id: i64,
    pub text: String,
    pub thinking: bool,
    /// Số tin nhắn cũ không còn vừa ngữ cảnh.
    pub dropped: usize,
}

/// Trạng thái thay đổi liên tục; `bus` gửi phần khác biệt cho giao diện.
#[derive(Clone, Default)]
pub struct Live {
    pub engine: Engine,
    pub engine_memory: u64,
    pub memory_used: u64,
    pub memory_total: u64,
    pub generation: Option<Generation>,
    pub transfers: HashMap<String, Transfer>,
    pub importing: bool,
    pub error: Option<Arc<Error>>,
    pub hardware: Hardware,
    pub free_disk: u64,
    /// Tăng mỗi khi dữ liệu trong cơ sở dữ liệu đổi, để giao diện biết lúc nào cần đọc lại.
    pub revision: u64,
}

struct Inner {
    paths: Paths,
    storage: Storage,
    gate: NetGate,
    settings: Mutex<Settings>,
    live: Mutex<Live>,
    engine: tokio::sync::Mutex<Option<LlamaServer>>,
    transfers: Mutex<HashMap<String, CancellationToken>>,
    generation: Mutex<CancellationToken>,
    wake: Box<dyn Fn() + Send + Sync>,
    _instance: std::fs::File,
}

pub struct Service {
    inner: Arc<Inner>,
    runtime: Option<Runtime>,
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

impl Inner {
    fn live(&self, f: impl FnOnce(&mut Live)) {
        f(&mut lock(&self.live));
        (self.wake)();
    }

    fn fail(&self, e: Error) {
        self.live(|l| l.error = Some(Arc::new(e)));
    }

    /// Ghi nhật ký không được làm hỏng thao tác chính, nhưng lỗi vẫn phải hiện ra.
    fn audit(&self, action: &str, detail: &str) {
        if let Err(e) = self.storage.audit(action, detail) {
            self.fail(e);
        }
    }

    fn models_dir(&self) -> PathBuf {
        lock(&self.settings).models_dir.clone().unwrap_or_else(|| self.paths.default_models())
    }

    fn engine_exe(&self) -> Option<PathBuf> {
        gfw_models::engine::installed(&self.paths.engines(), catalog().engine_for_this_machine()?)
    }

    fn pid_file(&self) -> PathBuf {
        self.paths.data.join("engine.pid")
    }

    /// Ứng dụng bị tắt đột ngột có thể để lại engine đang giữ vài GB RAM.
    /// Chỉ tắt tiến trình có dòng lệnh chứa đúng thư mục tạm mà lần chạy trước ghi lại.
    fn reap_orphan(&self) {
        let Ok(text) = std::fs::read_to_string(self.pid_file()) else { return };
        let _ = std::fs::remove_file(self.pid_file());
        let Some((pid, run_dir)) = text.split_once('\n') else { return };
        let Ok(pid) = pid.parse::<u32>() else { return };
        if !run_dir.contains(RUN_DIR_PREFIX) {
            return;
        }
        let Ok(mut sys) = System::new() else { return };
        let pid = Pid::from_u32(pid);
        let want = ProcessRefreshKind::nothing().with_cmd(UpdateKind::Always);
        sys.refresh_processes_specifics(ProcessesToUpdate::Some(&[pid]), true, want);
        if let Some(p) = sys.process(pid)
            && p.cmd().iter().any(|a| a.to_string_lossy().contains(run_dir))
        {
            p.kill();
            self.audit("engine.reaped", "engine left over from a previous run");
        }
        let _ = std::fs::remove_dir_all(run_dir);
    }

    async fn monitor(self: Arc<Self>) {
        let Ok(mut sys) = System::new() else { return };
        let mut tick = 0u32;
        loop {
            sys.refresh_memory();
            let mut engine_memory = 0;
            // Không giành khóa: khi đang trả lời, lỗi engine do luồng trả lời báo.
            if let Ok(mut guard) = self.engine.try_lock()
                && let Some(server) = guard.as_mut()
                && let Some(e) = server.exit_error().await
            {
                *guard = None;
                self.audit("engine.exited", &e.to_string());
                self.live(|l| {
                    l.engine = Engine::Stopped;
                    l.error = Some(Arc::new(e));
                });
            }
            if let Ok(text) = std::fs::read_to_string(self.pid_file())
                && let Some(pid) = text.split_once('\n').and_then(|(p, _)| p.parse().ok())
            {
                let pid = Pid::from_u32(pid);
                sys.refresh_processes(ProcessesToUpdate::Some(&[pid]), true);
                engine_memory = sys.process(pid).map_or(0, |p| p.memory());
            }
            let disk = tick.is_multiple_of(5).then(|| hardware::free_disk(&self.models_dir()));
            self.live(|l| {
                l.engine_memory = engine_memory;
                l.memory_used = sys.used_memory();
                l.memory_total = sys.total_memory();
                l.free_disk = disk.unwrap_or(l.free_disk);
            });
            tick = tick.wrapping_add(1);
            tokio::time::sleep(Duration::from_secs(2)).await;
        }
    }

    async fn unload(&self) {
        if let Some(server) = self.engine.lock().await.take() {
            server.shutdown().await;
        }
        let _ = std::fs::remove_file(self.pid_file());
        self.live(|l| l.engine = Engine::Stopped);
    }

    async fn transfer(&self, key: &str, src: &Source, dest: &Path, cancel: &CancellationToken) -> Result<()> {
        let (mut since, mut mark, mut speed) = (Instant::now(), None, 0.0);
        let mut painted = Instant::now() - Duration::from_secs(1);
        let free = hardware::free_disk(dest.parent().unwrap_or(dest));
        download::download(&self.gate, src, dest, free, cancel, |p| match p {
            Progress::Bytes(done) => {
                let base = *mark.get_or_insert(done);
                let secs = since.elapsed().as_secs_f64();
                if secs >= 1.0 {
                    speed = done.saturating_sub(base) as f64 / secs;
                    (since, mark) = (Instant::now(), Some(done));
                }
                if painted.elapsed() >= Duration::from_millis(100) {
                    painted = Instant::now();
                    self.live(|l| {
                        if let Some(t) = l.transfers.get_mut(key) {
                            (t.done, t.bytes_per_sec) = (done, speed);
                        }
                    });
                }
            }
            Progress::Verifying => self.live(|l| {
                if let Some(t) = l.transfers.get_mut(key) {
                    (t.done, t.phase) = (t.total, Phase::Verifying);
                }
            }),
        })
        .await
    }
}

impl Service {
    /// `wake` được gọi từ luồng nền mỗi khi có gì cần vẽ lại.
    pub fn open(paths: Paths, wake: impl Fn() + Send + Sync + 'static) -> Result<Self> {
        paths.create()?;
        let instance = std::fs::File::create(paths.data.join("lock"))?;
        instance.try_lock().map_err(|_| Error::AlreadyRunning)?;
        let storage = Storage::open(&paths.db())?;
        let settings = storage.settings()?;
        let inner = Arc::new(Inner {
            gate: NetGate::new(settings.offline_lock),
            settings: Mutex::new(settings),
            live: Mutex::new(Live { hardware: hardware::detect(), ..Live::default() }),
            engine: tokio::sync::Mutex::new(None),
            transfers: Mutex::default(),
            generation: Mutex::default(),
            wake: Box::new(wake),
            _instance: instance,
            paths,
            storage,
        });
        inner.reap_orphan();
        inner.live(|l| l.free_disk = hardware::free_disk(&inner.models_dir()));

        // Bản tải dở từ lần trước hiện là "tạm dừng" để tiếp tục được.
        let mut partial: Vec<(&str, &Source, PathBuf)> =
            catalog().models.iter().map(|m| (m.id.as_str(), &m.source, inner.models_dir().join(&m.file))).collect();
        if let Some(e) = catalog().engine_for_this_machine() {
            partial.push((&e.id, &e.source, inner.paths.engines().join(format!("{}.tar.gz", e.id))));
        }
        for (id, src, dest) in partial {
            if let Ok(meta) = std::fs::metadata(part_path(&dest)) {
                let t = Transfer { phase: Phase::Paused, done: meta.len(), total: src.size, bytes_per_sec: 0.0 };
                inner.live(|l| drop(l.transfers.insert(id.into(), t)));
            }
        }

        let runtime = tokio::runtime::Builder::new_multi_thread().worker_threads(2).enable_all().build()?;
        runtime.spawn(inner.clone().monitor());
        Ok(Self { inner, runtime: Some(runtime) })
    }

    fn spawn<F: Future<Output = ()> + Send + 'static>(&self, f: impl FnOnce(Arc<Inner>) -> F) {
        if let Some(rt) = &self.runtime {
            rt.spawn(f(self.inner.clone()));
        }
    }

    pub fn live(&self) -> Live {
        lock(&self.inner.live).clone()
    }

    pub fn dismiss_error(&self) {
        self.inner.live(|l| l.error = None);
    }

    pub fn report(&self, e: Error) {
        self.inner.fail(e);
    }

    // ---- Cấu hình ----

    pub fn settings(&self) -> Settings {
        lock(&self.inner.settings).clone()
    }

    pub fn update_settings(&self, change: impl FnOnce(&mut Settings)) -> Result<()> {
        let (before, after) = {
            let mut s = lock(&self.inner.settings);
            let before = s.clone();
            change(&mut s);
            (before, s.clone())
        };
        self.inner.gate.set_offline(after.offline_lock);
        if before.offline_lock != after.offline_lock {
            self.inner.audit("network.offline_lock", if after.offline_lock { "on" } else { "off" });
        }
        if before.models_dir != after.models_dir {
            self.inner.live(|l| l.free_disk = hardware::free_disk(&self.inner.models_dir()));
        }
        self.inner.storage.save_settings(&after)
    }

    pub fn models_dir(&self) -> PathBuf {
        self.inner.models_dir()
    }

    pub fn audit_log(&self) -> Result<Vec<AuditEntry>> {
        self.inner.storage.audit_log(200)
    }

    // ---- Lịch sử ----

    pub fn conversations(&self) -> Result<Vec<Conversation>> {
        self.inner.storage.conversations()
    }

    pub fn messages(&self, conversation: &str) -> Result<Vec<Message>> {
        self.inner.storage.messages(conversation)
    }

    pub fn delete_conversation(&self, id: &str) -> Result<()> {
        if lock(&self.inner.live).generation.as_ref().is_some_and(|g| g.conversation == id) {
            self.stop();
        }
        self.inner.storage.delete_conversation(id)?;
        self.inner.audit("conversation.deleted", id);
        self.inner.live(|l| l.revision += 1);
        Ok(())
    }

    // ---- Model và engine ----

    pub fn installed_models(&self) -> Result<Vec<ModelRecord>> {
        self.inner.storage.models()
    }

    pub fn engine_installed(&self) -> bool {
        self.inner.engine_exe().is_some()
    }

    pub fn recommended(&self) -> Option<&'static ModelEntry> {
        let l = self.live();
        gfw_models::recommend(&catalog().models, l.hardware.ram, l.free_disk, self.settings().context_tokens)
    }

    /// Tải engine hoặc model theo id trong danh mục. Chỉ gọi sau khi người dùng xác nhận nguồn.
    pub fn download(&self, id: &str) {
        let engine = catalog().engine_for_this_machine().filter(|e| e.id == id);
        let model = catalog().model(id);
        let (src, dest) = match (engine, model) {
            (Some(e), _) => (&e.source, self.inner.paths.engines().join(format!("{id}.tar.gz"))),
            (_, Some(m)) => (&m.source, self.inner.models_dir().join(&m.file)),
            _ => return self.inner.fail(Error::Unsupported(id.into())),
        };
        let cancel = {
            let mut running = lock(&self.inner.transfers);
            if running.contains_key(id) {
                return;
            }
            running.entry(id.into()).or_default().clone()
        };
        let done = std::fs::metadata(part_path(&dest)).map_or(0, |m| m.len());
        let t = Transfer { phase: Phase::Running, done, total: src.size, bytes_per_sec: 0.0 };
        self.inner.live(|l| drop(l.transfers.insert(id.into(), t)));
        let id = id.to_string();
        self.spawn(|s| async move {
            s.audit("download.started", &format!("{id} from {}", src.url));
            let result = match s.transfer(&id, src, &dest, &cancel).await {
                Ok(()) => s.finish_download(engine, model, &dest).await,
                Err(e) => Err(e),
            };
            lock(&s.transfers).remove(&id);
            match result {
                Ok(()) => {
                    s.audit("download.verified", &format!("{id} sha256 {}", src.sha256));
                    s.live(|l| {
                        l.transfers.remove(&id);
                        l.revision += 1;
                    });
                }
                Err(e) => {
                    s.audit("download.stopped", &format!("{id}: {e}"));
                    s.live(|l| {
                        if let Some(t) = l.transfers.get_mut(&id) {
                            t.phase =
                                if matches!(e, Error::Cancelled) { Phase::Paused } else { Phase::Failed(Arc::new(e)) };
                        }
                    });
                }
            }
        });
    }

    pub fn pause_download(&self, id: &str) {
        if let Some(c) = lock(&self.inner.transfers).get(id) {
            c.cancel();
        }
    }

    /// Bỏ hẳn bản tải dở và xóa phần đã tải.
    pub fn discard_download(&self, id: &str) -> Result<()> {
        if lock(&self.inner.transfers).contains_key(id) {
            return Ok(());
        }
        let dest = match catalog().model(id) {
            Some(m) => self.inner.models_dir().join(&m.file),
            None => self.inner.paths.engines().join(format!("{id}.tar.gz")),
        };
        match std::fs::remove_file(part_path(&dest)) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => return Err(e.into()),
            _ => {}
        }
        self.inner.live(|l| drop(l.transfers.remove(id)));
        Ok(())
    }

    pub fn import_model(&self, path: PathBuf) {
        self.inner.live(|l| l.importing = true);
        self.spawn(|s| async move {
            let r = tokio::task::spawn_blocking(move || inspect_import(&path)).await;
            let r = r.map_err(|e| Error::InvalidFile(e.to_string())).flatten().and_then(|m| {
                s.storage.save_model(&m)?;
                s.audit("model.imported", &format!("{} sha256 {}", m.name, m.sha256));
                s.select_if_none(&m.id)
            });
            s.live(|l| {
                l.importing = false;
                l.revision += 1;
                if let Err(e) = r {
                    l.error = Some(Arc::new(e));
                }
            });
        });
    }

    pub fn select_model(&self, id: &str) -> Result<()> {
        self.update_settings(|s| s.active_model = Some(id.into()))
    }

    pub fn active_model(&self) -> Option<ModelRecord> {
        let id = self.settings().active_model?;
        self.installed_models().ok()?.into_iter().find(|m| m.id == id)
    }

    /// Xóa model. File do người dùng tự thêm được giữ nguyên, chỉ gỡ khỏi danh sách.
    pub fn delete_model(&self, id: &str) -> Result<()> {
        let Some(m) = self.installed_models()?.into_iter().find(|m| m.id == id) else { return Ok(()) };
        if matches!(&self.live().engine, Engine::Ready { model, .. } if *model == m.path) {
            self.unload();
        }
        if !m.imported && m.path.exists() {
            std::fs::remove_file(&m.path)?;
        }
        self.inner.storage.delete_model(id)?;
        self.inner.audit("model.deleted", &m.name);
        if self.settings().active_model.as_deref() == Some(id) {
            let next = self.installed_models()?.first().map(|m| m.id.clone());
            self.update_settings(|s| s.active_model = next)?;
        }
        self.inner.live(|l| l.revision += 1);
        Ok(())
    }

    /// Tắt engine để trả lại bộ nhớ.
    pub fn unload(&self) {
        self.stop();
        self.spawn(|s| async move { s.unload().await });
    }

    // ---- Trò chuyện ----

    /// Gửi tin nhắn, tạo cuộc trò chuyện nếu chưa có. Trả về id cuộc trò chuyện.
    pub fn send(&self, conversation: Option<&str>, text: &str) -> Result<String> {
        let text = text.trim();
        let model = self.ready_to_generate()?;
        let id = match conversation {
            Some(id) => id.to_string(),
            None => self.inner.storage.create_conversation(&title_from(text))?,
        };
        self.inner.storage.add_message(&id, Role::User, text, Status::Done, None)?;
        self.generate(&id, model)?;
        Ok(id)
    }

    /// Sửa một tin nhắn đã gửi rồi trả lời lại từ đó.
    pub fn edit_and_resend(&self, conversation: &str, message_id: i64, text: &str) -> Result<()> {
        let model = self.ready_to_generate()?;
        self.inner.storage.supersede_from(conversation, message_id)?;
        self.inner.storage.add_message(conversation, Role::User, text.trim(), Status::Done, None)?;
        self.generate(conversation, model)
    }

    /// Bỏ câu trả lời cuối và trả lời lại.
    pub fn regenerate(&self, conversation: &str) -> Result<()> {
        let model = self.ready_to_generate()?;
        if let Some(last) = self.messages(conversation)?.last().filter(|m| m.role == Role::Assistant) {
            self.inner.storage.supersede_from(conversation, last.id)?;
        }
        self.generate(conversation, model)
    }

    pub fn stop(&self) {
        lock(&self.inner.generation).cancel();
    }

    fn ready_to_generate(&self) -> Result<ModelRecord> {
        if self.live().generation.is_some() {
            return Err(Error::Engine("busy".into()));
        }
        if !self.engine_installed() {
            return Err(Error::EngineMissing);
        }
        self.active_model().ok_or(Error::ModelMissing)
    }

    fn generate(&self, conversation: &str, model: ModelRecord) -> Result<()> {
        let message_id =
            self.inner.storage.add_message(conversation, Role::Assistant, "", Status::Streaming, Some(&model.name))?;
        let cancel = CancellationToken::new();
        *lock(&self.inner.generation) = cancel.clone();
        self.inner.live(|l| {
            l.error = None;
            l.revision += 1;
            l.generation = Some(Generation {
                conversation: conversation.into(),
                message_id,
                text: String::new(),
                thinking: false,
                dropped: 0,
            });
        });
        let conversation = conversation.to_string();
        self.spawn(|s| async move { s.run_generation(&conversation, message_id, &model, cancel).await });
        Ok(())
    }
}

impl Inner {
    fn select_if_none(&self, id: &str) -> Result<()> {
        let settings = {
            let mut s = lock(&self.settings);
            if s.active_model.is_some() {
                return Ok(());
            }
            s.active_model = Some(id.into());
            s.clone()
        };
        self.storage.save_settings(&settings)
    }

    async fn finish_download(
        &self,
        engine: Option<&'static gfw_models::EngineEntry>,
        model: Option<&'static ModelEntry>,
        dest: &Path,
    ) -> Result<()> {
        if let Some(e) = engine {
            let (archive, dir) = (dest.to_path_buf(), self.paths.engines());
            tokio::task::spawn_blocking(move || {
                let r = gfw_models::engine::install(&archive, &dir, e);
                let _ = std::fs::remove_file(&archive);
                r
            })
            .await
            .map_err(|e| Error::InvalidFile(e.to_string()))??;
        } else if let Some(m) = model {
            self.storage.save_model(&ModelRecord {
                id: m.id.clone(),
                name: format!("{} {}", m.name, m.quantization),
                path: dest.to_path_buf(),
                size: m.source.size,
                sha256: m.source.sha256.clone(),
                license: m.license.clone(),
                imported: false,
                context_max: m.context_max,
            })?;
            self.select_if_none(&m.id)?;
        }
        Ok(())
    }
}

impl Drop for Service {
    fn drop(&mut self) {
        self.stop();
        for c in lock(&self.inner.transfers).values() {
            c.cancel();
        }
        if let Some(rt) = self.runtime.take() {
            // Đợi luồng trả lời ghi nốt phần đã viết, rồi tắt engine.
            let inner = self.inner.clone();
            rt.block_on(async {
                let _ = tokio::time::timeout(Duration::from_secs(3), inner.unload()).await;
            });
            rt.shutdown_timeout(Duration::from_secs(2));
        }
    }
}

fn inspect_import(path: &Path) -> Result<ModelRecord> {
    let path = path.canonicalize()?;
    let stem = path.file_stem().unwrap_or_default().to_string_lossy().into_owned();
    if stem.contains("-of-0") {
        return Err(Error::InvalidFile("split GGUF files are not supported yet".into()));
    }
    let info = gguf::inspect(&path)?;
    if info.architecture.contains("bert") {
        return Err(Error::InvalidFile("this is an embedding model, not a chat model".into()));
    }
    let sha256 = download::sha256_file(&path)?;
    Ok(ModelRecord {
        id: format!("local-{}", &sha256[..16]),
        name: stem,
        size: std::fs::metadata(&path)?.len(),
        path,
        sha256,
        license: String::new(),
        imported: true,
        context_max: info.context_max,
    })
}

fn title_from(text: &str) -> String {
    let line = text.lines().next().unwrap_or_default();
    let mut title: String = line.chars().take(48).collect();
    if line.chars().count() > 48 {
        title.push('…');
    }
    title
}
