//! Nối view-model với dịch vụ. Mọi màn hình đọc `vm` và gửi `Command` qua đây.

use crate::vm::{Change, Page, Vm};
use gfw_core::{Error, Paths};
use gfw_service::bus::{self, Client, Command};
use gpui_kit::prelude::*;
use gpui_kit::{App, Context, Entity, EventEmitter};
use std::sync::Arc;

pub struct Store {
    pub vm: Vm,
    client: Client,
}

impl EventEmitter<Change> for Store {}

impl Store {
    pub fn start(paths: Paths, cx: &mut App) -> Entity<Self> {
        let (client, mut events) = bus::start(paths);
        cx.new(|cx: &mut Context<Self>| {
            cx.spawn(async move |this, cx| {
                while let Some(event) = events.recv().await {
                    let applied = this.update(cx, |s, cx| {
                        let change = s.vm.apply(event);
                        // Chữ đang viết chỉ vẽ lại đúng khung chữ đó, không vẽ lại cả cửa sổ.
                        if !matches!(change, Change::Text { .. }) {
                            cx.notify();
                        }
                        cx.emit(change);
                    });
                    if applied.is_err() {
                        break;
                    }
                }
            })
            .detach();
            Self { vm: Vm::default(), client }
        })
    }

    pub fn send(&mut self, command: Command, cx: &mut Context<Self>) -> bool {
        let accepted = self.client.send(command);
        if !accepted {
            self.vm.error = Some(Arc::new(Error::Engine("command queue is full".into())));
            cx.notify();
        }
        accepted
    }

    pub fn stop(&self) {
        self.client.stop();
    }

    pub fn go(&mut self, page: Page, cx: &mut Context<Self>) {
        self.vm.page = page;
        cx.notify();
    }

    pub fn open_conversation(&mut self, id: Option<String>, cx: &mut Context<Self>) {
        self.vm.page = Page::Chat;
        self.send(Command::OpenConversation(id), cx);
        cx.notify();
    }

    pub fn dismiss_error(&mut self, cx: &mut Context<Self>) {
        self.vm.error = None;
        cx.notify();
    }

    pub fn shutdown(&mut self) {
        self.client.shutdown();
    }
}

/// Gửi lệnh từ nơi chỉ có `App`, chẳng hạn hộp thoại và menu.
pub fn dispatch(store: &Entity<Store>, command: Command, cx: &mut App) {
    store.update(cx, |s, cx| {
        s.send(command, cx);
    });
}
