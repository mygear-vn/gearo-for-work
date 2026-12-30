//! View-model: nhận `Event`, giữ dữ liệu cho màn hình. Không biết gì về GPUI nên thử được bằng test thường.

use gfw_core::{Error, Settings};
use gfw_service::bus::{Event, Status};
use gfw_service::{AuditEntry, Conversation, Message, ModelRecord, Role};
use std::sync::Arc;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Page {
    #[default]
    Chat,
    Models,
    Settings,
}

/// Giao diện cần làm gì sau một sự kiện.
#[derive(Clone, Debug, PartialEq)]
pub enum Change {
    /// Vẽ lại phần dùng dữ liệu chung.
    Redraw,
    /// Danh sách tin nhắn đổi; `switched` khi chuyển sang cuộc trò chuyện khác.
    Messages { switched: bool },
    /// Chữ mới của tin đang viết.
    Text { message: i64, append: String },
    /// Tin không gửi được, trả chữ về ô nhập.
    Restore(String),
    /// Giao diện hoặc cỡ chữ đổi.
    Appearance,
}

#[derive(Default)]
pub struct Vm {
    pub page: Page,
    /// `None` cho tới khi dịch vụ mở xong dữ liệu.
    pub settings: Option<Settings>,
    pub status: Status,
    pub conversations: Vec<Conversation>,
    pub models: Vec<ModelRecord>,
    pub library_loaded: bool,
    pub open: Option<String>,
    pub messages: Vec<Message>,
    pub thinking: bool,
    pub dropped: usize,
    /// Đã bấm gửi nhưng dịch vụ chưa phản hồi.
    pub sending: bool,
    pub error: Option<Arc<Error>>,
    pub fatal: Option<Arc<Error>>,
    pub audit: Vec<AuditEntry>,
}

impl Vm {
    pub fn apply(&mut self, event: Event) -> Change {
        match event {
            Event::Settings(new) => {
                let looks = |s: &Settings| (s.theme, s.ui_scale);
                let same = self.settings.as_ref().is_some_and(|old| looks(old) == looks(&new));
                self.settings = Some(new);
                if same { Change::Redraw } else { Change::Appearance }
            }
            Event::Status(s) => {
                if s.generating.is_none() {
                    (self.thinking, self.dropped) = (false, 0);
                }
                self.status = *s;
                Change::Redraw
            }
            Event::Library { conversations, models, .. } => {
                (self.conversations, self.models, self.library_loaded) = (conversations, models, true);
                Change::Redraw
            }
            Event::Conversation { id, messages } => {
                let switched = self.open != id;
                (self.open, self.messages, self.sending) = (id, messages, false);
                Change::Messages { switched }
            }
            Event::Text { message, append, thinking, dropped } => {
                (self.thinking, self.dropped) = (thinking, dropped);
                if let Some(m) = self.messages.iter_mut().rev().find(|m| m.id == message) {
                    m.content += &append;
                }
                Change::Text { message, append }
            }
            Event::SendRejected { text, error } => {
                (self.sending, self.error) = (false, Some(error));
                Change::Restore(text)
            }
            // Giao diện Linux chưa có mục Tài liệu và Nhóm.
            Event::Document { .. } | Event::Comparison { .. } | Event::Invite(_) => Change::Redraw,
            Event::Failed(e) => {
                (self.sending, self.error) = (false, Some(e));
                Change::Redraw
            }
            Event::Audit(log) => {
                self.audit = log;
                Change::Redraw
            }
            Event::Fatal(e) => {
                self.fatal = Some(e);
                Change::Redraw
            }
        }
    }

    pub fn lang(&self) -> gfw_core::Lang {
        self.settings.as_ref().map_or_else(Default::default, |s| s.lang)
    }

    pub fn active_model(&self) -> Option<&ModelRecord> {
        let id = self.settings.as_ref()?.active_model.as_ref()?;
        self.models.iter().find(|m| m.id == *id)
    }

    pub fn ready(&self) -> bool {
        self.status.engine_installed && self.active_model().is_some()
    }

    /// Cuộc trò chuyện đang mở có đang được trả lời không.
    pub fn writing(&self) -> bool {
        self.open.is_some() && self.status.generating == self.open
    }

    pub fn can_send(&self) -> bool {
        self.ready() && !self.sending && self.status.generating.is_none()
    }

    /// Chỉ câu trả lời cuối cùng viết lại được.
    pub fn can_regenerate(&self, ix: usize) -> bool {
        self.can_send() && ix + 1 == self.messages.len() && self.messages[ix].role == Role::Assistant
    }

    pub fn title(&self) -> Option<&str> {
        let id = self.open.as_ref()?;
        self.conversations.iter().find(|c| c.id == *id).map(|c| c.title.as_str())
    }
}

/// Chỉ mở liên kết web và thư; `file:`, `javascript:` và các scheme lạ bị bỏ.
pub fn openable(url: &str) -> bool {
    let lower = url.trim().to_ascii_lowercase();
    ["https://", "http://", "mailto:"].iter().any(|s| lower.starts_with(s)) && !url.chars().any(char::is_control)
}

#[cfg(test)]
mod tests {
    use super::*;
    use gfw_service::Status as Saved;

    fn message(id: i64, role: Role, content: &str) -> Message {
        Message {
            id,
            role,
            content: content.into(),
            status: Saved::Done,
            model: None,
            metrics: None,
            sources: None,
            recording: None,
            steps: None,
            rule: None,
        }
    }

    fn open(vm: &mut Vm, id: &str, messages: Vec<Message>) -> Change {
        vm.apply(Event::Conversation { id: Some(id.into()), messages })
    }

    #[test]
    fn stream_appends_to_the_right_message() {
        let mut vm = Vm::default();
        let first = open(&mut vm, "a", vec![message(1, Role::User, "hỏi"), message(2, Role::Assistant, "Tiếng ")]);
        assert_eq!(first, Change::Messages { switched: true });
        let c = vm.apply(Event::Text { message: 2, append: "Việt".into(), thinking: false, dropped: 3 });
        assert_eq!(c, Change::Text { message: 2, append: "Việt".into() });
        assert_eq!((vm.messages[1].content.as_str(), vm.dropped), ("Tiếng Việt", 3));
        assert_eq!(open(&mut vm, "a", vec![]), Change::Messages { switched: false });
    }

    #[test]
    fn rejected_text_returns_to_the_composer() {
        let mut vm = Vm { sending: true, ..Vm::default() };
        let c = vm.apply(Event::SendRejected { text: "nháp".into(), error: Arc::new(Error::ModelMissing) });
        assert_eq!(c, Change::Restore("nháp".into()));
        assert!(!vm.sending && vm.error.is_some());
    }

    #[test]
    fn writing_only_in_the_open_conversation() {
        let mut vm = Vm::default();
        open(&mut vm, "a", vec![]);
        vm.apply(Event::Status(Box::new(Status { generating: Some("b".into()), ..Status::default() })));
        assert!(!vm.writing() && !vm.can_send());
        vm.apply(Event::Status(Box::new(Status { generating: Some("a".into()), ..Status::default() })));
        assert!(vm.writing());
    }

    #[test]
    fn dangerous_links_are_refused() {
        for bad in ["file:///etc/passwd", "javascript:alert(1)", "smb://host/x", "vscode://x", "https://a\n.b"] {
            assert!(!openable(bad), "{bad}");
        }
        assert!(openable("https://mygear.com.vn") && openable("mailto:a@b.vn"));
    }
}
