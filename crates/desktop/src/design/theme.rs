use gfw_core::ThemeChoice;
use gpui_kit::component::{ActiveTheme as _, Theme, ThemeColor, ThemeMode};
use gpui_kit::{App, Hsla, WindowAppearance, px, rgb};
use std::borrow::Cow;

const FONT: &str = "Be Vietnam Pro";
/// Đỏ MYGEAR; chữ trắng trên nền này đạt tương phản 5,3:1.
const RED: u32 = 0xD02915;

pub(super) fn red() -> Hsla {
    rgb(RED).into()
}

pub fn install(cx: &mut App) {
    let fonts = vec![
        Cow::Borrowed(include_bytes!("../../assets/fonts/BeVietnamPro-Regular.ttf").as_slice()),
        Cow::Borrowed(include_bytes!("../../assets/fonts/BeVietnamPro-SemiBold.ttf").as_slice()),
    ];
    if let Err(e) = cx.text_system().add_fonts(fonts) {
        eprintln!("font: {e}");
    }
    apply(ThemeChoice::Dark, 100, cx);
}

pub fn apply(choice: ThemeChoice, scale: u32, cx: &mut App) {
    let dark = match choice {
        ThemeChoice::Dark => true,
        ThemeChoice::Light => false,
        ThemeChoice::System => {
            matches!(cx.window_appearance(), WindowAppearance::Dark | WindowAppearance::VibrantDark)
        }
    };
    if cx.theme().mode.is_dark() != dark {
        Theme::change(if dark { ThemeMode::Dark } else { ThemeMode::Light }, None, cx);
    }
    let scale = scale.clamp(100, 200) as f32 / 100.;
    Theme::update(cx, |t| {
        t.font_family = FONT.into();
        t.font_size = px(15. * scale);
        t.mono_font_size = px(13. * scale);
        t.radius = px(0.);
        t.radius_lg = px(0.);
        t.shadow = false;
        paint(&mut t.colors, dark);
    });
}

fn paint(c: &mut ThemeColor, dark: bool) {
    let h = |hex: u32| -> Hsla { rgb(hex).into() };
    let p = |d: u32, l: u32| h(if dark { d } else { l });
    let red = red();
    let white = h(0xFFFFFF);

    c.background = p(0x0B0B0C, 0xFFFFFF);
    c.foreground = p(0xF2F2F3, 0x141416);
    c.muted = p(0x151517, 0xF4F4F5);
    c.muted_foreground = p(0xA3A3AB, 0x5B5B63);
    c.border = p(0x2A2A2E, 0xDCDCE0);
    c.input = p(0x3A3A40, 0xB9B9C0);
    c.secondary = p(0x1C1C1F, 0xEFEFF1);
    c.secondary_hover = p(0x27272B, 0xE4E4E7);
    c.secondary_active = p(0x323237, 0xD8D8DC);
    c.secondary_foreground = c.foreground;
    c.accent = p(0x232326, 0xE9E9EC);
    c.accent_foreground = c.foreground;
    c.popover = p(0x151517, 0xFFFFFF);
    c.popover_foreground = c.foreground;
    c.sidebar = p(0x111113, 0xF6F6F7);
    c.primary = red;
    c.primary_hover = h(0xB62210);
    c.primary_active = h(0x9A1C0C);
    c.primary_foreground = white;
    (c.button_primary, c.button_primary_foreground) = (red, white);
    (c.button_primary_hover, c.button_primary_active) = (c.primary_hover, c.primary_active);
    (c.button_danger, c.button_danger_foreground) = (red, white);
    (c.button_danger_hover, c.button_danger_active) = (c.primary_hover, c.primary_active);
    (c.table_head, c.table_head_foreground) = (c.secondary, c.foreground);
    c.ring = p(0xFF6A55, RED);
    c.caret = p(0xFF6A55, RED);
    c.link = p(0xFF8573, 0xB62210);
    c.danger = p(0xFF6A55, 0xB62210);
    c.danger_foreground = p(0x141416, 0xFFFFFF);
    c.progress_bar = red;
    c.selection = red.opacity(if dark { 0.45 } else { 0.25 });
}
