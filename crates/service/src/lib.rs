//! Lớp ứng dụng: nối giao diện với lưu trữ, model và engine.
//! Giao diện chỉ đi qua `bus`; `Service` là lõi chạy phía sau.

pub mod bus;
mod generate;

pub use gfw_core as core;
pub use gfw_models as models;
pub use gfw_security::sandbox::Isolation;
pub use gfw_storage::{AuditEntry, Conversation, Message, Metrics, ModelRecord, Role, Status};

use gfw_core::{Error, Paths, Result, Settings};
use gfw_inference::llama::{self, LlamaServer, RUN_DIR_PREFIX};
use gfw_models::download::{self, Progress, part_path};
use gfw_models::hardware::{self, Hardware};
use gfw_models::select;
use gfw_models::{Backend, EngineEntry, ModelEntry, Source, catalog, gguf};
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

    /// Bộ chạy người dùng chọn, hoặc cái hợp nhất chưa bị hỏng trên máy này.
    fn engine_entry(&self) -> Option<&'static EngineEntry> {
        let list = catalog().engines_for(&lock(&self.live).hardware);
        let s = lock(&self.settings);
        let chosen = list.iter().find(|e| s.engine.as_ref() == Some(&e.id));
        chosen.or_else(|| list.iter().find(|e| !s.failed_engines.contains(&e.id))).or(list.last()).copied()
    }

    fn engine_installed(&self, e: &EngineEntry) -> Option<PathBuf> {
        gfw_models::engine::installed(&self.paths.engines(), e)
    }

    fn engine_exe(&self) -> Option<PathBuf> {
        self.engine_installed(self.engine_entry()?)
    }

    /// Các file cần tải cho một mục trong danh mục, cùng nơi lưu.
    fn files(&self, id: &str) -> Vec<(&'static Source, PathBuf)> {
        if let Some(m) = catalog().model(id) {
            return vec![(&m.source, self.models_dir().join(&m.file))];
        }
        let Some(e) = catalog().engine(id) else { return vec![] };
        let dir = self.paths.engines();
        e.files.iter().enumerate().map(|(i, f)| (f, gfw_models::engine::package(&dir, e, i))).collect()
    }

    fn update_settings(&self, change: impl FnOnce(&mut Settings)) -> Result<(Settings, Settings)> {
        let (before, after) = {
            let mut s = lock(&self.settings);
            let before = s.clone();
            change(&mut s);
            (before, s.clone())
        };
        self.storage.save_settings(&after)?;
        Ok((before, after))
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

    /// `offset` là phần đã xong của các file trước trong cùng một lần tải.
    async fn transfer(
        &self,
        key: &str,
        src: &Source,
        dest: &Path,
        offset: u64,
        cancel: &CancellationToken,
    ) -> Result<()> {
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
                            (t.done, t.phase, t.bytes_per_sec) = (offset + done, Phase::Running, speed);
                        }
                    });
                }
            }
            Progress::Verifying => self.live(|l| {
                if let Some(t) = l.transfers.get_mut(key) {
                    (t.done, t.phase) = (offset + src.size, Phase::Verifying);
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
        let engines = catalog().engines.iter().map(|e| &e.id);
        for id in catalog().models.iter().map(|m| &m.id).chain(engines) {
            let files = inner.files(id);
            let started = files.iter().any(|(_, d)| part_path(d).exists());
            // Gói engine đã tải xong mà còn nằm đây nghĩa là gói kế tiếp chưa xong.
            let waiting = catalog().engine(id).is_some() && files.iter().any(|(_, d)| d.exists());
            if started || waiting {
                let t = Transfer { phase: Phase::Paused, ..progress_of(&files) };
                inner.live(|l| drop(l.transfers.insert(id.clone(), t)));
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
        let (before, after) = self.inner.update_settings(change)?;
        self.inner.gate.set_offline(after.offline_lock);
        if before.offline_lock != after.offline_lock {
            self.inner.audit("network.offline_lock", if after.offline_lock { "on" } else { "off" });
        }
        if before.models_dir != after.models_dir {
            self.inner.live(|l| l.free_disk = hardware::free_disk(&self.inner.models_dir()));
        }
        Ok(())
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
        select::recommend(&catalog().models, &l.hardware, l.free_disk, self.settings().context_tokens)
    }

    /// Bộ chạy đang dùng, hoặc sẽ cài.
    pub fn engine_entry(&self) -> Option<&'static EngineEntry> {
        self.inner.engine_entry()
    }

    /// Đổi bộ chạy. Chọn lại một bộ chạy từng hỏng nghĩa là muốn thử lại nó.
    pub fn select_engine(&self, id: &str) -> Result<()> {
        if !catalog().engines_for(&self.live().hardware).iter().any(|e| e.id == id) {
            return Err(Error::Unsupported(id.into()));
        }
        self.unload();
        self.update_settings(|s| {
            s.engine = Some(id.into());
            s.failed_engines.retain(|f| f != id);
        })
    }

    /// Xóa một bộ chạy không dùng nữa để lấy lại dung lượng.
    pub fn delete_engine(&self, id: &str) -> Result<()> {
        let Some(exe) = catalog().engine(id).and_then(|e| self.inner.engine_installed(e)) else { return Ok(()) };
        if self.inner.engine_entry().is_some_and(|e| e.id == id) {
            return Err(Error::Engine("in use".into()));
        }
        if let Some(dir) = exe.parent() {
            std::fs::remove_dir_all(dir)?;
        }
        self.inner.audit("engine.deleted", id);
        self.inner.live(|l| l.revision += 1);
        Ok(())
    }

    /// Tải engine hoặc model theo id trong danh mục. Chỉ gọi sau khi người dùng xác nhận nguồn.
    pub fn download(&self, id: &str) {
        let engine = catalog().engines_for(&self.live().hardware).into_iter().find(|e| e.id == id);
        let files = self.inner.files(id);
        if files.is_empty() || (engine.is_none() && catalog().model(id).is_none()) {
            return self.inner.fail(Error::Unsupported(id.into()));
        }
        let cancel = {
            let mut running = lock(&self.inner.transfers);
            if running.contains_key(id) {
                return;
            }
            running.entry(id.into()).or_default().clone()
        };
        self.inner.live(|l| drop(l.transfers.insert(id.into(), progress_of(&files))));
        let id = id.to_string();
        self.spawn(|s| async move {
            let result = s.fetch(&id, &files, &cancel).await;
            lock(&s.transfers).remove(&id);
            match result {
                // Tải đúng nhưng không chạy được: tải lại cũng vô ích, nên báo lỗi thay vì "Tiếp tục".
                Err(e @ Error::EngineUnusable(_)) => {
                    s.fail(e);
                    s.live(|l| {
                        l.transfers.remove(&id);
                        l.revision += 1;
                    });
                }
                Ok(()) => {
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
        for (_, dest) in self.inner.files(id) {
            // Chỉ xóa phần đang tải dở và gói engine tạm, không đụng tới model đã tải xong.
            let whole = catalog().engine(id).map(|_| dest.clone());
            for path in [Some(part_path(&dest)), whole].into_iter().flatten() {
                match std::fs::remove_file(path) {
                    Err(e) if e.kind() != std::io::ErrorKind::NotFound => return Err(e.into()),
                    _ => {}
                }
            }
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
        self.update_settings(|s| {
            s.active_model.get_or_insert_with(|| id.into());
        })
        .map(|_| ())
    }

    async fn fetch(&self, id: &str, files: &[(&'static Source, PathBuf)], cancel: &CancellationToken) -> Result<()> {
        let mut offset = 0;
        for (src, dest) in files {
            self.audit("download.started", &format!("{id} from {}", src.url));
            self.transfer(id, src, dest, offset, cancel).await?;
            self.audit("download.verified", &format!("{id} sha256 {}", src.sha256));
            offset += src.size;
        }
        if let Some(e) = catalog().engine(id) {
            self.install_engine(e, files.iter().map(|f| f.1.clone()).collect()).await
        } else if let Some(m) = catalog().model(id) {
            self.storage.save_model(&ModelRecord {
                id: m.id.clone(),
                name: format!("{} {}", m.name, m.quantization),
                path: files[0].1.clone(),
                size: m.source.size,
                sha256: m.source.sha256.clone(),
                license: m.license.clone(),
                imported: false,
                context_max: m.context_max,
            })?;
            self.select_if_none(&m.id)
        } else {
            Ok(())
        }
    }

    /// Cài rồi chạy thử. Bộ chạy cho GPU mà không thấy GPU nào thì không dùng,
    /// để người dùng không vô tình chạy bằng CPU.
    async fn install_engine(&self, e: &'static EngineEntry, packages: Vec<PathBuf>) -> Result<()> {
        let dir = self.paths.engines();
        // Cài đè lên bản đang chạy sẽ hỏng trên Windows.
        self.unload().await;
        let exe = tokio::task::spawn_blocking(move || {
            let r = gfw_models::engine::install(&packages, &dir, e);
            for p in &packages {
                let _ = std::fs::remove_file(p);
            }
            r
        })
        .await
        .map_err(|e| Error::InvalidFile(e.to_string()))??;

        let problem = match llama::probe(&exe).await {
            Ok(gpus) if e.backend == Backend::Cpu || !gpus.is_empty() => {
                self.audit("engine.probed", &format!("{} {gpus:?}", e.id));
                return self.update_settings(|s| s.failed_engines.retain(|f| *f != e.id)).map(|_| ());
            }
            Ok(_) => "no GPU found".to_string(),
            Err(err) => err.to_string(),
        };
        self.audit("engine.unusable", &format!("{}: {problem}", e.id));
        if let Some(dir) = exe.parent() {
            std::fs::remove_dir_all(dir)?;
        }
        self.update_settings(|s| {
            s.engine = s.engine.take().filter(|c| *c != e.id);
            s.failed_engines.retain(|f| *f != e.id);
            s.failed_engines.push(e.id.clone());
        })?;
        Err(Error::EngineUnusable(format!("{}: {problem}", e.backend.name())))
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

/// Tiến độ tính từ những gì đã có trên đĩa.
fn progress_of(files: &[(&Source, PathBuf)]) -> Transfer {
    let size = |p: &Path| std::fs::metadata(p).map_or(0, |m| m.len());
    let done = files.iter().map(|(_, d)| size(d).max(size(&part_path(d)))).sum();
    let total = files.iter().map(|(s, _)| s.size).sum();
    Transfer { phase: Phase::Running, done, total, bytes_per_sec: 0.0 }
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
