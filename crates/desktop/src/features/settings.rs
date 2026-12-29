use crate::design::*;
use crate::shell::Store;
use gfw_core::{Lang, ThemeChoice};
use gfw_service::bus::{Command, Setting};
use gpui_kit::prelude::*;
use gpui_kit::{Context, Div, Entity, SharedString, Subscription, Window, div, rems, uniform_list};

pub struct Preferences {
    store: Entity<Store>,
    show_audit: bool,
    _observe: Subscription,
}

impl Preferences {
    pub fn new(store: Entity<Store>, cx: &mut Context<Self>) -> Self {
        let observe = cx.observe(&store, |_, _, cx| cx.notify());
        Self { store, show_audit: false, _observe: observe }
    }

    fn change(&self, setting: Setting, cx: &mut Context<Self>) {
        self.store.update(cx, |s, cx| s.send(Command::Change(setting), cx));
    }

    /// Nhóm nút chỉ chọn một.
    fn pick<T: Copy + PartialEq + 'static>(
        &self,
        id: &'static str,
        options: impl IntoIterator<Item = (T, SharedString)>,
        current: T,
        setting: fn(T) -> Setting,
        cx: &mut Context<Self>,
    ) -> Div {
        div().flex().flex_wrap().gap_2().children(
            options
                .into_iter()
                .enumerate()
                .map(|(i, (value, label))| {
                    choice((id, i), label, value == current)
                        .on_click(cx.listener(move |this, _, _, cx| this.change(setting(value), cx)))
                })
                .collect::<Vec<_>>(),
        )
    }

    fn audit(&self, lang: Lang, cx: &mut Context<Self>) -> impl IntoElement {
        let log = &self.store.read(cx).vm.audit;
        let rows: Vec<SharedString> = log
            .iter()
            .map(|e| {
                let at = chrono::DateTime::from_timestamp(e.at, 0)
                    .map(|t| t.with_timezone(&chrono::Local).format("%d/%m/%Y %H:%M:%S").to_string())
                    .unwrap_or_default();
                format!("{at}  {}  {}", e.action, e.detail).into()
            })
            .collect();
        let count = rows.len();
        panel(cx)
            .child(subheading("audit", lang.pick("Nhật ký hoạt động", "Activity log")))
            .child(note(
                "audit-note",
                lang.pick(
                    "Các lần tải, bật engine và đổi khóa ngoại tuyến. Nhật ký chỉ nằm trên máy này, không ghi nội dung trò chuyện.",
                    "Downloads, engine starts and offline lock changes. The log stays on this computer and never contains chat text.",
                ),
                cx,
            ))
            .child(div().flex().child(if self.show_audit {
                secondary("audit-hide", lang.pick("Ẩn nhật ký", "Hide the log")).on_click(cx.listener(|this, _, _, cx| {
                    this.show_audit = false;
                    cx.notify();
                }))
            } else {
                secondary("audit-show", lang.pick("Xem nhật ký", "Show the log")).on_click(cx.listener(|this, _, _, cx| {
                    this.show_audit = true;
                    this.store.update(cx, |s, cx| s.send(Command::LoadAudit, cx));
                    cx.notify();
                }))
            }))
            .when(self.show_audit, |d| {
                d.child(
                    uniform_list("audit-rows", count, move |range, _, cx| {
                        range.map(|i| note(("audit-row", i), rows[i].clone(), cx).truncate()).collect::<Vec<_>>()
                    })
                    .h(rems(14.)),
                )
            })
    }
}

impl Render for Preferences {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let vm = &self.store.read(cx).vm;
        let Some(s) = vm.settings.clone() else { return div() };
        let lang = s.lang;
        let data = vm.status.models_dir.parent().map(|p| p.display().to_string()).unwrap_or_default();

        let language = self.pick(
            "lang",
            [(Lang::Vi, "Tiếng Việt".into()), (Lang::En, "English".into())],
            s.lang,
            Setting::Lang,
            cx,
        );
        let theme = self.pick(
            "theme",
            [
                (ThemeChoice::Dark, lang.pick("Tối", "Dark").into()),
                (ThemeChoice::Light, lang.pick("Sáng", "Light").into()),
                (ThemeChoice::System, lang.pick("Theo hệ thống", "Match system").into()),
            ],
            s.theme,
            Setting::Theme,
            cx,
        );
        let scale = self.pick(
            "scale",
            [100, 125, 150, 200].map(|p| (p, format!("{p}%").into())),
            s.ui_scale,
            Setting::UiScale,
            cx,
        );
        let context = self.pick(
            "context",
            [4096, 8192, 16384, 32768].map(|n| (n, format!("{} token", n).into())),
            s.context_tokens,
            Setting::ContextTokens,
            cx,
        );
        let offline = Switch::new("offline")
            .checked(s.offline_lock)
            .label(lang.pick("Khóa ngoại tuyến", "Offline lock"))
            .on_change(cx.listener(|this, on: &bool, _, cx| this.change(Setting::OfflineLock(*on), cx)));
        let thinking = Switch::new("thinking")
            .checked(s.thinking)
            .label(lang.pick("Suy luận trước khi trả lời", "Think before answering"))
            .on_change(cx.listener(|this, on: &bool, _, cx| this.change(Setting::Thinking(*on), cx)));

        let block =
            |id: &'static str, title: &'static str| div().flex().flex_col().gap_2().child(subheading(id, title));
        div().size_full().overflow_hidden().child(div().size_full().overflow_y_scrollbar().child(
            div().w_full().flex().justify_center().px_6().py_6().child(
                div()
                    .w_full()
                    .max_w(rems(50.))
                    .flex()
                    .flex_col()
                    .gap_5()
                    .child(heading("settings", lang.pick("Cài đặt", "Settings")))
                    .child(
                        panel(cx)
                            .child(block("s-lang", lang.pick("Ngôn ngữ", "Language")).child(language))
                            .child(block("s-theme", lang.pick("Màu nền", "Theme")).child(theme))
                            .child(block("s-scale", lang.pick("Cỡ chữ và nút", "Text and control size")).child(scale)),
                    )
                    .child(
                        panel(cx)
                            .child(subheading("s-net", lang.pick("Mạng", "Network")))
                            .child(offline)
                            .child(note(
                                "offline-note",
                                lang.pick(
                                    "Khi bật, ứng dụng từ chối mọi kết nối ra ngoài, kể cả tải model. Trò chuyện vẫn chạy bình thường.",
                                    "When on, the app refuses every outside connection, including model downloads. Chat keeps working.",
                                ),
                                cx,
                            )),
                    )
                    .child(
                        panel(cx)
                            .child(block("s-context", lang.pick("Độ dài ngữ cảnh", "Context length")).child(context).child(note(
                                "context-note",
                                lang.pick(
                                    "Dài hơn thì nhớ được nhiều hơn nhưng tốn RAM hơn. Áp dụng từ tin nhắn sau.",
                                    "Longer remembers more but uses more memory. Applies from the next message.",
                                ),
                                cx,
                            )))
                            .child(thinking)
                            .child(note(
                                "thinking-note",
                                lang.pick("Chậm hơn. Phần suy luận không hiển thị.", "Slower. The thinking itself is not shown."),
                                cx,
                            )),
                    )
                    .child(self.audit(lang, cx))
                    .child(note("data", format!("{}: {data}", lang.pick("Dữ liệu lưu tại", "Data is stored in")), cx))
                    .child(note("version", format!("Gearo for Work {}", env!("CARGO_PKG_VERSION")), cx)),
            ),
        ))
    }
}
