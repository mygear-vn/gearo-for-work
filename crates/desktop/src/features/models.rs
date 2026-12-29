use crate::design::*;
use crate::shell::{Store, dispatch};
use crate::vm::Vm;
use gfw_core::{Lang, bytes, ram};
use gfw_service::bus::Command;
use gfw_service::models::{ModelEntry, Source, catalog};
use gfw_service::{Engine, Isolation, ModelRecord, Phase};
use gpui_kit::prelude::*;
use gpui_kit::{AnyElement, App, Context, Entity, PathPromptOptions, Subscription, Window, div, rems};

pub struct Models {
    store: Entity<Store>,
    _observe: Subscription,
}

impl Models {
    pub fn new(store: Entity<Store>, cx: &mut Context<Self>) -> Self {
        let observe = cx.observe(&store, |_, _, cx| cx.notify());
        Self { store, _observe: observe }
    }

    fn import(&mut self, cx: &mut Context<Self>) {
        let picked =
            cx.prompt_for_paths(PathPromptOptions { files: true, directories: false, multiple: false, prompt: None });
        cx.spawn(async move |this, cx| {
            let Ok(Ok(Some(paths))) = picked.await else { return };
            let Some(path) = paths.into_iter().next() else { return };
            let _ = this.update(cx, |this, cx| this.store.update(cx, |s, cx| s.send(Command::ImportModel(path), cx)));
        })
        .detach();
    }
}

fn host(s: &Source) -> &str {
    s.hosts.first().map_or("", |h| h.trim_start_matches('.'))
}

/// Hỏi trước khi tải: tải gì, từ đâu, bao nhiêu, giấy phép nào, lưu ở đâu.
fn ask_download(
    items: Vec<(String, String, &'static Source)>,
    store: &Entity<Store>,
    window: &mut Window,
    cx: &mut App,
) {
    let vm = &store.read(cx).vm;
    let lang = vm.lang();
    let mut lines: Vec<String> = items
        .iter()
        .map(|(_, name, s)| {
            lang.pick(
                format!("{name}, {} từ {}", bytes(s.size), host(s)),
                format!("{name}, {} from {}", bytes(s.size), host(s)),
            )
        })
        .collect();
    lines.push(String::new());
    lines.push(
        lang.pick(
            "File được kiểm tra mã SHA-256 trước khi dùng. Chỉ bước tải này cần Internet.",
            "Files are checked against their SHA-256 before use. Only this download needs the Internet.",
        )
        .into(),
    );
    lines.push(format!("{}: {}", lang.pick("Lưu tại", "Saved in"), vm.status.models_dir.display()));
    let total: u64 = items.iter().map(|i| i.2.size).sum();
    let ids: Vec<String> = items.into_iter().map(|i| i.0).collect();
    let store = store.clone();
    confirm(
        Confirm {
            title: lang.pick(format!("Tải {}?", bytes(total)), format!("Download {}?", bytes(total))).into(),
            body: lines.join("\n").into(),
            ok: lang.pick("Tải xuống", "Download").into(),
            cancel: lang.pick("Để sau", "Not now").into(),
            danger: false,
        },
        window,
        cx,
        move |_, cx| {
            store.update(cx, |s, cx| {
                for id in &ids {
                    s.send(Command::Download(id.clone()), cx);
                }
            });
        },
    );
}

fn engine_item() -> Option<(String, String, &'static Source)> {
    let e = catalog().engine_for_this_machine()?;
    Some((e.id.clone(), format!("llama.cpp {} ({})", e.version, e.license), &e.source))
}

fn model_item(m: &'static ModelEntry) -> (String, String, &'static Source) {
    (m.id.clone(), format!("{} {} ({})", m.name, m.quantization, m.license), &m.source)
}

/// Bắt đầu cho người mới: một nút cài cả bộ chạy lẫn model hợp với máy.
pub fn setup(store: &Entity<Store>, cx: &mut App) -> AnyElement {
    let vm = &store.read(cx).vm;
    let lang = vm.lang();
    let body = div().w_full().max_w(rems(36.)).flex().flex_col().gap_4();
    let engine = engine_item();
    let content = if engine.is_none() {
        body.child(heading("setup", lang.pick("Máy này chưa được hỗ trợ", "This computer is not supported yet"))).child(
            note(
                "setup-note",
                lang.pick(
                    "Chưa có bộ chạy AI cho hệ điều hành và vi xử lý này.",
                    "There is no AI engine for this operating system and processor.",
                ),
                cx,
            ),
        )
    } else {
        let model = vm.status.recommended.as_deref().and_then(|id| catalog().model(id));
        let installed = vm.models.first();
        let running: Vec<AnyElement> = engine
            .iter()
            .map(|e| (e.0.clone(), lang.pick("Bộ chạy AI", "AI engine").to_string()))
            .chain(catalog().models.iter().map(|m| (m.id.clone(), m.name.clone())))
            .filter_map(|(id, name)| transfer(store, vm, &id, &name, cx))
            .collect();
        let h = &vm.status.hardware;
        let machine = lang.pick(
            format!("{}, {} RAM, còn trống {}.", h.cpu, ram(h.ram), bytes(vm.status.free_disk)),
            format!("{}, {} RAM, {} free.", h.cpu, ram(h.ram), bytes(vm.status.free_disk)),
        );
        let mut wanted = vec![];
        if !vm.status.engine_installed {
            wanted.extend(engine);
        }
        if installed.is_none() {
            wanted.extend(model.map(model_item));
        }
        let size: u64 = wanted.iter().map(|w| w.2.size).sum();
        let nothing_fits = installed.is_none() && model.is_none();
        let body = body
            .child(heading("setup", lang.pick("Cài AI vào máy này", "Set up AI on this computer")))
            .child(note(
                "setup-note",
                lang.pick(
                    "Tải một lần, sau đó dùng được khi không có Internet. Nội dung trò chuyện không rời khỏi máy.",
                    "Download once, then use it without the Internet. Your chats do not leave this computer.",
                ),
                cx,
            ))
            .child(note("machine", machine, cx));
        if !running.is_empty() {
            body.children(running)
        } else if nothing_fits {
            body.child(note(
                "no-fit",
                lang.pick(
                    "Máy không đủ RAM hoặc dung lượng cho các model có sẵn. Hãy giải phóng ổ đĩa rồi mở lại ứng dụng.",
                    "There is not enough memory or disk space for the available models. Free up space and reopen the app.",
                ),
                cx,
            ))
        } else {
            let label = lang
                .pick(format!("Tải và cài đặt ({})", bytes(size)), format!("Download and set up ({})", bytes(size)));
            let target = store.clone();
            body.children(model.filter(|_| installed.is_none()).map(|m| {
                panel(cx)
                    .child(subheading(
                        "suggested",
                        format!("{} {}", lang.pick("Model hợp với máy:", "Fits this computer:"), m.name),
                    ))
                    .child(note("suggested-note", lang.pick(m.note_vi.clone(), m.note_en.clone()), cx))
            }))
            .child(
                div().flex().child(
                    primary("setup-go", label)
                        .on_click(move |_, window, cx| ask_download(wanted.clone(), &target, window, cx)),
                ),
            )
        }
    };
    div().size_full().px_6().flex().flex_col().items_center().justify_center().child(content).into_any_element()
}

/// Một dòng tiến độ tải, kèm nút tạm dừng, tiếp tục và bỏ.
fn transfer(store: &Entity<Store>, vm: &Vm, id: &str, name: &str, cx: &App) -> Option<AnyElement> {
    let t = vm.status.transfers.get(id)?;
    let lang = vm.lang();
    let percent = if t.total == 0 { 0. } else { t.done as f32 * 100. / t.total as f32 };
    let amount = format!("{} / {}", bytes(t.done), bytes(t.total));
    let (text, running) = match &t.phase {
        Phase::Running if t.bytes_per_sec > 0. => (format!("{amount}, {}/s", bytes(t.bytes_per_sec as u64)), true),
        Phase::Running => (amount, true),
        Phase::Verifying => (lang.pick("Đang kiểm tra mã SHA-256…", "Checking the SHA-256…").into(), true),
        Phase::Paused => (lang.pick(format!("Tạm dừng, {amount}"), format!("Paused, {amount}")), false),
        Phase::Failed(e) => (e.message(lang), false),
    };
    let verifying = matches!(t.phase, Phase::Verifying);
    let click = |c: Command| {
        let store = store.clone();
        move |_: &gpui_kit::ClickEvent, _: &mut Window, cx: &mut App| {
            store.update(cx, |s, cx| s.send(c.clone(), cx));
        }
    };
    let key = |k: &str| gpui_kit::SharedString::from(format!("{k}-{id}"));
    Some(
        div()
            .flex()
            .flex_col()
            .gap_2()
            .child(div().child(name.to_string()))
            .child(progress(key("bar"), name.to_string(), percent))
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap_3()
                    .child(note(key("amount"), text, cx).flex_1().min_w_0())
                    .when(running && !verifying, |d| {
                        d.child(
                            quiet(key("pause"), lang.pick("Tạm dừng", "Pause"))
                                .on_click(click(Command::PauseDownload(id.into()))),
                        )
                    })
                    .when(!running, |d| {
                        d.child(
                            quiet(key("resume"), lang.pick("Tiếp tục", "Resume"))
                                .on_click(click(Command::Download(id.into()))),
                        )
                        .child(
                            quiet(key("discard"), lang.pick("Bỏ bản tải", "Discard"))
                                .on_click(click(Command::DiscardDownload(id.into()))),
                        )
                    }),
            )
            .into_any_element(),
    )
}

fn engine_text(vm: &Vm, lang: Lang) -> String {
    match &vm.status.engine {
        Engine::Stopped => {
            lang.pick("Chưa chạy. Tự bật khi bạn gửi tin.", "Not running. It starts when you send a message.").into()
        }
        Engine::Loading => lang.pick("Đang nạp model…", "Loading the model…").into(),
        Engine::Ready { context, isolation, gpu_layers, .. } => {
            let gpu = match gpu_layers {
                Some((n, all)) if n == all => lang.pick("chạy trên GPU".to_string(), "on the GPU".to_string()),
                Some((0, _)) => {
                    lang.pick("chạy trên CPU, chậm hơn GPU".to_string(), "on the CPU, slower than a GPU".to_string())
                }
                Some((n, all)) => lang.pick(
                    format!("{n}/{all} lớp trên GPU, còn lại trên CPU"),
                    format!("{n}/{all} layers on the GPU, the rest on the CPU"),
                ),
                None => lang.pick("không rõ đang dùng GPU hay CPU".to_string(), "GPU or CPU use unknown".to_string()),
            };
            let guard = match isolation {
                Isolation::Enforced => {
                    lang.pick("mạng bị hệ điều hành chặn", "network blocked by the operating system")
                }
                Isolation::SocketOnly => lang.pick(
                    "không mở cổng mạng, nhưng hệ điều hành chưa chặn mạng",
                    "opens no network port, but the operating system does not block it",
                ),
            };
            lang.pick(
                format!("Đang chạy, {gpu}, ngữ cảnh {context} token, RAM {}, {guard}.", ram(vm.status.engine_memory)),
                format!("Running, {gpu}, {context}-token context, {} RAM, {guard}.", ram(vm.status.engine_memory)),
            )
        }
    }
}

impl Models {
    fn engine(&self, vm: &Vm, cx: &App) -> impl IntoElement {
        let lang = vm.lang();
        let item = engine_item();
        let running = item.as_ref().and_then(|e| transfer(&self.store, vm, &e.0, "llama.cpp", cx));
        let installed = vm.status.engine_installed;
        let loaded = matches!(vm.status.engine, Engine::Ready { .. });
        let (ask, unload) = (self.store.clone(), self.store.clone());
        let text = match (&item, installed) {
            (None, _) => lang.pick("Chưa hỗ trợ máy này.", "Not supported on this computer.").into(),
            (_, false) => lang.pick("Chưa cài.", "Not installed.").into(),
            _ => engine_text(vm, lang),
        };
        panel(cx)
            .child(subheading("engine", lang.pick("Bộ chạy AI: llama.cpp", "AI engine: llama.cpp")))
            .child(note("engine-state", text, cx))
            .when(loaded, |d| {
                d.child(
                    div().flex().child(
                        secondary("unload", lang.pick("Tắt để trả lại RAM", "Stop to free memory"))
                            .on_click(move |_, _, cx| dispatch(&unload, Command::Unload, cx)),
                    ),
                )
            })
            .map(|d| match (running, item) {
                (Some(r), _) => d.child(r),
                (None, Some(item)) if !installed => {
                    let label = format!("{} ({})", lang.pick("Tải bộ chạy", "Download the engine"), bytes(item.2.size));
                    d.child(
                        div().flex().child(
                            primary("engine-get", label)
                                .on_click(move |_, window, cx| ask_download(vec![item.clone()], &ask, window, cx)),
                        ),
                    )
                }
                _ => d,
            })
    }

    fn installed(&self, m: &ModelRecord, vm: &Vm, cx: &App) -> impl IntoElement {
        let lang = vm.lang();
        let active = vm.active_model().is_some_and(|a| a.id == m.id);
        let busy = vm.status.generating.is_some();
        let (select, delete) = (self.store.clone(), self.store.clone());
        let (id, id2, name, imported, size) = (m.id.clone(), m.id.clone(), m.name.clone(), m.imported, m.size);
        let license = if m.license.is_empty() {
            lang.pick("giấy phép: chưa rõ", "licence: unknown").to_string()
        } else {
            m.license.clone()
        };
        div()
            .flex()
            .items_center()
            .gap_3()
            .child(div().flex_1().min_w_0().flex().flex_col().child(m.name.clone()).child(note(
                gpui_kit::SharedString::from(format!("info-{id}")),
                format!("{}, {license}", bytes(size)),
                cx,
            )))
            .child(
                choice(
                    gpui_kit::SharedString::from(format!("use-{id}")),
                    if active {
                        lang.pick("Đang dùng", "In use")
                    } else {
                        lang.pick("Dùng model này", "Use this model")
                    },
                    active,
                )
                .disabled(busy)
                .on_click(move |_, _, cx| dispatch(&select, Command::SelectModel(id.clone()), cx)),
            )
            .child(
                quiet(
                    gpui_kit::SharedString::from(format!("delete-{id2}")),
                    if imported {
                        lang.pick("Gỡ khỏi danh sách", "Remove from list")
                    } else {
                        lang.pick("Xóa", "Delete")
                    },
                )
                .disabled(busy)
                .on_click(move |_, window, cx| {
                    let (store, id) = (delete.clone(), id2.clone());
                    let body = if imported {
                        lang.pick(
                            "File gốc trên máy được giữ nguyên.".to_string(),
                            "The original file stays on your computer.".to_string(),
                        )
                    } else {
                        lang.pick(
                            format!("Xóa file {} khỏi máy. Muốn dùng lại phải tải lại.", bytes(size)),
                            format!("This deletes a {} file. You would have to download it again.", bytes(size)),
                        )
                    };
                    confirm(
                        Confirm {
                            title: lang.pick(format!("Xóa {name}?"), format!("Remove {name}?")).into(),
                            body: body.into(),
                            ok: if imported {
                                lang.pick("Gỡ khỏi danh sách", "Remove from list")
                            } else {
                                lang.pick("Xóa model", "Delete model")
                            }
                            .into(),
                            cancel: lang.pick("Giữ lại", "Keep").into(),
                            danger: true,
                        },
                        window,
                        cx,
                        move |_, cx| dispatch(&store, Command::DeleteModel(id.clone()), cx),
                    );
                }),
            )
    }

    fn available(&self, m: &'static ModelEntry, vm: &Vm, cx: &App) -> AnyElement {
        let lang = vm.lang();
        if let Some(t) = transfer(&self.store, vm, &m.id, &m.name, cx) {
            return t;
        }
        let context = vm.settings.as_ref().map_or(8192, |s| s.context_tokens);
        let need = m.estimated_memory(context);
        let tight = need > vm.status.hardware.ram / 10 * 7;
        let suggested = vm.status.recommended.as_deref() == Some(m.id.as_str());
        let store = self.store.clone();
        let id = |k: &str| gpui_kit::SharedString::from(format!("{k}-{}", m.id));
        let info = lang.pick(
            format!("{}, cần khoảng {} RAM, {}", bytes(m.source.size), ram(need), m.license),
            format!("{}, needs about {} RAM, {}", bytes(m.source.size), ram(need), m.license),
        );
        div()
            .flex()
            .items_center()
            .gap_3()
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .child(div().flex().gap_2().child(format!("{} {}", m.name, m.quantization)).when(suggested, |d| {
                        d.child(
                            div()
                                .px_2()
                                .bg(cx.theme().accent)
                                .child(lang.pick("Hợp với máy này", "Fits this computer")),
                        )
                    }))
                    .child(note(id("note"), lang.pick(m.note_vi.clone(), m.note_en.clone()), cx))
                    .child(note(id("info"), info, cx))
                    .when(tight, |d| {
                        d.child(
                            note(
                                id("tight"),
                                lang.pick(
                                    "Máy có thể không đủ RAM cho model này.",
                                    "This computer may not have enough memory for it.",
                                ),
                                cx,
                            )
                            .text_color(cx.theme().danger),
                        )
                    }),
            )
            .child(
                secondary(id("get"), lang.pick("Tải", "Download"))
                    .accessibility_label(format!("{} {}", lang.pick("Tải", "Download"), m.name))
                    .on_click(move |_, window, cx| ask_download(vec![model_item(m)], &store, window, cx)),
            )
            .into_any_element()
    }
}

impl Render for Models {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let import = cx.listener(|this, _: &gpui_kit::ClickEvent, _, cx| this.import(cx));
        let vm = &self.store.read(cx).vm;
        let lang = vm.lang();
        let left: Vec<&'static ModelEntry> =
            catalog().models.iter().filter(|m| !vm.models.iter().any(|x| x.id == m.id)).collect();
        div().size_full().overflow_y_scrollbar().child(
            div().w_full().flex().justify_center().px_6().py_6().child(
                div()
                    .w_full()
                    .max_w(rems(50.))
                    .flex()
                    .flex_col()
                    .gap_5()
                    .child(heading("models", "Models"))
                    .child(self.engine(vm, cx))
                    .when(!vm.models.is_empty(), |d| {
                        d.child(
                            panel(cx)
                                .child(subheading("have", lang.pick("Đã có trên máy", "On this computer")))
                                .children(vm.models.iter().map(|m| self.installed(m, vm, cx))),
                        )
                    })
                    .when(!left.is_empty(), |d| {
                        d.child(
                            panel(cx)
                                .child(subheading("more", lang.pick("Có thể tải", "Available to download")))
                                .children(left.into_iter().map(|m| self.available(m, vm, cx))),
                        )
                    })
                    .child(
                        panel(cx)
                            .child(subheading("own", lang.pick("Dùng file có sẵn", "Use your own file")))
                            .child(note(
                                "own-note",
                                lang.pick(
                                    "Chọn một file GGUF trên máy. File ở nguyên chỗ cũ. Chỉ thêm file từ nguồn bạn tin.",
                                    "Choose a GGUF file. It stays where it is. Only add files from sources you trust.",
                                ),
                                cx,
                            ))
                            .child(div().flex().child(
                                secondary(
                                    "import",
                                    if vm.status.importing { lang.pick("Đang kiểm tra file…", "Checking the file…") } else { lang.pick("Chọn file GGUF", "Choose a GGUF file") },
                                )
                                .disabled(vm.status.importing)
                                .on_click(import),
                            )),
                    ),
            ),
        )
    }
}
