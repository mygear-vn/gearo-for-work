use crate::design::*;
use crate::features::models;
use crate::shell::Store;
use crate::vm::{Change, Page};
use gfw_core::Lang;
use gfw_service::bus::Command;
use gfw_service::{Engine, Message, Role as Speaker, Status as Saved};
use gpui_kit::prelude::*;
use gpui_kit::{
    AnyElement, ClipboardItem, Context, Entity, FollowMode, FontWeight, ListAlignment, ListState, Role, SharedString,
    Subscription, Window, div, list, px, rems,
};

/// Tin đang viết (hoặc vừa viết xong) giữ một khung Markdown riêng để khỏi phân tích lại từ đầu.
struct Streaming {
    message: i64,
    text: String,
    view: Entity<TextViewState>,
}

pub struct Chat {
    store: Entity<Store>,
    composer: Entity<TextareaState>,
    list: ListState,
    ids: Vec<i64>,
    streaming: Option<Streaming>,
    /// Đang sửa một tin đã gửi.
    editing: Option<i64>,
    /// Tin đã gửi đi, chờ dịch vụ nhận.
    outbox: Option<(String, Option<i64>)>,
    lang: Option<Lang>,
    _subscriptions: Vec<Subscription>,
}

impl Chat {
    pub fn new(store: Entity<Store>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let composer = cx.new(|cx| TextareaState::new(window, cx).auto_grow(2, 10).submit_on_enter(true));
        composer.update(cx, |c, cx| c.focus(window, cx));
        let list = ListState::new(0, ListAlignment::Top, px(400.));
        list.set_follow_mode(FollowMode::Tail);
        let subscriptions = vec![
            cx.subscribe_in(&composer, window, |this, input, event, window, cx| {
                // GPUI Kit báo Enter cả khi bộ gõ đang soạn dở; lúc đó Enter chỉ để chốt từ.
                if matches!(event, InputEvent::PressEnter { shift: false, .. }) && !input.read(cx).is_composing() {
                    this.submit(window, cx);
                }
            }),
            cx.subscribe_in(&store, window, Self::on_change),
            cx.observe(&store, |_, _, cx| cx.notify()),
        ];
        Self {
            store,
            composer,
            list,
            ids: vec![],
            streaming: None,
            editing: None,
            outbox: None,
            lang: None,
            _subscriptions: subscriptions,
        }
    }

    pub fn focus(&self, window: &mut Window, cx: &mut Context<Self>) {
        self.composer.update(cx, |c, cx| c.focus(window, cx));
    }

    fn on_change(&mut self, store: &Entity<Store>, change: &Change, window: &mut Window, cx: &mut Context<Self>) {
        match change {
            Change::Text { message, append } => {
                if let Some(s) = self.streaming.as_mut().filter(|s| s.message == *message) {
                    s.text += append;
                    s.view.update(cx, |v, cx| v.push_str(append, cx));
                }
                cx.notify();
            }
            Change::Messages { switched } => self.sync(store, *switched, window, cx),
            Change::Restore(text) => {
                let (_, editing) = self.outbox.take().unwrap_or_default();
                self.editing = editing;
                // Không đè lên chữ người dùng vừa gõ thêm trong lúc chờ.
                let typed = self.composer.read(cx).value();
                let text = if typed.is_empty() { text.clone() } else { format!("{text}\n{typed}") };
                self.composer.update(cx, |c, cx| c.set_value(text, window, cx));
            }
            Change::Appearance => self.list.remeasure(),
            Change::Redraw => {}
        }
    }

    /// Khớp danh sách ảo với dữ liệu mới, chỉ đo lại phần đổi.
    fn sync(&mut self, store: &Entity<Store>, switched: bool, window: &mut Window, cx: &mut Context<Self>) {
        let (ids, writing) = {
            let vm = &store.read(cx).vm;
            let ids: Vec<i64> = vm.messages.iter().map(|m| m.id).collect();
            let writing =
                vm.messages.last().filter(|m| m.status == Saved::Streaming).map(|m| (m.id, m.content.clone()));
            (ids, writing)
        };
        if switched {
            self.list.reset(ids.len());
            self.list.set_follow_mode(FollowMode::Tail);
            self.list.scroll_to_end();
            if self.outbox.is_none() {
                self.cancel_edit(window, cx);
            }
        } else {
            let same = self.ids.iter().zip(&ids).take_while(|(a, b)| a == b).count();
            self.list.splice(same..self.ids.len(), ids.len() - same);
            if same > 0 {
                self.list.remeasure_items(same - 1..same);
            }
            if ids.len() > same {
                self.list.scroll_to_end();
            }
        }
        self.outbox = None;
        self.ids = ids;
        match (writing, &mut self.streaming) {
            (Some((id, text)), Some(s)) if s.message == id => {
                // Chữ đã nhận luôn là phần đầu của bản đầy đủ; nối phần còn thiếu.
                match text.strip_prefix(s.text.as_str()) {
                    Some("") => {}
                    Some(rest) => s.view.update(cx, |v, cx| v.push_str(rest, cx)),
                    None => s.view = stream_view(&text, cx),
                }
                s.text = text;
            }
            (Some((message, text)), slot) => {
                let view = stream_view(&text, cx);
                *slot = Some(Streaming { message, text, view });
            }
            (None, _) => {}
        }
        cx.notify();
    }

    fn submit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let text = self.composer.read(cx).value().trim().to_string();
        let (can_send, conversation) = {
            let vm = &self.store.read(cx).vm;
            (vm.can_send(), vm.open.clone())
        };
        if text.is_empty() || !can_send {
            return;
        }
        let command = match (&conversation, self.editing) {
            (Some(c), Some(message)) => Command::EditAndResend { conversation: c.clone(), message, text: text.clone() },
            _ => Command::Send { conversation, text: text.clone() },
        };
        let accepted = self.store.update(cx, |s, cx| {
            let ok = s.send(command, cx);
            s.vm.sending = ok;
            ok
        });
        if accepted {
            self.outbox = Some((text, self.editing.take()));
            self.composer.update(cx, |c, cx| c.set_value("", window, cx));
            self.list.set_follow_mode(FollowMode::Tail);
            self.list.scroll_to_end();
        }
        cx.notify();
    }

    fn cancel_edit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.editing.take().is_some() {
            self.composer.update(cx, |c, cx| c.set_value("", window, cx));
            cx.notify();
        }
    }

    fn start_edit(&mut self, id: i64, text: String, window: &mut Window, cx: &mut Context<Self>) {
        self.editing = Some(id);
        self.composer.update(cx, |c, cx| {
            c.set_value(text, window, cx);
            c.focus(window, cx);
        });
        cx.notify();
    }

    fn row(&mut self, ix: usize, _: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let store = self.store.read(cx);
        let vm = &store.vm;
        let Some(m) = vm.messages.get(ix) else { return div().into_any_element() };
        let (m, lang, idle, again) = (m.clone(), vm.lang(), vm.can_send(), vm.can_regenerate(ix));
        let body = if m.role == Speaker::User {
            self.question(&m, lang, idle, cx).into_any_element()
        } else {
            self.reply(&m, lang, again, cx).into_any_element()
        };
        div()
            .w_full()
            .px_6()
            .py_3()
            .flex()
            .justify_center()
            .child(div().w_full().max_w(rems(50.)).child(body))
            .into_any_element()
    }

    fn question(&self, m: &Message, lang: Lang, idle: bool, cx: &mut Context<Self>) -> impl IntoElement {
        let (id, text) = (m.id, m.content.clone());
        let copy = m.content.clone();
        div()
            .id(("question", id as u64))
            .role(Role::Article)
            .aria_label(format!("{}: {}", lang.pick("Bạn", "You"), m.content))
            .group("message")
            .flex()
            .flex_col()
            .items_end()
            .gap_1()
            .child(div().max_w(rems(40.)).px_4().py_3().bg(cx.theme().secondary).child(m.content.clone()))
            .child(
                div().flex().gap_1().child(copy_button(("copy", id as u64), copy, lang)).child(
                    icon_button(("edit", id as u64), pencil(), lang.pick("Sửa và gửi lại", "Edit and resend"))
                        .disabled(!idle)
                        .on_click(
                            cx.listener(move |this, _, window, cx| this.start_edit(id, text.clone(), window, cx)),
                        ),
                ),
            )
    }

    fn reply(&self, m: &Message, lang: Lang, again: bool, cx: &mut Context<Self>) -> impl IntoElement {
        let vm = &self.store.read(cx).vm;
        let live = m.status == Saved::Streaming;
        let waiting = if !live || !m.content.is_empty() {
            None
        } else if matches!(vm.status.engine, Engine::Loading) {
            Some(lang.pick("Đang nạp model vào bộ nhớ…", "Loading the model into memory…"))
        } else if vm.thinking {
            Some(lang.pick("Đang suy luận…", "Thinking…"))
        } else {
            Some(lang.pick("Đang đọc câu hỏi…", "Reading your message…"))
        };
        let dropped = (live && vm.dropped > 0).then(|| {
            lang.pick(
                format!("Cuộc trò chuyện dài hơn ngữ cảnh, {} tin cũ nhất không được dùng.", vm.dropped),
                format!("This chat is longer than the context; the {} oldest messages are not used.", vm.dropped),
            )
        });
        let ended: Option<SharedString> = match m.status {
            Saved::Stopped => Some(lang.pick("Bạn đã dừng câu trả lời này.", "You stopped this answer.").into()),
            Saved::Truncated => Some(
                lang.pick("Câu trả lời bị cắt vì hết ngữ cảnh.", "The answer was cut off: the context is full.").into(),
            ),
            Saved::Interrupted => Some(lang.pick("Câu trả lời bị gián đoạn.", "The answer was interrupted.").into()),
            Saved::Done | Saved::Streaming => None,
        };
        let facts = m.metrics.map(|x| format!("{} token · {:.0} token/s", x.tokens, x.tokens_per_sec));
        let id = m.id as u64;
        let text = match self.streaming.as_ref().filter(|s| s.message == m.id && s.text == m.content) {
            Some(s) => answer(&s.view, lang),
            None => markdown(("answer", id), m.content.clone(), lang),
        };
        let conversation = vm.open.clone();
        let store = self.store.clone();
        div()
            .id(("reply", id))
            .role(Role::Article)
            .aria_label(lang.pick("Câu trả lời", "Answer"))
            .flex()
            .flex_col()
            .gap_2()
            .child(
                div()
                    .text_size(rems(0.87))
                    .text_color(cx.theme().muted_foreground)
                    .child(m.model.clone().unwrap_or_else(|| "Gearo".into())),
            )
            .children(dropped.map(|d| note(("dropped", id), d, cx)))
            .children(waiting.map(|w| LiveRegion::new(("waiting", id), w).text_color(cx.theme().muted_foreground)))
            .when(!m.content.is_empty(), |d| d.child(div().w_full().line_height(rems(1.6)).child(text)))
            .children(ended.map(|e| note(("ended", id), e, cx)))
            .when(!live, |d| {
                d.child(
                    div()
                        .flex()
                        .items_center()
                        .gap_1()
                        .child(copy_button(("copy", id), m.content.clone(), lang))
                        .when(again, |d| {
                            d.child(
                                icon_button(
                                    ("again", id),
                                    IconName::RefreshCw,
                                    lang.pick("Trả lời lại", "Answer again"),
                                )
                                .on_click(move |_, _, cx| {
                                    if let Some(c) = conversation.clone() {
                                        store.update(cx, |s, cx| s.send(Command::Regenerate(c), cx));
                                    }
                                }),
                            )
                        })
                        .children(facts.map(|f| note(("facts", id), f, cx).ml_2())),
                )
            })
    }

    fn header(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let vm = &self.store.read(cx).vm;
        let lang = vm.lang();
        let title: SharedString =
            vm.title().map_or_else(|| lang.pick("Cuộc trò chuyện mới", "New chat").into(), |t| t.to_string().into());
        let active = vm.active_model().map(|m| m.id.clone());
        let label: SharedString = vm
            .active_model()
            .map_or_else(|| lang.pick("Chọn model", "Choose a model").into(), |m| m.name.clone().into());
        let models: Vec<(String, String)> = vm.models.iter().map(|m| (m.id.clone(), m.name.clone())).collect();
        let busy = vm.status.generating.is_some();
        let store = self.store.clone();
        div()
            .flex_none()
            .h(rems(3.4))
            .px_6()
            .flex()
            .items_center()
            .justify_between()
            .gap_4()
            .border_b_1()
            .border_color(cx.theme().border)
            .child(div().flex_1().min_w_0().truncate().font_weight(FontWeight::SEMIBOLD).child(title))
            .child(
                secondary("model", label)
                    .disabled(busy)
                    .accessibility_label(lang.pick("Model đang dùng", "Active model"))
                    .dropdown_menu(move |mut menu, _, _| {
                        for (id, name) in &models {
                            let (store, id) = (store.clone(), id.clone());
                            menu = menu.item(
                                PopupMenuItem::new(name.clone()).checked(active.as_ref() == Some(&id)).on_click(
                                    move |_, _, cx| {
                                        store.update(cx, |s, cx| s.send(Command::SelectModel(id.clone()), cx));
                                    },
                                ),
                            );
                        }
                        let store = store.clone();
                        menu.item(PopupMenuItem::separator()).item(
                            PopupMenuItem::new(lang.pick("Tải hoặc quản lý model", "Get or manage models"))
                                .on_click(move |_, _, cx| store.update(cx, |s, cx| s.go(Page::Models, cx))),
                        )
                    }),
            )
    }

    fn composer(&self, lang: Lang, cx: &mut Context<Self>) -> impl IntoElement {
        let vm = &self.store.read(cx).vm;
        let (writing, can_send) = (vm.writing(), vm.can_send());
        let elsewhere = vm.status.generating.is_some() && !writing;
        let store = self.store.clone();
        let hint = if elsewhere {
            lang.pick(
                "Đang trả lời ở cuộc trò chuyện khác, đợi xong rồi gửi.",
                "Another chat is being answered. Send when it is done.",
            )
        } else {
            lang.pick("Enter để gửi, Shift+Enter để xuống dòng.", "Enter to send, Shift+Enter for a new line.")
        };
        div().flex_none().px_6().pb_4().pt_2().flex().justify_center().child(
            div()
                .w_full()
                .max_w(rems(50.))
                .flex()
                .flex_col()
                .gap_2()
                .when(self.editing.is_some(), |d| {
                    d.child(
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .child(note(
                                "editing",
                                lang.pick(
                                    "Đang sửa tin đã gửi. Các tin sau nó sẽ được thay bằng câu trả lời mới.",
                                    "Editing a sent message. Everything after it is replaced by the new answer.",
                                ),
                                cx,
                            ))
                            .child(
                                quiet("cancel-edit", lang.pick("Bỏ sửa", "Cancel edit"))
                                    .on_click(cx.listener(|this, _, window, cx| this.cancel_edit(window, cx))),
                            ),
                    )
                })
                .child(Textarea::new(&self.composer).aria_label(lang.pick("Tin nhắn", "Message")))
                .child(div().flex().items_center().justify_between().gap_4().child(note("hint", hint, cx)).child(
                    if writing {
                        secondary("stop", lang.pick("Dừng", "Stop"))
                            .on_click(move |_, _, cx| store.read(cx).stop())
                            .into_any_element()
                    } else {
                        primary("send", lang.pick("Gửi", "Send"))
                            .disabled(!can_send)
                            .on_click(cx.listener(|this, _, window, cx| this.submit(window, cx)))
                            .into_any_element()
                    },
                )),
        )
    }

    fn welcome(&self, lang: Lang, cx: &mut Context<Self>) -> impl IntoElement {
        let starters = lang.pick(
            [
                "Viết email xin dời lịch họp sang thứ Năm, giọng lịch sự.",
                "Tóm tắt đoạn văn sau thành ba ý chính:\n",
                "Lập danh sách việc cần chuẩn bị cho buổi họp khách hàng.",
            ],
            [
                "Write a polite email asking to move a meeting to Thursday.",
                "Summarise the following text in three points:\n",
                "List what to prepare for a client meeting.",
            ],
        );
        div().size_full().px_6().flex().flex_col().items_center().justify_center().child(
            div()
                .w_full()
                .max_w(rems(36.))
                .flex()
                .flex_col()
                .gap_3()
                .child(heading("welcome", lang.pick("Bạn đang cần làm gì?", "What are you working on?")))
                .child(note(
                    "welcome-note",
                    lang.pick(
                        "Model chạy trên máy này. Nội dung trò chuyện không rời khỏi máy.",
                        "The model runs on this computer. Your chats do not leave it.",
                    ),
                    cx,
                ))
                .children(starters.into_iter().enumerate().map(|(i, text)| {
                    secondary(("starter", i), text.trim()).justify_start().w_full().on_click(cx.listener(
                        move |this, _, window, cx| {
                            this.composer.update(cx, |c, cx| {
                                c.set_value(text, window, cx);
                                c.focus(window, cx);
                            });
                        },
                    ))
                })),
        )
    }
}

fn copy_button(id: (&'static str, u64), text: String, lang: Lang) -> impl IntoElement {
    icon_button(id, IconName::Copy, lang.pick("Sao chép", "Copy"))
        .on_click(move |_, _, cx| cx.write_to_clipboard(ClipboardItem::new_string(text.clone())))
}

impl Render for Chat {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let vm = &self.store.read(cx).vm;
        let (lang, ready, loaded, empty) = (vm.lang(), vm.ready(), vm.library_loaded, vm.messages.is_empty());
        if self.lang != Some(lang) {
            self.lang = Some(lang);
            let text =
                lang.pick("Nhập câu hỏi hoặc dán nội dung cần xử lý", "Type a question or paste text to work on");
            self.composer.update(cx, |c, cx| c.set_placeholder(text, window, cx));
        }
        let store = self.store.clone();
        div()
            .size_full()
            .flex()
            .flex_col()
            .child(self.header(cx))
            .child(div().relative().flex_1().min_h_0().map(|d| {
                if !loaded {
                    d
                } else if !empty {
                    let rows = cx.processor(Self::row);
                    d.child(list(self.list.clone(), rows).size_full()).vertical_scrollbar(&self.list)
                } else if ready {
                    d.child(self.welcome(lang, cx))
                } else {
                    d.child(models::setup(&store, cx))
                }
            }))
            .when(ready || !empty, |d| d.child(self.composer(lang, cx)))
    }
}
