//! Mô phỏng hai cách bộ gõ tiếng Việt đưa chữ vào ứng dụng, qua đúng giao thức của GPUI:
//!
//! - "đánh dấu" (marked text): bộ gõ có sẵn của macOS, fcitx5, ibus, TSF trên Windows.
//! - "xóa lùi rồi gõ lại": OpenKey, EVKey, Unikey.
//!
//! Đây KHÔNG thay cho việc gõ thật bằng bộ gõ của hệ điều hành.

use gpui_kit::base::Root;
use gpui_kit::component::input::{InputEvent, Textarea, TextareaState};
use gpui_kit::prelude::*;
use gpui_kit::test::TestWindowExt;
use gpui_kit::{App, Bounds, Context, ElementInputHandler, Entity, InputHandler, Subscription, TestAppContext, Window, WindowHandle, div, px, size};

/// Chữ trên màn hình sau từng phím. Telex và VNI khác phím nhưng cho cùng chuỗi trạng thái.
const WORDS: &[&[&str]] = &[
    // tieengs / tie6ng1
    &["t", "ti", "tie", "tiê", "tiên", "tiêng", "tiếng"],
    // vieetj / vie6t5
    &["v", "vi", "vie", "viê", "viêt", "việt"],
    // nguwowif / ngu7o7i2
    &["n", "ng", "ngu", "ngư", "ngưo", "ngươ", "ngươi", "người"],
    // dduwowngf / d9u7o7ng2
    &["d", "đ", "đu", "đư", "đưo", "đươ", "đươn", "đương", "đường"],
    // hoaf rồi đổi dấu bằng s: hoafs / hoa21
    &["h", "ho", "hoa", "hoà", "hoá"],
    // gõ trùng để bỏ dấu: ass / a11
    &["a", "á", "as"],
];
const SENTENCE: &str = "tiếng việt người đường hoá as ";

struct View {
    input: Entity<TextareaState>,
    sent: Vec<String>,
    _s: Subscription,
}

impl Render for View {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div().size_full().child(Textarea::new(&self.input).h_24())
    }
}

fn open(cx: &mut TestAppContext) -> (WindowHandle<Root>, Entity<View>) {
    cx.update(gpui_kit::init);
    let mut out = None;
    let window = cx.open_window(size(px(480.), px(320.)), |window, cx| {
        let view = cx.new(|cx| {
            let input = cx.new(|cx| TextareaState::new(window, cx).submit_on_enter(true));
            input.update(cx, |i, cx| i.focus(window, cx));
            let s = cx.subscribe(&input, |v: &mut View, i, e, cx| {
                if matches!(e, InputEvent::PressEnter { shift: false, .. }) && !i.read(cx).is_composing() {
                    v.sent.push(i.read(cx).value().to_string());
                }
            });
            View { input, sent: vec![], _s: s }
        });
        out = Some(view.clone());
        Root::new(view, window, cx)
    });
    cx.run_until_parked();
    (window, out.unwrap())
}

type Typist = fn(&[&str], &Entity<TextareaState>, &mut Window, &mut App);

fn marked(states: &[&str], input: &Entity<TextareaState>, window: &mut Window, cx: &mut App) {
    let mut h = ElementInputHandler::new(Bounds::default(), input.clone());
    for s in states {
        let end = s.encode_utf16().count();
        h.replace_and_mark_text_in_range(None, s, Some(end..end), window, cx);
    }
    h.replace_text_in_range(None, states.last().unwrap(), window, cx);
}

fn backspacing(states: &[&str], input: &Entity<TextareaState>, window: &mut Window, cx: &mut App) {
    let mut h = ElementInputHandler::new(Bounds::default(), input.clone());
    let mut shown: Vec<char> = vec![];
    for s in states {
        let next: Vec<char> = s.chars().collect();
        let keep = shown.iter().zip(&next).take_while(|(a, b)| a == b).count();
        for _ in keep..shown.len() {
            window.press("backspace", cx);
        }
        let tail: String = next[keep..].iter().collect();
        if !tail.is_empty() {
            h.replace_text_in_range(None, &tail, window, cx);
        }
        shown = next;
    }
}

const STYLES: [(&str, Typist); 2] = [("đánh dấu", marked), ("xóa lùi", backspacing)];

fn run(cx: &mut TestAppContext, f: impl Fn(&str, Typist, &Entity<View>, &mut Window, &mut App)) {
    let (window, view) = open(cx);
    for (name, typist) in STYLES {
        cx.update_window(window.into(), |_, window, cx| {
            window.render_frame(cx);
            let input = view.read(cx).input.clone();
            input.update(cx, |i, cx| i.set_value("", window, cx));
            view.update(cx, |v, _| v.sent.clear());
            f(name, typist, &view, window, cx);
        })
        .unwrap();
    }
}

fn value(v: &Entity<View>, cx: &App) -> String {
    v.read(cx).input.read(cx).value().to_string()
}

fn secondary(key: &str) -> String {
    format!("{}-{key}", if cfg!(target_os = "macos") { "cmd" } else { "ctrl" })
}

#[gpui_kit::test]
fn fast_typing_keeps_every_character(cx: &mut TestAppContext) {
    run(cx, |name, typist, view, window, cx| {
        let input = view.read(cx).input.clone();
        for _ in 0..50 {
            for w in WORDS {
                typist(w, &input, window, cx);
                window.input(" ", cx);
            }
        }
        assert_eq!(value(view, cx), SENTENCE.repeat(50), "{name}");
    });
}

#[gpui_kit::test]
fn editing_in_the_middle_of_a_word(cx: &mut TestAppContext) {
    run(cx, |name, typist, view, window, cx| {
        let input = view.read(cx).input.clone();
        typist(&["n", "ng", "ngi"], &input, window, cx);
        window.press("left", cx);
        typist(&["u", "ư", "ưo", "ươ", "ườ"], &input, window, cx);
        assert_eq!(value(view, cx), "người", "{name}");
    });
}

#[gpui_kit::test]
fn backspace_removes_one_vietnamese_letter(cx: &mut TestAppContext) {
    run(cx, |name, typist, view, window, cx| {
        let input = view.read(cx).input.clone();
        typist(WORDS[0], &input, window, cx);
        for expected in ["tiến", "tiế", "ti"] {
            window.press("backspace", cx);
            assert_eq!(value(view, cx), expected, "{name}");
        }
    });
}

#[gpui_kit::test]
fn typing_over_a_selection_replaces_it_once(cx: &mut TestAppContext) {
    run(cx, |name, typist, view, window, cx| {
        let input = view.read(cx).input.clone();
        window.input("chữ cũ", cx);
        window.press(&secondary("a"), cx);
        typist(WORDS[3], &input, window, cx);
        assert_eq!(value(view, cx), "đường", "{name}");
    });
}

#[gpui_kit::test]
fn undo_and_redo_never_leave_broken_text(cx: &mut TestAppContext) {
    run(cx, |name, typist, view, window, cx| {
        let input = view.read(cx).input.clone();
        for w in &WORDS[..3] {
            typist(w, &input, window, cx);
            window.input(" ", cx);
        }
        let full = value(view, cx);
        let mut steps = 0;
        while !value(view, cx).is_empty() {
            let before = value(view, cx);
            window.press(&secondary("z"), cx);
            assert_ne!(value(view, cx), before, "{name}: hoàn tác bị kẹt");
            steps += 1;
        }
        for _ in 0..steps {
            window.press(if cfg!(target_os = "macos") { "cmd-shift-z" } else { "ctrl-y" }, cx);
        }
        assert_eq!(value(view, cx), full, "{name}");
    });
}

#[gpui_kit::test]
fn enter_while_composing_does_not_send_half_a_word(cx: &mut TestAppContext) {
    let (window, view) = open(cx);
    cx.update_window(window.into(), |_, window, cx| {
        window.render_frame(cx);
        let input = view.read(cx).input.clone();
        let mut h = ElementInputHandler::new(Bounds::default(), input.clone());
        h.replace_and_mark_text_in_range(None, "việ", Some(3..3), window, cx);
        assert!(input.read(cx).is_composing());
        window.press("enter", cx);
    })
    .unwrap();
    cx.run_until_parked();
    cx.update(|cx| assert!(view.read(cx).sent.is_empty(), "đã gửi khi đang soạn: {:?}", view.read(cx).sent));
    // Chốt từ xong thì Enter mới gửi, và gửi đúng một lần.
    cx.update_window(window.into(), |_, window, cx| {
        let input = view.read(cx).input.clone();
        input.update(cx, |i, cx| i.set_value("", window, cx));
        marked(WORDS[1], &input, window, cx);
        window.press("enter", cx);
    })
    .unwrap();
    cx.run_until_parked();
    cx.update(|cx| assert_eq!(view.read(cx).sent, ["việt"]));
}

#[gpui_kit::test]
fn copy_and_paste_keep_vietnamese(cx: &mut TestAppContext) {
    run(cx, |name, typist, view, window, cx| {
        let input = view.read(cx).input.clone();
        typist(WORDS[2], &input, window, cx);
        window.press(&secondary("a"), cx);
        window.press(&secondary("c"), cx);
        window.press("right", cx);
        window.press(&secondary("v"), cx);
        assert_eq!(value(view, cx), "ngườingười", "{name}");
    });
}
