use super::ActiveTheme as _;
use gpui_kit::component::button::{Button, ButtonVariant, ButtonVariants};
use gpui_kit::component::progress::Progress;
use gpui_kit::component::{Icon, Selectable as _, Sizable as _, WindowExt as _};
use gpui_kit::prelude::*;
use gpui_kit::{App, Div, ElementId, FontWeight, Role, SharedString, Stateful, Window, div, px, rems};

pub fn primary(id: impl Into<ElementId>, label: impl Into<SharedString>) -> Button {
    Button::new(id).label(label).primary()
}

pub fn secondary(id: impl Into<ElementId>, label: impl Into<SharedString>) -> Button {
    Button::new(id).label(label)
}

pub fn quiet(id: impl Into<ElementId>, label: impl Into<SharedString>) -> Button {
    Button::new(id).label(label).ghost().small()
}

/// Hai biểu tượng Lucide không có trong gói mặc định của GPUI Kit.
pub fn pencil() -> Icon {
    Icon::empty().data(include_bytes!("../../assets/icons/pencil.svg"))
}

pub fn trash() -> Icon {
    Icon::empty().data(include_bytes!("../../assets/icons/trash.svg"))
}

/// Nút chỉ có biểu tượng luôn kèm tên cho chú giải và trình đọc màn hình.
pub fn icon_button(id: impl Into<ElementId>, icon: impl Into<Icon>, name: impl Into<SharedString>) -> Button {
    let name = name.into();
    Button::new(id).icon(icon.into()).ghost().small().tooltip(name.clone()).accessibility_label(name)
}

/// Một lựa chọn trong nhóm chỉ chọn một.
pub fn choice(id: impl Into<ElementId>, label: impl Into<SharedString>, selected: bool) -> Button {
    Button::new(id)
        .label(label)
        .small()
        .outline()
        .selected(selected)
        .toggled(selected)
        .when(selected, |b| b.border_color(super::theme::red()))
}

pub fn heading(id: &'static str, text: impl Into<SharedString>) -> Stateful<Div> {
    let text = text.into();
    div()
        .id(id)
        .role(Role::Heading)
        .aria_label(text.clone())
        .text_size(rems(1.35))
        .font_weight(FontWeight::SEMIBOLD)
        .child(text)
}

pub fn subheading(id: &'static str, text: impl Into<SharedString>) -> Stateful<Div> {
    let text = text.into();
    div().id(id).role(Role::Heading).aria_label(text.clone()).font_weight(FontWeight::SEMIBOLD).child(text)
}

/// Chữ phụ mà trình đọc màn hình đọc được.
pub fn note(id: impl Into<ElementId>, text: impl Into<SharedString>, cx: &App) -> Stateful<Div> {
    let text = text.into();
    div()
        .id(id)
        .role(Role::Label)
        .aria_label(text.clone())
        .text_size(rems(0.87))
        .text_color(cx.theme().muted_foreground)
        .child(text)
}

pub fn panel(cx: &App) -> Div {
    div().p_4().flex().flex_col().gap_3().bg(cx.theme().muted).border_1().border_color(cx.theme().border)
}

pub fn progress(id: impl Into<ElementId>, name: impl Into<SharedString>, percent: f32) -> impl IntoElement {
    Progress::new(id).value(percent).h(px(4.)).accessibility_label(name)
}

pub struct Confirm {
    pub title: SharedString,
    pub body: SharedString,
    pub ok: SharedString,
    pub cancel: SharedString,
    pub danger: bool,
}

pub fn confirm(c: Confirm, window: &mut Window, cx: &mut App, on_ok: impl Fn(&mut Window, &mut App) + 'static) {
    let on_ok = std::rc::Rc::new(on_ok);
    window.open_alert_dialog(cx, move |dialog, _, _| {
        let on_ok = on_ok.clone();
        dialog
            .confirm()
            .title(c.title.clone())
            .description(c.body.clone())
            .ok_text(c.ok.clone())
            .cancel_text(c.cancel.clone())
            .ok_variant(if c.danger { ButtonVariant::Danger } else { ButtonVariant::Primary })
            .on_ok(move |_, window, cx| {
                on_ok(window, cx);
                true
            })
    });
}
