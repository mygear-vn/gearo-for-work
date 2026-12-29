//! Markdown do model viết ra là dữ liệu không đáng tin: không tải ảnh, liên kết phải hỏi trước.

use crate::vm::openable;
use gfw_core::Lang;
use gpui_kit::component::clipboard::Clipboard;
use gpui_kit::component::text::{TextView, TextViewState};
use gpui_kit::{App, ElementId, Entity, ImageSource, SharedString};
use std::sync::Arc;

pub fn stream_view(text: &str, cx: &mut App) -> Entity<TextViewState> {
    use gpui_kit::prelude::*;
    cx.new(|cx| TextViewState::markdown(text, cx))
}

/// Tin đang viết: chỉ khối cuối được phân tích lại khi có chữ mới.
pub fn answer(state: &Entity<TextViewState>, lang: Lang) -> TextView {
    guarded(TextView::new(state), lang)
}

pub fn markdown(id: impl Into<ElementId>, text: impl Into<SharedString>, lang: Lang) -> TextView {
    guarded(TextView::markdown(id, text), lang)
}

fn guarded(view: TextView, lang: Lang) -> TextView {
    view.selectable(true)
        .image_source(|_| ImageSource::Custom(Arc::new(|_, _| None)))
        .code_block_actions(|block, _, _| Clipboard::new("copy-code").value(block.code()))
        .on_link_click(move |url, _, window, cx| {
            if !openable(url) {
                return;
            }
            let url = url.clone();
            super::confirm(
                super::Confirm {
                    title: lang.pick("Mở liên kết trong trình duyệt?", "Open this link in your browser?").into(),
                    body: lang
                        .pick(
                            format!("{url}\n\nLiên kết do model viết ra, chưa được kiểm chứng."),
                            format!("{url}\n\nThe model wrote this link; it has not been checked."),
                        )
                        .into(),
                    ok: lang.pick("Mở liên kết", "Open link").into(),
                    cancel: lang.pick("Không mở", "Don't open").into(),
                    danger: false,
                },
                window,
                cx,
                move |_, cx| cx.open_url(&url),
            );
        })
}
