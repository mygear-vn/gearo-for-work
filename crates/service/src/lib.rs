//! Lớp ứng dụng: nối giao diện với lưu trữ, model và engine.
//! Giao diện chỉ đi qua `bus`; `Service` là lõi chạy phía sau.

mod agent;
pub mod bus;
pub mod documents;
mod files;
mod generate;
pub mod guard;
mod minutes;
mod office;
mod queue;
mod scan;
mod team;
pub mod text;
pub mod tools;

pub use gfw_core as core;
pub use gfw_documents::{compare, write::tables};
pub use gfw_models as models;
pub use gfw_security::sandbox::Isolation;
pub use gfw_storage::{
    AuditEntry, Conversation, Document, Member, Message, Metrics, ModelRecord, Passage, Problem, Role, Status, Step,
    StepKind, StepState, Task, Template, Workspace,
};
pub use queue::Waiting;
pub use team::{Route, Team, TeamPhase};

use gfw_core::{Error, Paths, Result, Settings};
use gfw_inference::llama::{self, LlamaServer};
use gfw_models::download::{self, Progress, part_path};
use gfw_models::hardware::{self, Hardware};
use gfw_models::local::{self, Found, Places};
use gfw_models::select;
use gfw_models::{Backend, EngineEntry, ModelEntry, Source, catalog, gguf};
use gfw_security::net::NetGate;
use gfw_storage::Storage;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};
use sysinfo::{Pid, ProcessesToUpdate, System};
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
    /// Thành viên đã hỏi; `None` là chủ máy.
    pub member: Option<Member>,
    pub text: String,
    pub thinking: bool,
    /// Số tin nhắn cũ không còn vừa ngữ cảnh.
    pub dropped: usize,
    /// (phần đang đọc, tổng số) khi bản ghi âm dài hơn ngữ cảnh.
    pub part: Option<(usize, usize)>,
    pub first_token: Option<Duration>,
}

/// Trạng thái thay đổi liên tục; `bus` gửi phần khác biệt cho giao diện.
#[derive(Clone, Default)]
pub struct Live {
    pub engine: Engine,
    pub engine_memory: u64,
    pub memory_used: u64,
    pub memory_total: u64,
    pub generation: Option<Generation>,
    /// Các câu hỏi chờ tới lượt.
    pub waiting: Vec<Waiting>,
    pub team: Team,
    pub transfers: HashMap<String, Transfer>,
    pub importing: bool,
    /// Model ứng dụng khác đã tải về máy, chưa có trong danh sách của Gearo.
    pub found: Vec<Found>,
    /// Số tài liệu đang chờ đọc.
    pub reading: usize,
    /// (đã xong, tổng số) trang của bản quét đang nhận dạng.
    pub reading_page: Option<(usize, usize)>,
    /// (đã nghe, độ dài) tính theo giây của bản ghi âm; độ dài 0 khi chưa biết.
    pub reading_time: Option<(u32, u32)>,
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
    guard: Mutex<Option<guard::Guard>>,
    transfers: Mutex<HashMap<String, CancellationToken>>,
    queue: Mutex<queue::Queue>,
    /// Đang mở cho nhóm; hủy là đóng máy chủ và đường nối.
    team: Mutex<Option<CancellationToken>>,
    /// Lý do câu trả lời gần nhất của một thành viên không thành.
    failures: Mutex<HashMap<String, Arc<Error>>>,
    handle: tokio::runtime::Handle,
    /// Tin đang chờ người dùng duyệt thay đổi file.
    decision: Mutex<Option<(i64, tokio::sync::oneshot::Sender<Vec<usize>>)>>,
    /// Dừng việc đọc tài liệu đang chạy.
    reading: Mutex<CancellationToken>,
    scanning: tokio::sync::Mutex<()>,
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
            let dir = self.models_dir();
            return m.files().map(|(file, s)| (s, dir.join(file))).collect();
        }
        let Some(e) = catalog().engine(id) else { return vec![] };
        let dir = self.paths.engines();
        e.files.iter().enumerate().map(|(i, f)| (f, gfw_models::engine::package(&dir, e, i))).collect()
    }

    fn has_model(&self, id: &str) -> bool {
        self.storage.models().is_ok_and(|l| l.iter().any(|m| m.id == id))
    }

    /// Model một file nằm đủ trong thư mục của Gearo. Mã băm được kiểm tra khi người dùng bấm dùng.
    fn copied(&self, m: &ModelEntry) -> bool {
        let size = std::fs::metadata(self.models_dir().join(&m.file)).map_or(0, |f| f.len());
        m.parts.is_empty() && size == m.source.size
    }

    fn unboosted(&self) -> Vec<String> {
        let dir = self.models_dir();
        let missing = |m: &&ModelEntry| {
            m.draft.as_ref().is_some_and(|d| !dir.join(&d.file).is_file()) && dir.join(&m.file).is_file()
        };
        catalog().models.iter().filter(missing).map(|m| m.id.clone()).collect()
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

    /// Lần chạy trước tắt đột ngột mà bản canh cũng không kịp chạy, ví dụ khi mất điện giữa chừng.
    fn reap_orphan(&self) {
        let Ok(text) = std::fs::read_to_string(self.pid_file()) else { return };
        let _ = std::fs::remove_file(self.pid_file());
        if guard::reap(&text) {
            self.audit("engine.reaped", "engine left over from a previous run");
        }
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
        *lock(&self.guard) = None;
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
        let mut settings = storage.settings()?;
        let workspaces = storage.workspaces()?;
        if !workspaces.iter().any(|w| w.id == settings.workspace) {
            settings.workspace = workspaces.first().map(|w| w.id.clone()).unwrap_or_default();
        }
        let runtime = tokio::runtime::Builder::new_multi_thread().worker_threads(2).enable_all().build()?;
        let inner = Arc::new(Inner {
            gate: NetGate::new(settings.offline_lock),
            settings: Mutex::new(settings),
            live: Mutex::new(Live { hardware: hardware::detect(), ..Live::default() }),
            engine: tokio::sync::Mutex::new(None),
            guard: Mutex::default(),
            transfers: Mutex::default(),
            queue: Mutex::default(),
            team: Mutex::default(),
            failures: Mutex::default(),
            handle: runtime.handle().clone(),
            decision: Mutex::default(),
            reading: Mutex::default(),
            scanning: tokio::sync::Mutex::default(),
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
            // Gói đã tải xong mà còn nằm đây nghĩa là gói kế tiếp chưa xong.
            // Model nhiều file cũng vậy, cho tới khi nó có trong danh sách đã cài.
            // Đủ dung lượng thì không phải bản tải dở: file được chép sẵn vào đây, `find_models` sẽ thấy.
            let copied = catalog().model(id).is_some_and(|m| inner.copied(m));
            let waiting = !copied && !inner.has_model(id) && files.iter().any(|(_, d)| d.exists());
            if started || waiting {
                let t = Transfer { phase: Phase::Paused, ..progress_of(&files) };
                inner.live(|l| drop(l.transfers.insert(id.clone(), t)));
            }
        }

        runtime.spawn(inner.clone().monitor());
        let service = Self { inner, runtime: Some(runtime) };
        service.find_models();
        Ok(service)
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
            if after.offline_lock {
                self.close_team();
            }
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

    /// Toàn bộ nhật ký ra CSV mở được bằng Excel.
    pub fn export_audit(&self, path: &Path) -> Result<()> {
        let mut csv = String::from("\u{feff}time_unix,action,detail\r\n");
        for e in self.inner.storage.audit_log(u32::MAX)? {
            csv += &format!("{},{},{}\r\n", e.at, cell(&e.action), cell(&e.detail));
        }
        std::fs::write(path, csv)?;
        self.inner.audit("audit.exported", &path.display().to_string());
        Ok(())
    }

    // ---- Không gian làm việc ----

    pub fn create_workspace(&self, name: &str) -> Result<()> {
        let Some(name) = workspace_name(name) else { return Ok(()) };
        let id = self.inner.storage.create_workspace(&name)?;
        self.inner.audit("workspace.created", &name);
        self.select_workspace(&id)
    }

    pub fn rename_workspace(&self, id: &str, name: &str) -> Result<()> {
        let Some(name) = workspace_name(name) else { return Ok(()) };
        self.inner.storage.rename_workspace(id, &name)?;
        self.inner.audit("workspace.renamed", &name);
        self.inner.live(|l| l.revision += 1);
        Ok(())
    }

    pub fn select_workspace(&self, id: &str) -> Result<()> {
        if self.inner.storage.workspaces()?.iter().any(|w| w.id == id) {
            self.update_settings(|s| s.workspace = id.into())?;
        }
        self.inner.live(|l| l.revision += 1);
        Ok(())
    }

    /// Xóa một không gian cùng mọi thứ bên trong. Không gian cuối cùng được giữ lại.
    pub fn delete_workspace(&self, id: &str) -> Result<()> {
        let all = self.inner.storage.workspaces()?;
        let (Some(gone), Some(next)) = (all.iter().find(|w| w.id == id), all.iter().find(|w| w.id != id)) else {
            return Ok(());
        };
        self.inner.stop_where(|c, _| self.inner.storage.workspace_of(c).is_ok_and(|w| w == id));
        self.inner.storage.delete_workspace(id)?;
        self.inner.audit("workspace.deleted", &gone.name);
        let open = self.settings().workspace;
        self.select_workspace(if open == id { &next.id } else { &open })
    }

    // ---- Lịch sử ----

    pub fn conversations(&self) -> Result<Vec<Conversation>> {
        self.inner.storage.conversations(&self.settings().workspace)
    }

    pub fn messages(&self, conversation: &str) -> Result<Vec<Message>> {
        self.inner.storage.messages(conversation)
    }

    pub fn delete_conversation(&self, id: &str) -> Result<()> {
        self.inner.stop_where(|c, _| c == id);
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
        let mut files = self.inner.files(id);
        // Model đã có mà thiếu phần tăng tốc thì chỉ tải phần đó, không băm lại file nhiều GB.
        if self.inner.has_model(id) {
            files.retain(|(_, dest)| !dest.is_file());
        }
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
            // Chỉ xóa phần của lần tải dở, không đụng tới model đã dùng được.
            let whole = (!self.inner.has_model(id)).then(|| dest.clone());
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

    /// Tìm model ứng dụng khác đã tải về máy này. Chỉ đọc phần đầu file nên xong ngay.
    pub fn find_models(&self) {
        self.spawn(|s| async move {
            let own = s.models_dir();
            let mut found =
                tokio::task::spawn_blocking(move || local::find(&Places::standard(own))).await.unwrap_or_default();
            let own = s.models_dir().canonicalize().unwrap_or_default();
            found.retain_mut(|f| {
                let ours = |m: &&ModelEntry| m.files().any(|(file, _)| own.join(file) == f.path);
                let Some(m) = catalog().models.iter().find(ours) else { return true };
                // Còn lại là bản tải dở hoặc phần phụ của một model.
                f.name = format!("{} {}", m.name, m.quantization);
                own.join(&m.file) == f.path && s.copied(m)
            });
            s.live(|l| l.found = found);
        });
    }

    pub fn import_model(&self, path: PathBuf) {
        self.import(path, None);
    }

    /// Dùng ngay một model đã tìm thấy.
    pub fn use_found(&self, path: &Path) -> Result<()> {
        let found = self.live().found.into_iter().find(|f| f.path == path);
        let found = found.ok_or_else(|| Error::InvalidFile("not in the list of models found".into()))?;
        self.import(found.path, Some(found.name));
        Ok(())
    }

    /// `name` có khi người dùng bấm dùng một model tìm thấy: lấy tên đó và chọn luôn.
    fn import(&self, path: PathBuf, name: Option<String>) {
        if std::mem::replace(&mut lock(&self.inner.live).importing, true) {
            return;
        }
        self.inner.live(|_| {});
        self.spawn(|s| async move {
            let r = tokio::task::spawn_blocking(move || inspect_import(&path)).await;
            let r = r.map_err(|e| Error::InvalidFile(e.to_string())).flatten().and_then(|mut m| {
                let chosen = name.is_some();
                if catalog().model(&m.id).is_none() {
                    m.name = name.unwrap_or(m.name);
                }
                // File trong thư mục của Gearo thì Gearo quản lý, xóa model là xóa file.
                m.imported = !s.models_dir().canonicalize().is_ok_and(|d| m.path.starts_with(d));
                if s.has_model(&m.id) && !s.storage.models()?.iter().any(|old| old.id == m.id && old.imported) {
                    // Gearo đã tự tải đúng model này; giữ bản của Gearo.
                } else {
                    s.storage.save_model(&m)?;
                    s.audit("model.imported", &format!("{} sha256 {}", m.name, m.sha256));
                }
                if chosen {
                    return s.update_settings(|c| c.active_model = Some(m.id)).map(drop);
                }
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
        if !m.imported {
            let rest = catalog().model(id).into_iter().flat_map(|e| e.files().skip(1));
            let rest = rest.map(|(file, _)| m.path.with_file_name(file));
            for path in std::iter::once(m.path.clone()).chain(rest).filter(|p| p.exists()) {
                std::fs::remove_file(path)?;
            }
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
        self.stop_all();
        self.spawn(|s| async move { s.unload().await });
    }

    // ---- Trò chuyện ----

    /// Gửi tin nhắn, tạo cuộc trò chuyện nếu chưa có. Trả về id cuộc trò chuyện.
    pub fn send(&self, conversation: Option<&str>, text: &str) -> Result<String> {
        let text = text.trim();
        let model = self.ready_to_generate()?;
        let id = match conversation {
            Some(id) => id.to_string(),
            None => self.inner.storage.create_conversation(&self.settings().workspace, &title_from(text))?,
        };
        self.inner.storage.add_message(&id, Role::User, text, Status::Done, None)?;
        self.generate(&id, model)?;
        Ok(id)
    }

    /// Mở cuộc trò chuyện mới rồi đọc cả một tài liệu: biên bản cho bản ghi âm, tóm tắt cho các loại khác.
    pub fn digest(&self, document: &str) -> Result<String> {
        let model = self.ready_to_generate()?;
        let (lang, workspace) = (self.settings().lang, self.settings().workspace);
        let doc = self.document(document)?;
        let name = &doc.name;
        let (title, text) = if documents::is_recording(&doc.path) {
            (
                lang.pick(format!("Biên bản: {name}"), format!("Minutes: {name}")),
                lang.pick(
                    format!("Viết biên bản cuộc họp từ bản ghi âm {name}."),
                    format!("Write the minutes of the meeting recorded in {name}, in Vietnamese."),
                ),
            )
        } else {
            if doc.chunks > minutes::MAX_PARTS {
                return Err(Error::SummaryTooLong);
            }
            (
                lang.pick(format!("Tóm tắt: {name}"), format!("Summary: {name}")),
                lang.pick(format!("Tóm tắt tài liệu {name}."), format!("Summarise the document {name}, in English.")),
            )
        };
        let id = self.inner.storage.create_conversation(&workspace, &title_from(&title))?;
        let message = self.inner.storage.add_message(&id, Role::User, &text, Status::Done, None)?;
        self.inner.storage.set_recording(message, &doc.path)?;
        self.generate(&id, model)?;
        Ok(id)
    }

    fn document(&self, id: &str) -> Result<Document> {
        let docs = self.inner.storage.documents(&self.settings().workspace)?;
        docs.into_iter().find(|d| d.id == id).ok_or(Error::DocumentGone)
    }

    pub fn rename_conversation(&self, id: &str, title: &str) -> Result<()> {
        let title = title.trim();
        if !title.is_empty() {
            self.inner.storage.rename_conversation(id, &title_from(title))?;
            self.inner.live(|l| l.revision += 1);
        }
        Ok(())
    }

    /// Chữ đã đọc được của một tài liệu.
    pub fn document_text(&self, id: &str) -> Result<(String, Vec<Passage>)> {
        let doc = self.document(id)?;
        Ok((doc.name, self.inner.storage.passages(&self.settings().workspace, &doc.path)?))
    }

    /// Sửa một tin nhắn đã gửi rồi trả lời lại từ đó.
    pub fn edit_and_resend(&self, conversation: &str, message_id: i64, text: &str) -> Result<()> {
        let model = self.ready_to_generate()?;
        self.nothing_to_undo(conversation, message_id)?;
        // Sửa lời yêu cầu biên bản thì vẫn là biên bản của bản ghi đó.
        let before = self.messages(conversation)?.into_iter().find(|m| m.id == message_id);
        let (recording, rule) = before.map_or((None, None), |m| (m.recording, m.rule));
        self.inner.storage.supersede_from(conversation, message_id)?;
        let id = self.inner.storage.add_message(conversation, Role::User, text.trim(), Status::Done, None)?;
        if let Some(path) = recording {
            self.inner.storage.set_recording(id, &path)?;
        }
        if let Some(rule) = rule {
            self.inner.storage.set_rule(id, &rule)?;
        }
        self.generate(conversation, model)
    }

    /// Bỏ câu trả lời cuối và trả lời lại.
    pub fn regenerate(&self, conversation: &str) -> Result<()> {
        let model = self.ready_to_generate()?;
        if let Some(last) = self.messages(conversation)?.last().filter(|m| m.role == Role::Assistant) {
            self.nothing_to_undo(conversation, last.id)?;
            self.inner.storage.supersede_from(conversation, last.id)?;
        }
        self.generate(conversation, model)
    }

    fn ready_to_generate(&self) -> Result<ModelRecord> {
        if self.inner.has_job(None) {
            return Err(Error::Busy);
        }
        if !self.engine_installed() {
            return Err(Error::EngineMissing);
        }
        self.active_model().ok_or(Error::ModelMissing)
    }

    fn generate(&self, conversation: &str, model: ModelRecord) -> Result<()> {
        self.inner.enqueue(conversation, model, None)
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
            // Đủ các file bắt buộc là dùng được ngay; phần tăng tốc tải sau, lỗi cũng không sao.
            if let Some(m) = catalog().model(id)
                && !self.has_model(id)
                && self.files(id)[..=m.parts.len()].iter().all(|(_, d)| d.is_file())
            {
                self.register(m)?;
            }
        }
        match catalog().engine(id) {
            Some(e) => self.install_engine(e, files.iter().map(|f| f.1.clone()).collect()).await,
            None => Ok(()),
        }
    }

    fn register(&self, m: &ModelEntry) -> Result<()> {
        self.storage.save_model(&ModelRecord {
            id: m.id.clone(),
            name: format!("{} {}", m.name, m.quantization),
            path: self.models_dir().join(&m.file),
            size: m.size(),
            sha256: m.source.sha256.clone(),
            license: m.license.clone(),
            imported: false,
            context_max: m.context_max,
        })?;
        self.live(|l| l.revision += 1);
        self.select_if_none(&m.id)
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
        self.stop_all();
        self.close_team();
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
    let size = std::fs::metadata(&path)?.len();
    let sha256 = download::sha256_file(&path)?;
    // Đúng từng byte với một model trong danh mục thì đã biết tên và giấy phép.
    if let Some(m) = catalog().models.iter().find(|m| m.source.sha256 == sha256 && m.parts.is_empty()) {
        return Ok(ModelRecord {
            id: m.id.clone(),
            name: format!("{} {}", m.name, m.quantization),
            path,
            size,
            sha256,
            license: m.license.clone(),
            imported: true,
            context_max: m.context_max,
        });
    }
    Ok(ModelRecord {
        id: format!("local-{}", &sha256[..16]),
        name: stem,
        size,
        path,
        sha256,
        license: String::new(),
        imported: true,
        context_max: info.context_max,
    })
}

fn workspace_name(name: &str) -> Option<String> {
    let name: String = name.trim().chars().take(60).collect();
    (!name.is_empty()).then_some(name)
}

/// Ô CSV. Excel chạy ô bắt đầu bằng các dấu này như công thức, nên thêm dấu nháy đơn.
fn cell(text: &str) -> String {
    let guard = if text.starts_with(['=', '+', '-', '@']) { "'" } else { "" };
    format!("\"{guard}{}\"", text.replace('"', "\"\""))
}

fn title_from(text: &str) -> String {
    let line = text.lines().next().unwrap_or_default();
    let mut title: String = line.chars().take(48).collect();
    if line.chars().count() > 48 {
        title.push('…');
    }
    title
}
