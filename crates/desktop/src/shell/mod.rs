//! Khung ứng dụng: cửa sổ, thanh bên, phím tắt, thông báo lỗi.

mod store;

pub use store::{Store, dispatch};

use crate::design::{self, *};
use crate::features::chat::Chat;
use crate::features::models::Models;
use crate::features::settings::Preferences;
use crate::vm::{Change, Page};
use gfw_core::{Lang, ram};
use gfw_service::bus::{Command, Setting};
use gpui_kit::prelude::*;
use gpui_kit::{
    AnyElement, App, Context, Entity, FocusHandle, FontWeight, KeyBinding, Menu, MenuItem, OsAction, Role,
    SharedString, Subscription, UniformListScrollHandle, Window, actions, div, rems, uniform_list,
};

actions!(gearo, [Quit, NewChat, OpenChat, OpenModels, OpenSettings, StopAnswer, ZoomIn, ZoomOut, ZoomReset]);

const CONTEXT: &str = "Gearo";

/// Phím tắt với phím chính của từng hệ điều hành. GPUI đòi chuỗi `'static` nên ghép lúc biên dịch.
#[cfg(target_os = "macos")]
#[macro_export]
macro_rules! key {
    ($k:literal) => {
        concat!("cmd-", $k)
    };
}
#[cfg(not(target_os = "macos"))]
#[macro_export]
macro_rules! key {
    ($k:literal) => {
        concat!("ctrl-", $k)
    };
}

pub fn bind_keys(cx: &mut App) {
    cx.bind_keys([
        KeyBinding::new(key!("q"), Quit, None),
        KeyBinding::new(key!("n"), NewChat, Some(CONTEXT)),
        KeyBinding::new(key!("1"), OpenChat, Some(CONTEXT)),
        KeyBinding::new(key!("2"), OpenModels, Some(CONTEXT)),
        KeyBinding::new(key!(","), OpenSettings, Some(CONTEXT)),
        KeyBinding::new(key!("."), StopAnswer, Some(CONTEXT)),
        KeyBinding::new(key!("="), ZoomIn, Some(CONTEXT)),
        KeyBinding::new(key!("-"), ZoomOut, Some(CONTEXT)),
        KeyBinding::new(key!("0"), ZoomReset, Some(CONTEXT)),
    ]);
    cx.on_action(|_: &Quit, cx| cx.quit());
}

fn menus(lang: Lang, cx: &App) {
    use design::edit::{Copy, Cut, Paste, Redo, SelectAll, Undo};
    cx.set_menus([
        Menu::new("Gearo for Work").items([
            MenuItem::action(lang.pick("Cài đặt…", "Settings…"), OpenSettings),
            MenuItem::separator(),
            MenuItem::action(lang.pick("Thoát Gearo for Work", "Quit Gearo for Work"), Quit),
        ]),
        Menu::new(lang.pick("Trò chuyện", "Chat")).items([
            MenuItem::action(lang.pick("Cuộc trò chuyện mới", "New chat"), NewChat),
            MenuItem::action(lang.pick("Dừng trả lời", "Stop answering"), StopAnswer),
        ]),
        Menu::new(lang.pick("Sửa", "Edit")).items([
            MenuItem::os_action(lang.pick("Hoàn tác", "Undo"), Undo, OsAction::Undo),
            MenuItem::os_action(lang.pick("Làm lại", "Redo"), Redo, OsAction::Redo),
            MenuItem::separator(),
            MenuItem::os_action(lang.pick("Cắt", "Cut"), Cut, OsAction::Cut),
            MenuItem::os_action(lang.pick("Sao chép", "Copy"), Copy, OsAction::Copy),
            MenuItem::os_action(lang.pick("Dán", "Paste"), Paste, OsAction::Paste),
            MenuItem::os_action(lang.pick("Chọn tất cả", "Select all"), SelectAll, OsAction::SelectAll),
        ]),
        Menu::new(lang.pick("Hiển thị", "View")).items([
            MenuItem::action(lang.pick("Phóng to", "Zoom in"), ZoomIn),
            MenuItem::action(lang.pick("Thu nhỏ", "Zoom out"), ZoomOut),
            MenuItem::action(lang.pick("Cỡ chuẩn", "Actual size"), ZoomReset),
        ]),
    ]);
}

pub struct Shell {
    store: Entity<Store>,
    chat: Entity<Chat>,
    models: Entity<Models>,
    settings: Entity<Preferences>,
    history: UniformListScrollHandle,
    focus: FocusHandle,
    lang: Option<Lang>,
    _subscriptions: Vec<Subscription>,
}

impl Shell {
    pub fn new(store: Entity<Store>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let subscriptions = vec![
            cx.observe(&store, |_, _, cx| cx.notify()),
            cx.subscribe(&store, |_, store, change, cx| {
                if *change == Change::Appearance {
                    appearance(&store, cx);
                }
            }),
            cx.observe_window_appearance(window, |this, _, cx| appearance(&this.store, cx)),
        ];
        Self {
            chat: cx.new(|cx| Chat::new(store.clone(), window, cx)),
            models: cx.new(|cx| Models::new(store.clone(), cx)),
            settings: cx.new(|cx| Preferences::new(store.clone(), cx)),
            history: UniformListScrollHandle::new(),
            focus: cx.focus_handle(),
            lang: None,
            store,
            _subscriptions: subscriptions,
        }
    }

    fn new_chat(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.store.update(cx, |s, cx| s.open_conversation(None, cx));
        self.chat.update(cx, |c, cx| c.focus(window, cx));
    }

    fn go(&mut self, page: Page, window: &mut Window, cx: &mut Context<Self>) {
        self.store.update(cx, |s, cx| s.go(page, cx));
        if page == Page::Chat {
            self.chat.update(cx, |c, cx| c.focus(window, cx));
        } else {
            self.focus.focus(window, cx);
        }
    }

    fn zoom(&mut self, step: i32, cx: &mut Context<Self>) {
        const STEPS: [u32; 5] = [100, 125, 150, 175, 200];
        let now = self.store.read(cx).vm.settings.as_ref().map_or(100, |s| s.ui_scale);
        let at = STEPS.iter().position(|s| *s >= now).unwrap_or(0) as i32;
        let next = if step == 0 { 100 } else { STEPS[(at + step).clamp(0, 4) as usize] };
        self.store.update(cx, |s, cx| s.send(Command::Change(Setting::UiScale(next)), cx));
    }

    fn sidebar(&self, lang: Lang, cx: &mut Context<Self>) -> impl IntoElement {
        let vm = &self.store.read(cx).vm;
        let (page, count) = (vm.page, vm.conversations.len());
        let nav = |id: &'static str, label: &'static str, target: Page, cx: &mut Context<Self>| {
            nav_row(id.into(), label.into(), page == target, cx)
                .on_click(cx.listener(move |this, _, window, cx| this.go(target, window, cx)))
        };
        let rows = cx.processor(move |this: &mut Self, range: std::ops::Range<usize>, _, cx| {
            range.filter_map(|i| this.conversation(i, lang, cx)).collect::<Vec<_>>()
        });
        div()
            .flex_none()
            .w(rems(17.))
            .h_full()
            .flex()
            .flex_col()
            .bg(cx.theme().sidebar)
            .border_r_1()
            .border_color(cx.theme().border)
            .child(
                div()
                    .px_4()
                    .pt_4()
                    .pb_3()
                    .flex()
                    .items_baseline()
                    .gap_2()
                    .child(div().text_size(rems(1.2)).font_weight(FontWeight::SEMIBOLD).child("Gearo"))
                    .child(div().text_color(cx.theme().muted_foreground).child("for Work")),
            )
            .child(
                div().px_3().pb_3().child(
                    primary("new-chat", lang.pick("Cuộc trò chuyện mới", "New chat"))
                        .w_full()
                        .on_click(cx.listener(|this, _, window, cx| this.new_chat(window, cx))),
                ),
            )
            .child(
                div()
                    .relative()
                    .flex_1()
                    .min_h_0()
                    .child(uniform_list("conversations", count, rows).track_scroll(&self.history).size_full())
                    .vertical_scrollbar(&self.history),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .py_2()
                    .border_t_1()
                    .border_color(cx.theme().border)
                    .child(nav("nav-models", "Models", Page::Models, cx))
                    .child(nav("nav-settings", lang.pick("Cài đặt", "Settings"), Page::Settings, cx)),
            )
            .child(self.status(lang, cx))
    }

    fn conversation(&self, i: usize, lang: Lang, cx: &mut Context<Self>) -> Option<AnyElement> {
        let vm = &self.store.read(cx).vm;
        let c = vm.conversations.get(i)?;
        let selected = vm.page == Page::Chat && vm.open.as_ref() == Some(&c.id);
        let (id, title) = (c.id.clone(), c.title.clone());
        let (open, remove) = (id.clone(), id.clone());
        Some(
            div()
                .w(rems(17.))
                .pr_2()
                .flex()
                .items_center()
                .when(selected, |d| d.bg(cx.theme().accent))
                .child(
                    nav_row(format!("chat-{id}").into(), title.clone().into(), selected, cx)
                        .flex_1()
                        .min_w_0()
                        .on_click(cx.listener(move |this, _, window, cx| {
                            this.store.update(cx, |s, cx| s.open_conversation(Some(open.clone()), cx));
                            this.chat.update(cx, |c, cx| c.focus(window, cx));
                        })),
                )
                .child(
                    icon_button(
                        SharedString::from(format!("delete-{id}")),
                        trash(),
                        format!("{} {title}", lang.pick("Xóa", "Delete")),
                    )
                    .on_click(cx.listener(move |this, _, window, cx| {
                        let (store, id) = (this.store.clone(), remove.clone());
                        confirm(
                            Confirm {
                                title: lang.pick("Xóa cuộc trò chuyện này?", "Delete this chat?").into(),
                                body: lang
                                    .pick(
                                        format!("“{title}” sẽ bị xóa hẳn khỏi máy."),
                                        format!("“{title}” will be permanently deleted."),
                                    )
                                    .into(),
                                ok: lang.pick("Xóa cuộc trò chuyện", "Delete chat").into(),
                                cancel: lang.pick("Giữ lại", "Keep").into(),
                                danger: true,
                            },
                            window,
                            cx,
                            move |_, cx| {
                                store.update(cx, |s, cx| s.send(Command::DeleteConversation(id.clone()), cx));
                            },
                        );
                    })),
                )
                .into_any_element(),
        )
    }

    fn status(&self, lang: Lang, cx: &App) -> impl IntoElement {
        let vm = &self.store.read(cx).vm;
        let locked = vm.settings.as_ref().is_some_and(|s| s.offline_lock);
        let place = if locked {
            lang.pick("Chạy trên máy, đã khóa mạng", "On this computer, network locked")
        } else {
            lang.pick("Chạy trên máy", "On this computer")
        };
        let ram = (vm.status.memory_total > 0)
            .then(|| format!("RAM {} / {}", ram(vm.status.memory_used), ram(vm.status.memory_total)));
        div()
            .px_4()
            .py_3()
            .border_t_1()
            .border_color(cx.theme().border)
            .child(note("place", place, cx))
            .children(ram.map(|r| note("ram", r, cx)))
    }

    fn error(&self, lang: Lang, cx: &App) -> Option<impl IntoElement> {
        let e = self.store.read(cx).vm.error.as_ref()?;
        let store = self.store.clone();
        Some(
            div()
                .flex_none()
                .px_6()
                .py_3()
                .flex()
                .items_center()
                .gap_4()
                .bg(cx.theme().secondary)
                .border_b_1()
                .border_color(cx.theme().danger)
                .child(LiveRegion::new("error", e.message(lang)).assertive().flex_1().min_w_0())
                .child(
                    quiet("dismiss", lang.pick("Đóng", "Dismiss"))
                        .on_click(move |_, _, cx| store.update(cx, |s, cx| s.dismiss_error(cx))),
                ),
        )
    }
}

fn nav_row(id: SharedString, label: SharedString, selected: bool, cx: &App) -> gpui_kit::Stateful<gpui_kit::Div> {
    let hover = cx.theme().accent;
    div()
        .id(id)
        .role(Role::Button)
        .aria_label(label.clone())
        .aria_selected(selected)
        .tab_index(0)
        .px_4()
        .py_2()
        .cursor_pointer()
        .truncate()
        .when(selected, |d| d.font_weight(FontWeight::SEMIBOLD))
        .hover(move |s| s.bg(hover))
        .focus_visible({
            let ring = cx.theme().ring;
            move |s| s.border_1().border_color(ring)
        })
        .child(label)
}

fn appearance(store: &Entity<Store>, cx: &mut App) {
    if let Some(s) = &store.read(cx).vm.settings {
        let (theme, scale) = (s.theme, s.ui_scale);
        design::apply(theme, scale, cx);
    }
}

impl Render for Shell {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let vm = &self.store.read(cx).vm;
        let (lang, page, fatal) = (vm.lang(), vm.page, vm.fatal.clone());
        if self.lang != Some(lang) {
            self.lang = Some(lang);
            menus(lang, cx);
        }
        let root = div()
            .key_context(CONTEXT)
            .track_focus(&self.focus)
            .size_full()
            .flex()
            .bg(cx.theme().background)
            .text_color(cx.theme().foreground);
        if let Some(e) = fatal {
            return root.items_center().justify_center().child(
                div()
                    .max_w(rems(36.))
                    .p_6()
                    .flex()
                    .flex_col()
                    .gap_4()
                    .child(heading(
                        "fatal",
                        lang.pick("Không mở được Gearo for Work", "Gearo for Work could not start"),
                    ))
                    .child(LiveRegion::new("fatal-text", e.message(lang)).assertive())
                    .child(
                        div().flex().child(primary("quit", lang.pick("Thoát", "Quit")).on_click(|_, _, cx| cx.quit())),
                    ),
            );
        }
        let content: AnyElement = match page {
            Page::Chat => self.chat.clone().into_any_element(),
            Page::Models => self.models.clone().into_any_element(),
            Page::Settings => self.settings.clone().into_any_element(),
        };
        root.on_action(cx.listener(|this, _: &NewChat, window, cx| this.new_chat(window, cx)))
            .on_action(cx.listener(|this, _: &OpenChat, window, cx| this.go(Page::Chat, window, cx)))
            .on_action(cx.listener(|this, _: &OpenModels, window, cx| this.go(Page::Models, window, cx)))
            .on_action(cx.listener(|this, _: &OpenSettings, window, cx| this.go(Page::Settings, window, cx)))
            .on_action(cx.listener(|this, _: &StopAnswer, _, cx| this.store.read(cx).stop()))
            .on_action(cx.listener(|this, _: &ZoomIn, _, cx| this.zoom(1, cx)))
            .on_action(cx.listener(|this, _: &ZoomOut, _, cx| this.zoom(-1, cx)))
            .on_action(cx.listener(|this, _: &ZoomReset, _, cx| this.zoom(0, cx)))
            .child(self.sidebar(lang, cx))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .h_full()
                    .flex()
                    .flex_col()
                    .children(self.error(lang, cx))
                    .child(div().flex_1().min_h_0().child(content)),
            )
    }
}
