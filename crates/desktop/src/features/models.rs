use crate::design::*;
use crate::shell::{Store, dispatch};
use crate::vm::Vm;
use gfw_core::{Lang, bytes, ram};
use gfw_service::bus::Command;
use gfw_service::models::hardware::Hardware;
use gfw_service::models::select::{Fit, fit};
use gfw_service::models::{Backend, EngineEntry, ModelEntry, Source, catalog};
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

/// Một mục trong hộp thoại hỏi tải.
#[derive(Clone)]
struct Item {
    id: String,
    name: String,
    size: u64,
    host: &'static str,
}

/// Hỏi trước khi tải: tải gì, từ đâu, bao nhiêu, giấy phép nào, lưu ở đâu.
fn ask_download(items: Vec<Item>, store: &Entity<Store>, window: &mut Window, cx: &mut App) {
    let vm = &store.read(cx).vm;
    let lang = vm.lang();
    let mut lines: Vec<String> = items
        .iter()
        .map(|Item { name, size, host, .. }| {
            lang.pick(format!("{name}, {} từ {host}", bytes(*size)), format!("{name}, {} from {host}", bytes(*size)))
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
    let total: u64 = items.iter().map(|i| i.size).sum();
    let ids: Vec<String> = items.into_iter().map(|i| i.id).collect();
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

fn engine_item(e: &'static EngineEntry) -> Item {
    let name = format!("llama.cpp {} {} ({})", e.backend.name(), e.version, e.license);
    Item { id: e.id.clone(), name, size: e.size(), host: e.files.first().map_or("", host) }
}

fn model_item(m: &'static ModelEntry) -> Item {
    let name = format!("{} {} ({})", m.name, m.quantization, m.license);
    Item { id: m.id.clone(), name, size: m.source.size, host: host(&m.source) }
}

fn current_engine(vm: &Vm) -> Option<&'static EngineEntry> {
    catalog().engine(vm.status.engine_id.as_deref()?)
}

/// "Apple M1, 16 GB bộ nhớ dùng chung cho CPU và GPU"
fn machine(h: &Hardware, lang: Lang) -> String {
    let total = ram(h.ram);
    match &h.gpu {
        Some(g) if h.cpu == g.name => lang.pick(
            format!("{}, {total} bộ nhớ dùng chung cho CPU và GPU", h.cpu),
            format!("{}, {total} memory shared by the CPU and GPU", h.cpu),
        ),
        Some(g) => match g.memory {
            Some(vram) => lang.pick(
                format!("{}, {total} RAM, GPU {} có {} VRAM", h.cpu, g.name, ram(vram)),
                format!("{}, {total} RAM, {} GPU with {} VRAM", h.cpu, g.name, ram(vram)),
            ),
            None => lang.pick(
                format!("{}, GPU {}, {total} bộ nhớ dùng chung", h.cpu, g.name),
                format!("{}, {} GPU, {total} shared memory", h.cpu, g.name),
            ),
        },
        None => lang.pick(
            format!("{}, {total} RAM, không có GPU dùng được", h.cpu),
            format!("{}, {total} RAM, no usable GPU", h.cpu),
        ),
    }
}

fn backend_note(b: Backend, lang: Lang) -> &'static str {
    match b {
        Backend::Metal => lang.pick("GPU của Apple", "Apple GPU"),
        Backend::Cuda13 | Backend::Cuda12 => lang.pick("GPU NVIDIA, nhanh nhất", "NVIDIA GPU, fastest"),
        Backend::OpenCl => lang.pick("GPU Adreno", "Adreno GPU"),
        Backend::Vulkan => lang.pick("GPU của mọi hãng, tải nhẹ", "GPUs of any brand, small download"),
        Backend::Cpu => lang.pick("Không dùng GPU, chậm hơn", "Does not use the GPU, slower"),
    }
}

/// Bắt đầu cho người mới: một nút cài cả bộ chạy lẫn model hợp với máy.
pub fn setup(store: &Entity<Store>, cx: &mut App) -> AnyElement {
    let vm = &store.read(cx).vm;
    let lang = vm.lang();
    let body = div().w_full().max_w(rems(36.)).flex().flex_col().gap_4();
    let engine = current_engine(vm).map(engine_item);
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
            .map(|e| (e.id.clone(), lang.pick("Bộ chạy AI", "AI engine").to_string()))
            .chain(catalog().models.iter().map(|m| (m.id.clone(), m.name.clone())))
            .filter_map(|(id, name)| transfer(store, vm, &id, &name, cx))
            .collect();
        let h = &vm.status.hardware;
        let about = lang.pick(
            format!("{}. Ổ đĩa còn trống {}.", machine(h, lang), bytes(vm.status.free_disk)),
            format!("{}. {} of disk space free.", machine(h, lang), bytes(vm.status.free_disk)),
        );
        let mut wanted = vec![];
        if !vm.status.engine_installed {
            wanted.extend(engine);
        }
        if installed.is_none() {
            wanted.extend(model.map(model_item));
        }
        let size: u64 = wanted.iter().map(|w| w.size).sum();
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
            .child(note("machine", about, cx));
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
        let entry = current_engine(vm);
        let item = entry.map(engine_item);
        let running = item.as_ref().and_then(|e| transfer(&self.store, vm, &e.id, "llama.cpp", cx));
        let options = catalog().engines_for(&vm.status.hardware);
        let installed = vm.status.engine_installed;
        let loaded = matches!(vm.status.engine, Engine::Ready { .. });
        let (ask, unload) = (self.store.clone(), self.store.clone());
        let text = match (&item, installed) {
            (None, _) => lang.pick("Chưa hỗ trợ máy này.", "Not supported on this computer.").into(),
            (_, false) => lang.pick("Chưa cài.", "Not installed.").into(),
            _ => engine_text(vm, lang),
        };
        panel(cx)
            .child(subheading(
                "engine",
                format!(
                    "{}: llama.cpp {}",
                    lang.pick("Bộ chạy AI", "AI engine"),
                    entry.map_or("", |e| e.backend.name())
                ),
            ))
            .child(note("engine-machine", machine(&vm.status.hardware, lang), cx))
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
                    let label = format!("{} ({})", lang.pick("Tải bộ chạy", "Download the engine"), bytes(item.size));
                    d.child(
                        div().flex().child(
                            primary("engine-get", label)
                                .on_click(move |_, window, cx| ask_download(vec![item.clone()], &ask, window, cx)),
                        ),
                    )
                }
                _ => d,
            })
            .when(options.len() > 1, |d| {
                d.children(options.into_iter().enumerate().map(|(i, e)| self.engine_option(i == 0, e, vm, cx)))
            })
    }

    /// Một bộ chạy khác dùng được trên máy này.
    fn engine_option(&self, best: bool, e: &'static EngineEntry, vm: &Vm, cx: &App) -> impl IntoElement {
        let lang = vm.lang();
        let current = vm.status.engine_id.as_ref() == Some(&e.id);
        let installed = vm.status.installed_engines.contains(&e.id);
        let failed = vm.settings.as_ref().is_some_and(|s| s.failed_engines.contains(&e.id));
        let busy = vm.status.generating.is_some() || !vm.status.transfers.is_empty();
        let key = |k: &str| gpui_kit::SharedString::from(format!("{k}-{}", e.id));
        let mut info = vec![backend_note(e.backend, lang).to_string()];
        info.push(if installed { lang.pick("đã cài", "installed").into() } else { bytes(e.size()) });
        if best {
            info.push(lang.pick("hợp với máy này nhất", "best for this computer").into());
        }
        if failed {
            info.push(lang.pick("lần thử trước không chạy được", "did not work last time").into());
        }
        if !e.tested {
            info.push(lang.pick("MYGEAR chưa thử trên máy thật", "not yet tested by MYGEAR on a real machine").into());
        }
        let (select, delete) = (self.store.clone(), self.store.clone());
        div()
            .flex()
            .items_center()
            .gap_3()
            .child(div().flex_1().min_w_0().flex().flex_col().child(e.backend.name()).child(note(
                key("engine-info"),
                info.join(", "),
                cx,
            )))
            .when(installed && !current, |d| {
                d.child(
                    quiet(key("engine-delete"), lang.pick("Xóa", "Delete"))
                        .accessibility_label(format!("{} {}", lang.pick("Xóa", "Delete"), e.backend.name()))
                        .disabled(busy)
                        .on_click(move |_, _, cx| dispatch(&delete, Command::DeleteEngine(e.id.clone()), cx)),
                )
            })
            .child(
                choice(
                    key("engine-use"),
                    if current { lang.pick("Đang chọn", "Selected") } else { lang.pick("Chọn", "Select") },
                    current,
                )
                .accessibility_label(format!("{} {}", lang.pick("Chọn", "Select"), e.backend.name()))
                .disabled(busy)
                .on_click(move |_, _, cx| dispatch(&select, Command::SelectEngine(e.id.clone()), cx)),
            )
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
        let fits = fit(m, &vm.status.hardware, context);
        let suggested = vm.status.recommended.as_deref() == Some(m.id.as_str());
        let store = self.store.clone();
        let id = |k: &str| gpui_kit::SharedString::from(format!("{k}-{}", m.id));
        let info = lang.pick(
            format!("{}, cần khoảng {} bộ nhớ, {}", bytes(m.source.size), ram(need), m.license),
            format!("{}, needs about {} memory, {}", bytes(m.source.size), ram(need), m.license),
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
                    .when(fits != Fit::Good, |d| {
                        d.child(
                            note(
                                id("tight"),
                                if fits == Fit::TooBig {
                                    lang.pick(
                                        "Máy không đủ bộ nhớ cho model này.",
                                        "This computer does not have enough memory for it.",
                                    )
                                } else {
                                    lang.pick(
                                        "Chạy được nhưng chữ sẽ hiện chậm trên máy này.",
                                        "Works, but answers will be slow on this computer.",
                                    )
                                },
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
        let mut left: Vec<&'static ModelEntry> =
            catalog().models.iter().filter(|m| !vm.models.iter().any(|x| x.id == m.id)).collect();
        // Model hợp với máy lên đầu, tốt nhất trước.
        let context = vm.settings.as_ref().map_or(8192, |s| s.context_tokens);
        left.sort_by_key(|m| std::cmp::Reverse((fit(m, &vm.status.hardware, context), m.rank)));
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
