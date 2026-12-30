//! Ranh giới giữa giao diện và lớp ứng dụng: giao diện gửi `Command`, nhận `Event`.
//!
//! - Cả hai hàng đợi đều có giới hạn. Giao diện chậm thì chữ dồn lại trong `Live` rồi đi thành một
//!   sự kiện lớn hơn, không mất và không phình bộ nhớ.
//! - SQLite chỉ chạy trên hai luồng ở đây, không bao giờ trên luồng giao diện.
//! - Dừng trả lời không qua hàng đợi nên có tác dụng ngay cả khi hàng đợi đầy.

use crate::team::Invite;
use crate::{Engine, Inner, Phase, Route, Service, Team, Transfer, lock};
use gfw_core::{Error, Lang, Paths, Result, Settings, ThemeChoice};
use gfw_documents::compare::Comparison;
use gfw_models::catalog;
use gfw_models::hardware::Hardware;
use gfw_models::local::Found;
use gfw_storage::{
    AuditEntry, Conversation, Document, Member, Message, ModelRecord, Passage, Task, Template, Workspace,
};
use serde::Deserialize;
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, Condvar, Mutex, OnceLock, Weak};
use std::thread::JoinHandle;
use std::time::Duration;
use tokio::sync::mpsc::{self, error::TrySendError};

/// Nhịp gom chữ, nằm trong khoảng 16–33 ms.
pub const FLUSH: Duration = Duration::from_millis(24);
const COMMANDS: usize = 64;
const EVENTS: usize = 32;
/// Làm tròn RAM để số nhấp nháy không bắt giao diện vẽ lại.
const MEMORY_STEP: u64 = 100_000_000;

/// Dạng JSON: `{"cmd":"send","arg":{...}}`, dùng bởi `gearo-core`.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(tag = "cmd", content = "arg", rename_all = "camelCase")]
pub enum Command {
    /// `None` là màn hình trò chuyện mới.
    OpenConversation(Option<String>),
    Send {
        conversation: Option<String>,
        text: String,
    },
    EditAndResend {
        conversation: String,
        message: i64,
        text: String,
    },
    Regenerate(String),
    /// Giao một thư mục cho trợ lý trong không gian đang mở; `None` là thôi giao.
    ChooseFolder(Option<PathBuf>),
    /// Cho phép các việc có số thứ tự trong `allow`; các việc còn lại đang chờ bị từ chối.
    Decide {
        message: i64,
        allow: Vec<usize>,
    },
    /// Hoàn tác mọi thay đổi file của một câu trả lời.
    Undo(i64),
    /// Lưu câu trả lời thành file Word.
    SaveAnswer {
        conversation: String,
        message: i64,
        path: PathBuf,
    },
    DeleteConversation(String),
    RenameConversation {
        id: String,
        title: String,
    },
    /// Lưu cả cuộc trò chuyện thành file Word.
    SaveConversation {
        id: String,
        path: PathBuf,
    },
    /// Chạy một công cụ văn phòng với các ô đã điền, trong cuộc trò chuyện mới.
    RunTool {
        id: String,
        values: HashMap<String, String>,
    },
    RunTemplate {
        id: String,
        values: HashMap<String, String>,
    },
    /// `id` trống là tạo mẫu mới.
    SaveTemplate {
        id: Option<String>,
        name: String,
        body: String,
    },
    DeleteTemplate(String),
    AddTask {
        title: String,
        assignee: String,
        due: String,
    },
    SetTaskDone {
        id: i64,
        done: bool,
    },
    DeleteTask(i64),
    /// Thêm các việc trong bảng của một câu trả lời.
    TakeTasks {
        conversation: String,
        message: i64,
    },
    /// Lưu danh sách việc thành file Excel.
    SaveTasks(PathBuf),
    Compare(Pair),
    /// Nhờ model giải thích các chỗ khác, trong cuộc trò chuyện mới.
    ExplainComparison(Pair),
    SaveComparison {
        old: String,
        new: String,
        path: PathBuf,
    },
    /// Mở cho nhóm qua một đường nối; `None` là đóng.
    OpenTeam(Option<Route>),
    /// Xem lại Tailscale và cloudflared đã cài chưa.
    FindLinks,
    AddMember(String),
    RenewCode(String),
    DeleteMember(String),
    ShareWorkspace {
        id: String,
        on: bool,
    },
    Download(String),
    PauseDownload(String),
    DiscardDownload(String),
    ImportModel(PathBuf),
    /// Dùng ngay một model đã tìm thấy trên máy, theo đường dẫn trong `Status::found`.
    UseFound(PathBuf),
    /// Tìm lại model ứng dụng khác đã tải.
    FindModels,
    SelectModel(String),
    DeleteModel(String),
    SelectEngine(String),
    DeleteEngine(String),
    /// Tắt engine để trả lại bộ nhớ.
    Unload,
    Change(Setting),
    LoadAudit,
    /// Ghi toàn bộ nhật ký ra một file CSV.
    ExportAudit(PathBuf),
    /// File hoặc thư mục, thêm vào không gian đang mở.
    AddDocuments(Vec<PathBuf>),
    /// Bản ghi âm của app, thêm vào không gian lúc bắt đầu ghi.
    AddRecording {
        path: PathBuf,
        workspace: String,
    },
    /// Bỏ các file chưa đọc xong. File đã đọc vẫn còn.
    StopReading,
    DeleteDocument(String),
    /// Đọc trọn một tài liệu trong cuộc trò chuyện mới: biên bản cho bản ghi âm, tóm tắt cho loại khác.
    WriteMinutes(String),
    /// Lấy chữ đã đọc được của một tài liệu.
    ReadDocument(String),
    CreateWorkspace(String),
    RenameWorkspace {
        id: String,
        name: String,
    },
    SelectWorkspace(String),
    DeleteWorkspace(String),
}

/// Id của hai tài liệu cần so.
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct Pair {
    pub old: String,
    pub new: String,
}

impl Command {
    /// Ghi hoặc xóa dữ liệu trong chốc lát. Bỏ những lệnh này khi đóng là người dùng tưởng đã xóa mà dữ liệu vẫn còn.
    const fn is_quick_change(&self) -> bool {
        match self {
            Self::DeleteConversation(_)
            | Self::DiscardDownload(_)
            | Self::SelectModel(_)
            | Self::DeleteModel(_)
            | Self::SelectEngine(_)
            | Self::DeleteEngine(_)
            | Self::Change(_)
            | Self::DeleteDocument(_)
            | Self::CreateWorkspace(_)
            | Self::RenameWorkspace { .. }
            | Self::SelectWorkspace(_)
            | Self::ChooseFolder(_)
            | Self::Undo(_)
            | Self::SaveAnswer { .. }
            | Self::RenameConversation { .. }
            | Self::SaveConversation { .. }
            | Self::SaveTemplate { .. }
            | Self::DeleteTemplate(_)
            | Self::AddTask { .. }
            | Self::SetTaskDone { .. }
            | Self::DeleteTask(_)
            | Self::TakeTasks { .. }
            | Self::SaveTasks(_)
            | Self::SaveComparison { .. }
            | Self::RenewCode(_)
            | Self::DeleteMember(_)
            | Self::ShareWorkspace { .. }
            | Self::DeleteWorkspace(_) => true,
            Self::OpenConversation(_)
            | Self::Send { .. }
            | Self::EditAndResend { .. }
            | Self::RunTool { .. }
            | Self::RunTemplate { .. }
            | Self::Compare(_)
            | Self::ExplainComparison(_)
            | Self::OpenTeam(_)
            | Self::FindLinks
            | Self::AddMember(_)
            | Self::Regenerate(_)
            | Self::Decide { .. }
            | Self::Download(_)
            | Self::PauseDownload(_)
            | Self::ImportModel(_)
            | Self::UseFound(_)
            | Self::FindModels
            | Self::Unload
            | Self::LoadAudit
            | Self::ExportAudit(_)
            | Self::AddDocuments(_)
            | Self::AddRecording { .. }
            | Self::WriteMinutes(_)
            | Self::ReadDocument(_)
            | Self::StopReading => false,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Deserialize)]
#[serde(tag = "key", content = "value", rename_all = "camelCase")]
pub enum Setting {
    Lang(Lang),
    Theme(ThemeChoice),
    UiScale(u32),
    OfflineLock(bool),
    ContextTokens(u32),
    Thinking(bool),
    UseDocuments(bool),
}

#[derive(Debug)]
pub enum Event {
    Settings(Settings),
    Status(Box<Status>),
    /// Dữ liệu của không gian đang mở, cùng danh sách không gian và model.
    Library {
        workspaces: Vec<Workspace>,
        documents: Vec<Document>,
        conversations: Vec<Conversation>,
        models: Vec<ModelRecord>,
        tasks: Vec<Task>,
        templates: Vec<Template>,
        members: Vec<Member>,
    },
    /// Toàn bộ cuộc trò chuyện đang mở. Tin đang viết đã gồm phần chữ tới lúc này.
    Conversation {
        id: Option<String>,
        messages: Vec<Message>,
    },
    /// Phần chữ mới của tin đang viết.
    Text {
        message: i64,
        append: String,
        thinking: bool,
        dropped: usize,
    },
    /// Tin không gửi được; trả lại nguyên văn để người dùng không mất chữ.
    SendRejected {
        text: String,
        error: Arc<Error>,
    },
    /// Chữ của tài liệu vừa được yêu cầu xem.
    Document {
        id: String,
        name: String,
        parts: Vec<Passage>,
    },
    /// Kết quả so hai tài liệu.
    Comparison {
        pair: Pair,
        old_name: String,
        new_name: String,
        found: Comparison,
    },
    /// Mã vào của một thành viên, chỉ gửi một lần này.
    Invite(Invite),
    Failed(Arc<Error>),
    Audit(Vec<AuditEntry>),
    /// Không mở được dữ liệu, ứng dụng không chạy tiếp được.
    Fatal(Arc<Error>),
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Status {
    pub engine: Engine,
    pub engine_installed: bool,
    /// Bộ chạy đang dùng hoặc sẽ cài, theo máy này.
    pub engine_id: Option<String>,
    pub installed_engines: Vec<String>,
    pub engine_memory: u64,
    pub memory_used: u64,
    pub memory_total: u64,
    pub transfers: HashMap<String, Transfer>,
    pub importing: bool,
    /// Model ứng dụng khác đã tải về máy, chưa có trong danh sách của Gearo.
    pub found: Vec<Found>,
    /// Số tài liệu đang chờ đọc.
    pub reading: usize,
    /// (đã xong, tổng số) trang của bản quét đang nhận dạng.
    pub reading_page: Option<(usize, usize)>,
    /// (đã nghe, độ dài) tính theo giây của bản ghi âm.
    pub reading_time: Option<(u32, u32)>,
    /// (phần đang đọc, tổng số) khi viết biên bản từ bản ghi dài.
    pub writing_part: Option<(usize, usize)>,
    pub hardware: Hardware,
    pub free_disk: u64,
    pub recommended: Option<String>,
    /// Model đã có nhưng thiếu phần tăng tốc.
    pub unboosted: Vec<String>,
    pub models_dir: PathBuf,
    /// Cuộc trò chuyện của chủ máy đang được trả lời hoặc đang chờ tới lượt.
    pub generating: Option<String>,
    /// Thành viên đang được trả lời.
    pub serving: Option<String>,
    /// Số thành viên đang chờ.
    pub queued: usize,
    pub team: Team,
}

#[derive(Default)]
struct Shared {
    /// (có gì mới, đang đóng)
    flags: Mutex<(bool, bool)>,
    signal: Condvar,
    open: Mutex<Option<String>>,
    inner: OnceLock<Weak<Inner>>,
}

impl Shared {
    fn wake(&self) {
        lock(&self.flags).0 = true;
        self.signal.notify_all();
    }

    fn close(&self) {
        lock(&self.flags).1 = true;
        self.signal.notify_all();
    }

    fn closing(&self) -> bool {
        lock(&self.flags).1
    }

    /// Ngủ tới khi có gì mới. `false` khi đang đóng.
    fn wait(&self) -> bool {
        let mut f = lock(&self.flags);
        while !f.0 && !f.1 {
            f = self.signal.wait(f).unwrap_or_else(|e| e.into_inner());
        }
        f.0 = false;
        !f.1
    }

    /// Đợi hàng đợi có chỗ, nhưng không kẹt khi ứng dụng đang đóng.
    fn deliver(&self, tx: &mpsc::Sender<Event>, mut event: Event) -> std::result::Result<(), ()> {
        loop {
            match tx.try_send(event) {
                Ok(()) => return Ok(()),
                Err(TrySendError::Closed(_)) => return Err(()),
                Err(TrySendError::Full(e)) => {
                    if self.closing() {
                        return Err(());
                    }
                    event = e;
                    std::thread::sleep(Duration::from_millis(4));
                }
            }
        }
    }
}

/// Đầu phía giao diện. Mọi hàm đều trả về ngay, trừ `shutdown`.
pub struct Client {
    tx: Option<mpsc::Sender<Command>>,
    shared: Arc<Shared>,
    worker: Option<JoinHandle<()>>,
}

impl Client {
    /// `false` khi hàng đợi đầy hoặc dịch vụ đã dừng; lệnh khi đó không được thực hiện.
    #[must_use]
    pub fn send(&self, c: Command) -> bool {
        self.tx.as_ref().is_some_and(|tx| tx.try_send(c).is_ok())
    }

    pub fn stop(&self) {
        if let Some(inner) = self.shared.inner.get().and_then(Weak::upgrade) {
            inner.stop_own();
        }
    }

    /// Ghi nốt phần đang viết, tắt engine rồi trả về.
    pub fn shutdown(&mut self) {
        self.shared.close();
        self.tx = None;
        if let Some(w) = self.worker.take() {
            let _ = w.join();
        }
    }
}

impl Drop for Client {
    fn drop(&mut self) {
        self.shutdown();
    }
}

/// Chạy dịch vụ ở luồng riêng. Trả về ngay; kết quả mở dữ liệu tới qua `Event`.
pub fn start(paths: Paths) -> (Client, mpsc::Receiver<Event>) {
    let (tx, mut commands) = mpsc::channel::<Command>(COMMANDS);
    let (events, rx) = mpsc::channel(EVENTS);
    let shared = Arc::new(Shared::default());
    let s = shared.clone();
    let worker = std::thread::spawn(move || {
        let waker = s.clone();
        let service = match Service::open(paths, move || waker.wake()) {
            Ok(service) => service,
            Err(e) => {
                let _ = s.deliver(&events, Event::Fatal(Arc::new(e)));
                return;
            }
        };
        let _ = s.inner.set(Arc::downgrade(&service.inner));
        s.wake();
        let pump = {
            let (inner, s, events) = (service.inner.clone(), s.clone(), events.clone());
            std::thread::spawn(move || Pump::default().run(&inner, &s, &events))
        };
        while let Some(command) = commands.blocking_recv() {
            // Đang đóng thì bỏ việc dài, nhưng vẫn làm nốt thay đổi và lệnh xóa đã xếp hàng.
            if !s.closing() || command.is_quick_change() {
                let _ = run(&service, &s, &events, command);
                s.wake();
            }
        }
        s.close();
        let _ = pump.join();
    });
    (Client { tx: Some(tx), shared, worker: Some(worker) }, rx)
}

fn run(service: &Service, s: &Shared, events: &mpsc::Sender<Event>, command: Command) -> std::result::Result<(), ()> {
    let result: Result<()> = match command {
        Command::OpenConversation(id) => {
            *lock(&s.open) = id;
            Ok(())
        }
        Command::Send { conversation, text } => match service.send(conversation.as_deref(), &text) {
            Ok(id) => {
                *lock(&s.open) = Some(id);
                Ok(())
            }
            Err(e) => return s.deliver(events, Event::SendRejected { text, error: Arc::new(e) }),
        },
        Command::EditAndResend { conversation, message, text } => {
            match service.edit_and_resend(&conversation, message, &text) {
                Err(e) => return s.deliver(events, Event::SendRejected { text, error: Arc::new(e) }),
                ok => ok,
            }
        }
        Command::Regenerate(id) => service.regenerate(&id),
        Command::ChooseFolder(path) => service.choose_folder(path),
        Command::Decide { message, allow } => {
            service.decide(message, allow);
            Ok(())
        }
        Command::Undo(message) => service.undo(message),
        Command::SaveAnswer { conversation, message, path } => service.save_answer(&conversation, message, &path),
        Command::DeleteConversation(id) => {
            let mut open = lock(&s.open);
            if open.as_ref() == Some(&id) {
                *open = None;
            }
            drop(open);
            service.delete_conversation(&id)
        }
        Command::RenameConversation { id, title } => service.rename_conversation(&id, &title),
        Command::SaveConversation { id, path } => service.save_conversation(&id, &path),
        Command::RunTool { id, values } => service.run_tool(&id, &values).map(|c| *lock(&s.open) = Some(c)),
        Command::RunTemplate { id, values } => service.run_template(&id, &values).map(|c| *lock(&s.open) = Some(c)),
        Command::SaveTemplate { id, name, body } => service.save_template(id.as_deref(), &name, &body),
        Command::DeleteTemplate(id) => service.delete_template(&id),
        Command::AddTask { title, assignee, due } => service.add_task(&title, &assignee, &due),
        Command::SetTaskDone { id, done } => service.set_task_done(id, done),
        Command::DeleteTask(id) => service.delete_task(id),
        Command::TakeTasks { conversation, message } => service.take_tasks(&conversation, message),
        Command::SaveTasks(path) => service.save_tasks(&path),
        Command::Compare(pair) => match service.compare(&pair.old, &pair.new) {
            Ok((old_name, new_name, found)) => {
                return s.deliver(events, Event::Comparison { pair, old_name, new_name, found });
            }
            Err(e) => Err(e),
        },
        Command::ExplainComparison(p) => service.explain_comparison(&p.old, &p.new).map(|c| *lock(&s.open) = Some(c)),
        Command::SaveComparison { old, new, path } => service.save_comparison(&old, &new, &path),
        Command::OpenTeam(route) => service.open_team(route),
        Command::FindLinks => {
            service.find_links();
            Ok(())
        }
        Command::AddMember(name) => match service.add_member(&name) {
            Ok(invite) => return s.deliver(events, Event::Invite(invite)),
            Err(e) => Err(e),
        },
        Command::RenewCode(id) => match service.renew_code(&id) {
            Ok(invite) => return s.deliver(events, Event::Invite(invite)),
            Err(e) => Err(e),
        },
        Command::DeleteMember(id) => service.delete_member(&id),
        Command::ShareWorkspace { id, on } => service.share_workspace(&id, on),
        Command::Download(id) => {
            service.download(&id);
            Ok(())
        }
        Command::PauseDownload(id) => {
            service.pause_download(&id);
            Ok(())
        }
        Command::DiscardDownload(id) => service.discard_download(&id),
        Command::UseFound(path) => service.use_found(&path),
        Command::FindModels => {
            service.find_models();
            Ok(())
        }
        Command::ImportModel(path) => {
            service.import_model(path);
            Ok(())
        }
        Command::SelectModel(id) => service.select_model(&id),
        Command::DeleteModel(id) => service.delete_model(&id),
        Command::SelectEngine(id) => service.select_engine(&id),
        Command::DeleteEngine(id) => service.delete_engine(&id),
        Command::Unload => {
            service.unload();
            Ok(())
        }
        Command::Change(change) => service.update_settings(|c| match change {
            Setting::Lang(v) => c.lang = v,
            Setting::Theme(v) => c.theme = v,
            Setting::UiScale(v) => c.ui_scale = v.clamp(100, 200),
            Setting::OfflineLock(v) => c.offline_lock = v,
            Setting::ContextTokens(v) => c.context_tokens = v,
            Setting::Thinking(v) => c.thinking = v,
            Setting::UseDocuments(v) => c.use_documents = v,
        }),
        Command::LoadAudit => match service.audit_log() {
            Ok(log) => return s.deliver(events, Event::Audit(log)),
            Err(e) => Err(e),
        },
        Command::ExportAudit(path) => service.export_audit(&path),
        Command::AddDocuments(paths) => {
            service.add_documents(paths);
            Ok(())
        }
        Command::AddRecording { path, workspace } => service.add_recording(path, &workspace),
        Command::StopReading => {
            service.stop_reading();
            Ok(())
        }
        Command::DeleteDocument(id) => service.delete_document(&id),
        Command::WriteMinutes(id) => service.digest(&id).map(|c| *lock(&s.open) = Some(c)),
        Command::ReadDocument(id) => match service.document_text(&id) {
            Ok((name, parts)) => return s.deliver(events, Event::Document { id, name, parts }),
            Err(e) => Err(e),
        },
        Command::RenameWorkspace { id, name } => service.rename_workspace(&id, &name),
        // Cuộc trò chuyện đang mở thuộc không gian cũ.
        Command::CreateWorkspace(name) => {
            *lock(&s.open) = None;
            service.create_workspace(&name)
        }
        Command::SelectWorkspace(id) => {
            *lock(&s.open) = None;
            service.select_workspace(&id)
        }
        Command::DeleteWorkspace(id) => {
            *lock(&s.open) = None;
            service.delete_workspace(&id)
        }
    };
    match result {
        Ok(()) => Ok(()),
        Err(e) => s.deliver(events, Event::Failed(Arc::new(e))),
    }
}

/// So trạng thái hiện tại với những gì đã gửi, chỉ gửi phần khác.
#[derive(Default)]
struct Pump {
    settings: Option<Settings>,
    status: Option<Status>,
    revision: Option<u64>,
    open: Option<Option<String>>,
    /// (tin đang viết, số byte đã gửi, đang suy luận, số tin bị lược)
    text: Option<(i64, usize, bool, usize)>,
    /// Đường dẫn các model đã có trong danh sách, đọc ở `revision` nào.
    listed: Option<(u64, Vec<PathBuf>)>,
}

impl Pump {
    fn run(mut self, inner: &Inner, s: &Shared, tx: &mpsc::Sender<Event>) {
        while s.wait() {
            if self.step(inner, s, tx).is_err() {
                return;
            }
            std::thread::sleep(FLUSH);
        }
    }

    /// Bỏ các model đã thêm vào danh sách. Hàm `step` chạy rất dày khi đang trả lời nên chỉ đọc lại khi dữ liệu đổi.
    fn unlisted(&mut self, inner: &Inner, mut found: Vec<Found>, revision: u64) -> Vec<Found> {
        if !found.is_empty() {
            if self.listed.as_ref().is_none_or(|(r, _)| *r != revision) {
                let paths = inner.storage.models().unwrap_or_default().into_iter();
                self.listed = Some((revision, paths.map(|m| m.path.canonicalize().unwrap_or(m.path)).collect()));
            }
            found.retain(|f| self.listed.as_ref().is_none_or(|(_, l)| !l.contains(&f.path)));
        }
        found
    }

    fn step(&mut self, inner: &Inner, s: &Shared, tx: &mpsc::Sender<Event>) -> std::result::Result<(), ()> {
        let (live, error) = {
            let mut l = lock(&inner.live);
            let error = l.error.take();
            (l.clone(), error)
        };
        let open = lock(&s.open).clone();
        let settings = lock(&inner.settings).clone();

        let recommended =
            gfw_models::select::recommend(&catalog().models, &live.hardware, live.free_disk, settings.context_tokens);
        let engine = inner.engine_entry();
        let engines = catalog().engines_for(&live.hardware);
        let status = Status {
            engine_installed: engine.is_some_and(|e| inner.engine_installed(e).is_some()),
            engine_id: engine.map(|e| e.id.clone()),
            installed_engines: engines
                .into_iter()
                .filter(|e| inner.engine_installed(e).is_some())
                .map(|e| e.id.clone())
                .collect(),
            engine_memory: round(live.engine_memory),
            memory_used: round(live.memory_used),
            memory_total: live.memory_total,
            free_disk: round(live.free_disk),
            recommended: recommended.map(|m| m.id.clone()),
            unboosted: inner.unboosted(),
            models_dir: inner.models_dir(),
            generating: {
                let own = live.generation.as_ref().filter(|g| g.member.is_none()).map(|g| &g.conversation);
                own.or_else(|| live.waiting.iter().find(|w| w.member.is_none()).map(|w| &w.conversation)).cloned()
            },
            serving: live.generation.as_ref().and_then(|g| g.member.as_ref()).map(|m| m.name.clone()),
            queued: live.waiting.iter().filter(|w| w.member.is_some()).count(),
            team: live.team,
            engine: live.engine,
            transfers: live.transfers,
            importing: live.importing,
            found: self.unlisted(inner, live.found, live.revision),
            reading: live.reading,
            reading_page: live.reading_page,
            reading_time: live.reading_time,
            writing_part: live.generation.as_ref().filter(|g| g.member.is_none()).and_then(|g| g.part),
            hardware: live.hardware,
        };
        if self.settings.as_ref() != Some(&settings) {
            self.settings = Some(settings.clone());
            s.deliver(tx, Event::Settings(settings.clone()))?;
        }
        if self.status.as_ref() != Some(&status) {
            self.status = Some(status.clone());
            s.deliver(tx, Event::Status(Box::new(status)))?;
        }

        let changed = self.revision != Some(live.revision);
        if changed {
            self.revision = Some(live.revision);
            let load = || {
                let (db, w) = (&inner.storage, &settings.workspace);
                Ok(Event::Library {
                    workspaces: db.workspaces()?,
                    documents: db.documents(w)?,
                    conversations: db.conversations(w)?,
                    models: db.models()?,
                    tasks: db.tasks(w)?,
                    templates: db.templates()?,
                    members: db.members()?,
                })
            };
            s.deliver(tx, load().unwrap_or_else(|e: Error| Event::Failed(Arc::new(e))))?;
        }

        let writing = live.generation.filter(|g| Some(&g.conversation) == open.as_ref());
        if changed || self.open.as_ref() != Some(&open) {
            self.open = Some(open.clone());
            self.text = None;
            let messages = open.as_ref().map_or_else(|| Ok(vec![]), |id| inner.storage.messages(id));
            let event = match messages {
                Ok(mut messages) => {
                    // Cơ sở dữ liệu chậm hơn tối đa một giây so với chữ đang viết.
                    if let Some(g) = &writing
                        && let Some(m) = messages.iter_mut().find(|m| m.id == g.message_id)
                    {
                        m.content.clone_from(&g.text);
                        self.text = Some((g.message_id, g.text.len(), false, 0));
                    }
                    Event::Conversation { id: open, messages }
                }
                Err(e) => Event::Failed(Arc::new(e)),
            };
            s.deliver(tx, event)?;
        }

        if let (Some(g), Some((id, sent, thinking, dropped))) = (writing, &mut self.text)
            && *id == g.message_id
            && (g.text.len() > *sent || g.thinking != *thinking || g.dropped != *dropped)
        {
            let append = g.text[*sent..].to_string();
            (*sent, *thinking, *dropped) = (g.text.len(), g.thinking, g.dropped);
            s.deliver(tx, Event::Text { message: *id, append, thinking: g.thinking, dropped: g.dropped })?;
        }
        error.map_or(Ok(()), |e| s.deliver(tx, Event::Failed(e)))
    }
}

fn round(n: u64) -> u64 {
    n / MEMORY_STEP * MEMORY_STEP
}

// `Error` không so sánh được; cùng một lỗi nghĩa là cùng một `Arc`.
impl PartialEq for Phase {
    fn eq(&self, other: &Self) -> bool {
        match (self, other) {
            (Phase::Failed(a), Phase::Failed(b)) => Arc::ptr_eq(a, b),
            (a, b) => std::mem::discriminant(a) == std::mem::discriminant(b),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Generation;
    use gfw_storage::{Role, Status as Saved};

    fn open() -> (tempfile::TempDir, Client, mpsc::Receiver<Event>) {
        let dir = tempfile::tempdir().unwrap();
        let (client, rx) = start(Paths::new(dir.path()));
        (dir, client, rx)
    }

    fn until<T>(rx: &mut mpsc::Receiver<Event>, mut f: impl FnMut(Event) -> Option<T>) -> T {
        loop {
            if let Some(v) = f(rx.blocking_recv().expect("dịch vụ còn chạy")) {
                return v;
            }
        }
    }

    #[test]
    fn rejected_message_comes_back_whole() {
        let (_dir, client, mut rx) = open();
        assert!(client.send(Command::Send { conversation: None, text: "Tiếng Việt\ncó dấu".into() }));
        let (text, error) = until(&mut rx, |e| match e {
            Event::SendRejected { text, error } => Some((text, error)),
            _ => None,
        });
        assert_eq!(text, "Tiếng Việt\ncó dấu");
        assert!(matches!(*error, Error::EngineMissing | Error::Unsupported(_)), "{error:?}");
    }

    #[test]
    fn settings_round_trip() {
        let (_dir, client, mut rx) = open();
        assert!(client.send(Command::Change(Setting::OfflineLock(true))));
        until(&mut rx, |e| matches!(e, Event::Settings(s) if s.offline_lock).then_some(()));
    }

    /// Giao diện đọc chậm hơn nhiều so với tốc độ viết vẫn phải nhận đủ, đúng thứ tự.
    #[test]
    fn slow_reader_loses_nothing() {
        let (_dir, client, mut rx) = open();
        until(&mut rx, |e| matches!(e, Event::Library { .. }).then_some(()));
        let inner = client.shared.inner.get().unwrap().upgrade().unwrap();
        let conversation = inner.storage.create_conversation("default", "test").unwrap();
        let id = inner.storage.add_message(&conversation, Role::Assistant, "", Saved::Streaming, None).unwrap();
        inner.live(|l| {
            l.revision += 1;
            l.generation = Some(Generation {
                conversation: conversation.clone(),
                message_id: id,
                member: None,
                text: String::new(),
                thinking: false,
                dropped: 0,
                part: None,
                first_token: None,
            });
        });
        assert!(client.send(Command::OpenConversation(Some(conversation))));
        let writer = std::thread::spawn(move || {
            for i in 0..4000 {
                inner.live(|l| l.generation.as_mut().unwrap().text += &format!("chữ{i} "));
                if i % 10 == 0 {
                    std::thread::sleep(Duration::from_millis(1));
                }
            }
        });
        let expected: String = (0..4000).map(|i| format!("chữ{i} ")).collect();
        let (mut got, mut events) = (String::new(), 0);
        while got.len() < expected.len() {
            match rx.blocking_recv().unwrap() {
                Event::Conversation { messages, .. } if !messages.is_empty() => got.clone_from(&messages[0].content),
                Event::Text { append, .. } => {
                    got += &append;
                    events += 1;
                    std::thread::sleep(Duration::from_millis(60));
                }
                _ => {}
            }
        }
        writer.join().unwrap();
        assert_eq!(got, expected);
        assert!(events < 100, "chữ phải được gom, có {events} sự kiện");
    }

    /// Không ai đọc sự kiện nữa thì đóng vẫn phải xong.
    #[test]
    fn shutdown_does_not_wait_for_a_stuck_reader() {
        let (_dir, mut client, rx) = open();
        for _ in 0..60 {
            let _ = client.send(Command::LoadAudit);
        }
        std::thread::sleep(Duration::from_millis(200));
        let t = std::time::Instant::now();
        client.shutdown();
        assert!(t.elapsed() < Duration::from_secs(4), "{:?}", t.elapsed());
        drop(rx);
    }

    #[test]
    fn second_instance_is_refused() {
        let (dir, _client, mut rx) = open();
        until(&mut rx, |e| matches!(e, Event::Library { .. }).then_some(()));
        let (_second, mut rx2) = start(Paths::new(dir.path()));
        assert!(matches!(rx2.blocking_recv(), Some(Event::Fatal(e)) if matches!(*e, Error::AlreadyRunning)));
    }
}
