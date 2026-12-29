//! Kiểm thử giao diện không cần màn hình: dịch vụ và SQLite thật, cửa sổ giả của GPUI, không có engine.

use gfw_core::{Lang, Paths, Settings};
use gfw_desktop::vm::Page;
use gfw_desktop::{design, shell};
use gfw_storage::{Role, Status, Storage};
use gpui_kit::base::Root;
use gpui_kit::prelude::*;
use gpui_kit::{Entity, TestAppContext, WindowHandle, px, size};
use std::time::{Duration, Instant};

struct App {
    _dir: tempfile::TempDir,
    window: WindowHandle<Root>,
    store: Entity<shell::Store>,
}

fn open(cx: &mut TestAppContext, seed: impl FnOnce(&Storage)) -> App {
    cx.executor().allow_parking();
    let dir = tempfile::tempdir().unwrap();
    let paths = Paths::new(dir.path());
    paths.create().unwrap();
    {
        let storage = Storage::open(&paths.db()).unwrap();
        seed(&storage);
    }
    let store = cx.update(|cx| {
        gpui_kit::init(cx);
        design::install(cx);
        shell::bind_keys(cx);
        shell::Store::start(paths, cx)
    });
    let s = store.clone();
    let window = cx.open_window(size(px(1200.), px(800.)), |window, cx| {
        let shell = cx.new(|cx| shell::Shell::new(s, window, cx));
        Root::new(shell, window, cx)
    });
    let app = App { _dir: dir, window, store };
    app.wait(cx, "mở dữ liệu", |s| s.vm.library_loaded);
    app
}

impl App {
    fn wait(&self, cx: &mut TestAppContext, what: &str, done: impl Fn(&shell::Store) -> bool) {
        let start = Instant::now();
        loop {
            cx.run_until_parked();
            if self.store.read_with(cx, |s, _| done(s)) {
                return;
            }
            assert!(start.elapsed() < Duration::from_secs(10), "quá hạn: {what}");
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    fn keys(&self, cx: &mut TestAppContext, keys: &str) {
        cx.simulate_keystrokes(self.window.into(), keys);
        cx.run_until_parked();
    }
}

fn conversation(s: &Storage, title: &str, messages: usize) -> String {
    let id = s.create_conversation("default", title).unwrap();
    for i in 0..messages {
        let (role, text) = if i % 2 == 0 {
            (Role::User, format!("Câu hỏi {i}"))
        } else {
            (Role::Assistant, format!("**Trả lời {i}**\n\n| A | B |\n|--|--|\n| 1 | 2 |\n\n```rust\nfn x() {{}}\n```"))
        };
        s.add_message(&id, role, &text, Status::Done, Some("Dữ liệu test")).unwrap();
    }
    id
}

#[gpui_kit::test]
fn every_page_draws_in_both_languages_and_all_sizes(cx: &mut TestAppContext) {
    for lang in [Lang::Vi, Lang::En] {
        for ui_scale in [100, 200] {
            let app = open(cx, |s| {
                conversation(s, "Thử", 4);
                s.save_settings(&Settings { lang, ui_scale, ..Settings::default() }).unwrap();
            });
            for page in [Page::Models, Page::Settings, Page::Chat] {
                app.store.update(cx, |s, cx| s.go(page, cx));
                cx.run_until_parked();
            }
            app.store.update(cx, |s, _| s.shutdown());
        }
    }
}

#[gpui_kit::test]
fn opens_history_and_keyboard_shortcuts_work(cx: &mut TestAppContext) {
    let mut id = String::new();
    let app = open(cx, |s| id = conversation(s, "Báo cáo tháng", 400));
    let want = Some(id);
    app.store.update(cx, |s, cx| s.open_conversation(want.clone(), cx));
    app.wait(cx, "nạp tin", |s| s.vm.messages.len() == 400);
    assert_eq!(app.store.read_with(cx, |s, _| s.vm.title().map(String::from)).as_deref(), Some("Báo cáo tháng"));

    app.keys(cx, gfw_desktop::key!(","));
    app.store.read_with(cx, |s, _| assert_eq!(s.vm.page, Page::Settings));
    app.keys(cx, gfw_desktop::key!("2"));
    app.store.read_with(cx, |s, _| assert_eq!(s.vm.page, Page::Models));
    app.keys(cx, gfw_desktop::key!("="));
    app.wait(cx, "phóng to", |s| s.vm.settings.as_ref().is_some_and(|c| c.ui_scale == 125));
    app.keys(cx, gfw_desktop::key!("n"));
    app.wait(cx, "cuộc trò chuyện mới", |s| s.vm.page == Page::Chat && s.vm.open.is_none());
}

/// Chưa có model thì không có ô nhập, và Enter không được tạo cuộc trò chuyện rỗng.
#[gpui_kit::test]
fn cannot_send_without_a_model(cx: &mut TestAppContext) {
    let app = open(cx, |_| {});
    app.keys(cx, "x i n enter");
    std::thread::sleep(Duration::from_millis(100));
    cx.run_until_parked();
    app.store.read_with(cx, |s, _| assert!(s.vm.conversations.is_empty() && !s.vm.sending && !s.vm.can_send()));
}

#[gpui_kit::test]
fn second_window_on_the_same_data_reports_the_problem(cx: &mut TestAppContext) {
    let app = open(cx, |_| {});
    let paths = Paths::new(app._dir.path());
    let second = cx.update(|cx| shell::Store::start(paths, cx));
    let start = Instant::now();
    while second.read_with(cx, |s, _| s.vm.fatal.is_none()) {
        assert!(start.elapsed() < Duration::from_secs(5));
        cx.run_until_parked();
        std::thread::sleep(Duration::from_millis(5));
    }
}
