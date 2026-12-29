//! Hệ thiết kế MYGEAR trên GPUI Kit. Đây là nơi duy nhất được chạm vào `gpui_kit::component`;
//! `scripts/check-boundaries.sh` kiểm tra điều đó trong CI.

mod controls;
mod markdown;
mod theme;

pub use controls::*;
pub use markdown::{answer, markdown, stream_view};
pub use theme::{apply, install};

pub use gpui_kit::component::ActiveTheme;
pub use gpui_kit::component::Disableable;
pub use gpui_kit::component::IconName;
pub use gpui_kit::component::input::{InputEvent, Textarea, TextareaState};
pub use gpui_kit::component::live_region::LiveRegion;
pub use gpui_kit::component::menu::{DropdownMenu, PopupMenuItem};
pub use gpui_kit::component::scroll::ScrollableElement;
pub use gpui_kit::component::switch::Switch;
pub use gpui_kit::component::text::TextViewState;

/// Lệnh soạn thảo của ô nhập, để gắn vào thực đơn.
pub mod edit {
    pub use gpui_kit::component::input::{Copy, Cut, Paste, Redo, SelectAll, Undo};
}
