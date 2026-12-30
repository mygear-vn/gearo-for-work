//! Kiểu dữ liệu dùng chung: ngôn ngữ, lỗi, đường dẫn, cấu hình.

use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Lang {
    #[default]
    #[serde(alias = "Vi")]
    Vi,
    #[serde(alias = "En")]
    En,
}

impl Lang {
    /// Chọn chuỗi theo ngôn ngữ. Hai bản dịch nằm cạnh nhau nên không thể thiếu một bên.
    pub fn pick<T>(self, vi: T, en: T) -> T {
        match self {
            Lang::Vi => vi,
            Lang::En => en,
        }
    }
}

pub type Result<T> = std::result::Result<T, Error>;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("offline lock is on")]
    Offline,
    #[error("host not allowed: {0}")]
    HostNotAllowed(String),
    #[error("network: {0}")]
    Network(String),
    #[error("checksum mismatch: {0}")]
    HashMismatch(String),
    #[error("not enough disk space: need {need} bytes, {free} free")]
    DiskFull { need: u64, free: u64 },
    #[error("cancelled")]
    Cancelled,
    #[error("no engine installed")]
    EngineMissing,
    #[error("no model selected")]
    ModelMissing,
    #[error("engine exited: {0}")]
    EngineExited(String),
    #[error("out of memory: {0}")]
    OutOfMemory(String),
    #[error("engine does not work here: {0}")]
    EngineUnusable(String),
    #[error("engine: {0}")]
    Engine(String),
    #[error("message needs {need} tokens, context has {limit}")]
    ContextFull { need: usize, limit: usize },
    #[error("invalid file: {0}")]
    InvalidFile(String),
    #[error("document type is not supported")]
    DocumentUnsupported,
    #[error("document is too large")]
    DocumentTooLarge,
    #[error("document has no text")]
    DocumentHasNoText,
    #[error("document encoding is unknown")]
    DocumentEncoding,
    #[error("text recognition is not available")]
    ScanUnavailable,
    #[error("text recognition failed")]
    ScanFailed,
    /// Tài liệu đã được thêm nhưng còn thiếu chừng này trang quét.
    #[error("{0} scanned pages could not be read")]
    ScanIncomplete(usize),
    #[error("speech recognition is not available")]
    SpeechUnavailable,
    #[error("speech recognition failed")]
    SpeechFailed,
    /// Bản ghi đã được thêm nhưng chỉ tới giây này.
    #[error("recording was read only up to second {0}")]
    SpeechIncomplete(u32),
    #[error("no speech was found")]
    NoSpeech,
    #[error("the document is no longer in the workspace")]
    DocumentGone,
    /// Nhiều file trong cùng một lần thêm: tên và lý do.
    #[error("{} documents could not be read", .0.len())]
    Documents(Vec<(String, Error)>),
    #[error("the folder is gone")]
    FolderGone,
    #[error("the folder is too wide")]
    FolderTooWide,
    #[error("too many steps")]
    TooManySteps,
    #[error("undo the file changes first")]
    UndoFirst,
    #[error("already answering")]
    Busy,
    #[error("{0} is empty")]
    FieldMissing(String),
    #[error("the document is too long to summarise")]
    SummaryTooLong,
    #[error("no task table in the answer")]
    NoTasks,
    #[error("no table in the answer")]
    NoTable,
    /// Chưa cài ứng dụng nối mạng này.
    #[error("{0} is not installed")]
    LinkMissing(&'static str),
    #[error("Tailscale is not connected")]
    TailscaleOff,
    #[error("team link: {0}")]
    Link(String),
    /// Cloudflare nhận đường hầm nhưng địa chỉ không vào được.
    #[error("the tunnel address does not answer")]
    TunnelUnreachable,
    #[error("offline lock is on, so the team cannot connect")]
    TeamOffline,
    /// Câu trả lời cho thành viên khi máy chủ chưa có model.
    #[error("the host is not ready")]
    HostNotReady,
    #[error("the queue is full")]
    QueueFull,
    #[error("the message is too long")]
    MessageTooLong,
    #[error("unsafe archive: {0}")]
    UnsafeArchive(String),
    #[error("unsupported platform: {0}")]
    Unsupported(String),
    #[error("already running")]
    AlreadyRunning,
    #[error("storage: {0}")]
    Storage(String),
    #[error("io: {0}")]
    Io(#[from] std::io::Error),
}

/// 754 thành "12:34", từ một giờ thì "1:02:05".
pub fn clock(seconds: u32) -> String {
    let (h, m, s) = (seconds / 3600, seconds / 60 % 60, seconds % 60);
    if h > 0 { format!("{h}:{m:02}:{s:02}") } else { format!("{m}:{s:02}") }
}

impl Error {
    /// Lỗi khi đọc từ máy khác: bỏ chi tiết của máy chủ, đổi lời khuyên thành việc thành viên làm được.
    pub fn for_member(&self) -> &Self {
        match self {
            Error::ContextFull { .. } => &Error::MessageTooLong,
            Error::Cancelled | Error::Busy | Error::QueueFull | Error::MessageTooLong => self,
            _ => &Error::HostNotReady,
        }
    }

    /// Thông báo cho người dùng: chuyện gì xảy ra và làm gì tiếp theo.
    pub fn message(&self, lang: Lang) -> String {
        match self {
            Error::Offline => lang
                .pick(
                    "Khóa ngoại tuyến đang bật nên không tải được. Tắt khóa trong Cài đặt rồi thử lại.",
                    "The offline lock is on, so nothing can be downloaded. Turn it off in Settings and try again.",
                )
                .into(),
            Error::HostNotAllowed(h) => lang.pick(
                format!("Đã chặn kết nối tới {h} vì không nằm trong danh sách nguồn được phép."),
                format!("Blocked a connection to {h}: it is not on the list of allowed sources."),
            ),
            Error::Network(d) => lang.pick(
                format!("Mất kết nối khi tải. Phần đã tải được giữ lại, bấm Tiếp tục để tải nốt. ({d})"),
                format!("The connection was lost. What was downloaded is kept; press Resume to continue. ({d})"),
            ),
            Error::HashMismatch(n) => lang.pick(
                format!("{n} không khớp mã kiểm tra nên đã bị xóa. Hãy tải lại từ đầu."),
                format!("{n} did not match its checksum and was deleted. Download it again."),
            ),
            Error::DiskFull { need, free } => lang.pick(
                format!("Không đủ dung lượng: cần {}, còn {}.", bytes(*need), bytes(*free)),
                format!("Not enough disk space: {} needed, {} free.", bytes(*need), bytes(*free)),
            ),
            Error::Cancelled => lang.pick("Đã dừng.", "Stopped.").into(),
            Error::EngineMissing => lang
                .pick(
                    "Chưa cài bộ chạy AI. Mở mục Models để cài.",
                    "The AI engine is not installed. Open Models to install it.",
                )
                .into(),
            Error::EngineUnusable(d) => lang.pick(
                format!("Bộ chạy này không chạy được trên máy. Mở Models để cài bộ chạy kế tiếp. ({d})"),
                format!("This engine does not work on this computer. Open Models to install the next one. ({d})"),
            ),
            Error::ModelMissing => lang
                .pick(
                    "Chưa chọn model. Mở mục Models để tải hoặc chọn một model.",
                    "No model is selected. Open Models to download or choose one.",
                )
                .into(),
            Error::EngineExited(d) => lang.pick(
                format!("Bộ chạy AI dừng đột ngột. Gửi lại để khởi động lại. Chi tiết: {d}"),
                format!("The AI engine stopped unexpectedly. Send again to restart it. Details: {d}"),
            ),
            Error::OutOfMemory(d) => lang.pick(
                format!("Không đủ bộ nhớ để chạy model. Chọn model nhỏ hơn hoặc giảm độ dài ngữ cảnh trong Cài đặt. Chi tiết: {d}"),
                format!("Not enough memory to run this model. Choose a smaller model or lower the context length in Settings. Details: {d}"),
            ),
            Error::Engine(d) => lang.pick(
                format!("Bộ chạy AI báo lỗi: {d}"),
                format!("The AI engine reported an error: {d}"),
            ),
            Error::ContextFull { need, limit } => lang.pick(
                format!("Tin nhắn dài {need} token, vượt ngữ cảnh {limit} token. Rút ngắn tin nhắn hoặc tăng ngữ cảnh trong Cài đặt."),
                format!("The message is {need} tokens, more than the {limit}-token context. Shorten it or raise the context length in Settings."),
            ),
            Error::InvalidFile(d) => lang.pick(
                format!("Không dùng được file này: {d}"),
                format!("This file cannot be used: {d}"),
            ),
            Error::DocumentUnsupported => lang
                .pick(
                    "Chưa đọc được loại file này. Dùng PDF, Word (.docx), Excel, PowerPoint (.pptx), TXT, Markdown, CSV; trên macOS dùng được cả ảnh.",
                    "This file type cannot be read. Use PDF, Word (.docx), Excel, PowerPoint (.pptx), TXT, Markdown or CSV; images work on macOS.",
                )
                .into(),
            Error::DocumentTooLarge => lang
                .pick(
                    "Tài liệu quá lớn. Hãy tách thành các file nhỏ hơn 100 MB.",
                    "The document is too large. Split it into files under 100 MB.",
                )
                .into(),
            Error::DocumentHasNoText if cfg!(target_os = "macos") => {
                lang.pick("Không tìm thấy chữ nào trong tài liệu.", "No text was found in the document.").into()
            }
            Error::DocumentHasNoText => lang
                .pick(
                    "Tài liệu không có chữ để đọc. Bản quét hoặc ảnh chụp cần được nhận dạng chữ (OCR) trước.",
                    "The document has no readable text. Scans and photos need text recognition (OCR) first.",
                )
                .into(),
            Error::ScanUnavailable => lang
                .pick(
                    "Tài liệu là bản quét, và máy này chưa có bộ nhận dạng chữ tiếng Việt.",
                    "This document is a scan, and Vietnamese text recognition is not available on this computer.",
                )
                .into(),
            Error::ScanFailed => lang
                .pick(
                    "Bộ nhận dạng chữ của macOS không chạy được. Việc này hay xảy ra khi ổ đĩa gần đầy: hãy giải phóng bớt dung lượng rồi thêm lại file.",
                    "The macOS text recogniser did not run. This often happens when the disk is nearly full: free some space, then add the file again.",
                )
                .into(),
            Error::ScanIncomplete(n) => lang.pick(
                format!("Đã thêm, nhưng còn {n} trang quét chưa đọc được. Mở mục Tài liệu và chọn Đọc lại file để thử lại."),
                format!("Added, but {n} scanned pages could not be read. Choose Read the file again in Documents to retry."),
            ),
            Error::SpeechUnavailable => lang
                .pick(
                    "Máy chưa có bộ nhận dạng giọng nói tiếng Việt. Cần macOS 26 trở lên. Mở Cài đặt hệ thống, mục Bàn phím, phần Đọc chính tả, thêm tiếng Việt, rồi thêm lại file.",
                    "Vietnamese speech recognition is not installed. It needs macOS 26 or later. In System Settings, open Keyboard, then Dictation, add Vietnamese, then add the file again.",
                )
                .into(),
            Error::SpeechFailed => lang
                .pick(
                    "Bộ nhận dạng giọng nói của macOS không chạy được. Hãy thêm lại file để thử lần nữa.",
                    "The macOS speech recogniser did not run. Add the file again to retry.",
                )
                .into(),
            Error::SpeechIncomplete(s) => lang.pick(
                format!("Đã thêm, nhưng chỉ nghe được tới {}. Mở mục Tài liệu và chọn Đọc lại file để thử lại.", clock(*s)),
                format!("Added, but only up to {}. Choose Read the file again in Documents to retry.", clock(*s)),
            ),
            Error::NoSpeech => lang
                .pick("Không nghe thấy tiếng nói nào trong file.", "No speech was found in the file.")
                .into(),
            Error::DocumentGone => lang
                .pick(
                    "File này không còn trong mục Tài liệu. Thêm lại file rồi thử lại.",
                    "This file is no longer in Documents. Add it again, then retry.",
                )
                .into(),
            Error::DocumentEncoding => lang
                .pick(
                    "File không dùng bảng mã UTF-8. Mở file và lưu lại với mã UTF-8 rồi thêm lại.",
                    "The file is not in UTF-8. Save it again as UTF-8, then add it once more.",
                )
                .into(),
            Error::Documents(list) => {
                let shown: Vec<_> = list.iter().take(5).map(|(n, e)| format!("{n}: {}", e.message(lang))).collect();
                let more = list.len() - shown.len();
                let tail = if more == 0 {
                    String::new()
                } else {
                    lang.pick(format!("\nVà {more} file khác."), format!("\nAnd {more} more files."))
                };
                shown.join("\n") + &tail
            }
            Error::FolderGone => lang
                .pick(
                    "Không mở được thư mục đã giao. Có thể nó đã bị chuyển, đổi tên hoặc ổ đĩa chưa cắm. Hãy chọn lại thư mục.",
                    "The chosen folder cannot be opened. It may have been moved or renamed, or its disk is not connected. Choose it again.",
                )
                .into(),
            Error::FolderTooWide => lang
                .pick(
                    "Không giao được thư mục này vì nó chứa cả ổ đĩa, thư mục người dùng hoặc dữ liệu của ứng dụng. Hãy chọn một thư mục công việc cụ thể.",
                    "This folder cannot be used: it covers a whole disk, your home folder or app data. Choose a specific work folder.",
                )
                .into(),
            Error::TooManySteps => lang
                .pick(
                    "Đã dừng vì yêu cầu cần quá nhiều bước. Những việc đã làm vẫn còn; gửi tiếp phần còn lại hoặc chia nhỏ yêu cầu.",
                    "Stopped: the request needed too many steps. What was done is kept; send the rest or split the request.",
                )
                .into(),
            Error::UndoFirst => lang
                .pick(
                    "Câu trả lời này đã thay đổi file. Hãy hoàn tác trước, rồi sửa hoặc trả lời lại.",
                    "This answer changed files. Undo the changes first, then edit or answer again.",
                )
                .into(),
            Error::Busy => lang
                .pick(
                    "Gearo đang trả lời câu trước. Đợi xong hoặc bấm Dừng rồi gửi lại.",
                    "Gearo is still answering. Wait for it, or press Stop and send again.",
                )
                .into(),
            Error::FieldMissing(l) => {
                lang.pick(format!("Bạn chưa điền mục “{l}”."), format!("“{l}” is still empty."))
            }
            Error::SummaryTooLong => lang
                .pick(
                    "Tài liệu dài quá nên tóm tắt cả bài sẽ mất nhiều giờ. Hãy tách thành từng phần, hoặc hỏi thẳng điều bạn cần tìm.",
                    "This document is so long that a full summary would take hours. Split it, or ask about the part you need.",
                )
                .into(),
            Error::NoTasks => lang
                .pick(
                    "Câu trả lời này không có bảng việc cần làm.",
                    "This answer has no table of tasks.",
                )
                .into(),
            Error::NoTable => lang.pick("Câu trả lời này không có bảng nào.", "This answer has no table.").into(),
            Error::LinkMissing(app) => lang.pick(
                format!("Máy này chưa cài {app}. Cài xong rồi mở lại mục Nhóm."),
                format!("{app} is not installed on this computer. Install it, then open Team again."),
            ),
            Error::TailscaleOff => lang
                .pick(
                    "Tailscale chưa kết nối. Mở Tailscale, đăng nhập rồi thử lại.",
                    "Tailscale is not connected. Open Tailscale, sign in and try again.",
                )
                .into(),
            Error::Link(d) => lang.pick(
                format!("Không nối được cho nhóm. Thử lại sau ít phút. ({d})"),
                format!("The team could not be connected. Try again in a few minutes. ({d})"),
            ),
            Error::TunnelUnreachable => lang
                .pick(
                    "Cloudflare đã nhận kết nối nhưng địa chỉ họ cấp chưa vào được, nên Gearo đã đóng lại. Địa chỉ tạm của Cloudflare đôi khi như vậy: thử lại sau, cập nhật cloudflared, hoặc dùng Tailscale.",
                    "Cloudflare accepted the connection, but the address it gave does not work, so Gearo closed it. This happens with temporary addresses: try again later, update cloudflared, or use Tailscale.",
                )
                .into(),
            Error::TeamOffline => lang
                .pick(
                    "Khóa ngoại tuyến đang bật nên không mở cho nhóm được. Tắt khóa trong Cài đặt rồi thử lại.",
                    "The offline lock is on, so the team cannot connect. Turn it off in Settings and try again.",
                )
                .into(),
            Error::HostNotReady => lang
                .pick(
                    "Máy chủ chưa có model để trả lời. Hãy báo cho người mở nhóm.",
                    "The host has no model ready. Let the person who runs it know.",
                )
                .into(),
            Error::QueueFull => lang
                .pick(
                    "Đang có nhiều người hỏi. Thử lại sau ít phút.",
                    "Many people are asking right now. Try again in a few minutes.",
                )
                .into(),
            Error::MessageTooLong => lang
                .pick("Tin nhắn dài quá. Hãy rút ngắn rồi gửi lại.", "The message is too long. Shorten it and send again.")
                .into(),
            Error::UnsafeArchive(d) => lang.pick(
                format!("Gói cài đặt có nội dung không an toàn nên đã bị từ chối: {d}"),
                format!("The package was rejected because its contents are unsafe: {d}"),
            ),
            Error::Unsupported(d) => lang.pick(
                format!("Chưa hỗ trợ trên máy này: {d}"),
                format!("Not supported on this computer: {d}"),
            ),
            Error::AlreadyRunning => lang
                .pick("Ứng dụng đang mở ở cửa sổ khác.", "The app is already open.")
                .into(),
            Error::Storage(d) => lang.pick(
                format!("Lỗi cơ sở dữ liệu: {d}"),
                format!("Database error: {d}"),
            ),
            Error::Io(e) => lang.pick(
                format!("Lỗi đọc hoặc ghi file: {e}"),
                format!("File error: {e}"),
            ),
        }
    }
}

/// Dung lượng dễ đọc, hệ thập phân như Finder và trang tải model.
pub fn bytes(n: u64) -> String {
    match n {
        0..1_000_000 => format!("{} KB", n.div_ceil(1000)),
        1_000_000..1_000_000_000 => format!("{} MB", n / 1_000_000),
        _ => format!("{:.1} GB", n as f64 / 1e9),
    }
}

/// RAM tính theo 1024 như hệ điều hành và nhãn máy ghi: máy 16 GB hiện đúng 16 GB.
pub fn ram(n: u64) -> String {
    let gib = n as f64 / f64::from(1 << 30);
    if (gib - gib.round()).abs() < 0.05 { format!("{gib:.0} GB") } else { format!("{gib:.1} GB") }
}

#[derive(Clone, Debug)]
pub struct Paths {
    pub data: PathBuf,
}

impl Paths {
    pub fn new(data: impl Into<PathBuf>) -> Self {
        Self { data: data.into() }
    }

    /// Thư mục dữ liệu chuẩn của hệ điều hành; `GEARO_WORK_DATA` dùng để chạy thử tách biệt.
    pub fn standard() -> Option<Self> {
        if let Some(p) = std::env::var_os("GEARO_WORK_DATA") {
            return Some(Self::new(p));
        }
        let home = PathBuf::from(std::env::var_os("HOME").or_else(|| std::env::var_os("USERPROFILE"))?);
        Some(Self::new(if cfg!(target_os = "macos") {
            home.join("Library/Application Support/vn.mygear.gearo-for-work")
        } else if cfg!(windows) {
            std::env::var_os("LOCALAPPDATA").map_or(home, PathBuf::from).join("MYGEAR/Gearo for Work")
        } else {
            std::env::var_os("XDG_DATA_HOME")
                .map_or_else(|| home.join(".local/share"), PathBuf::from)
                .join("gearo-for-work")
        }))
    }

    /// Bộ đệm của bộ nhận dạng chữ; xóa được, macOS sẽ tạo lại.
    pub fn scan_cache(&self) -> PathBuf {
        self.data.join("cache/scan")
    }
    pub fn db(&self) -> PathBuf {
        self.data.join("gearo.sqlite")
    }
    pub fn engines(&self) -> PathBuf {
        self.data.join("engines")
    }
    pub fn default_models(&self) -> PathBuf {
        self.data.join("models")
    }

    pub fn create(&self) -> Result<()> {
        private_dir(&self.data)?;
        private_dir(&self.engines())?;
        private_dir(&self.default_models())
    }
}

/// Tạo thư mục chỉ chủ sở hữu truy cập được.
pub fn private_dir(p: &Path) -> Result<()> {
    std::fs::create_dir_all(p)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(p, std::fs::Permissions::from_mode(0o700))?;
    }
    Ok(())
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ThemeChoice {
    #[default]
    #[serde(alias = "Dark")]
    Dark,
    #[serde(alias = "Light")]
    Light,
    #[serde(alias = "System")]
    System,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub lang: Lang,
    pub theme: ThemeChoice,
    /// Cỡ chữ và khoảng cách, phần trăm, từ 100 đến 200.
    pub ui_scale: u32,
    /// Khi bật, ứng dụng từ chối mọi kết nối ra ngoài, kể cả tải model.
    pub offline_lock: bool,
    pub context_tokens: u32,
    /// Cho model suy luận trước khi trả lời: chậm hơn, phần suy luận không hiển thị.
    pub thinking: bool,
    pub models_dir: Option<PathBuf>,
    pub active_model: Option<String>,
    /// Bộ chạy người dùng tự chọn. `None` là để ứng dụng chọn theo máy.
    pub engine: Option<String>,
    /// Bộ chạy đã cài nhưng chạy thử không được trên máy này.
    pub failed_engines: Vec<String>,
    /// Không gian làm việc đang mở.
    pub workspace: String,
    /// Tìm trong tài liệu của không gian trước khi trả lời.
    pub use_documents: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            lang: Lang::Vi,
            // Trên macOS và Windows, app mới cài thường theo giao diện hệ thống.
            theme: if cfg!(target_os = "linux") { ThemeChoice::Dark } else { ThemeChoice::System },
            ui_scale: 100,
            offline_lock: false,
            context_tokens: 8192,
            thinking: false,
            models_dir: None,
            active_model: None,
            engine: None,
            failed_engines: vec![],
            workspace: "default".into(),
            use_documents: true,
        }
    }
}
