//! Bản thử kỹ thuật GPUI. Chạy tay: `gpui-spike`. Đo: `gpui-spike --bench stream|history|table|pdf|idle`.

mod data;
mod pdf;

use gpui_kit::component::button::Button;
use gpui_kit::component::input::{InputEvent, Textarea, TextareaState};
use gpui_kit::component::table::{Column, DataTable, TableDelegate, TableState};
use gpui_kit::component::text::{TextView, TextViewState};
use gpui_kit::component::{ActiveTheme as _, Theme, ThemeMode};
use gpui_kit::prelude::*;
use gpui_kit::*;
use pdf::PdfView;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

const FLUSH: Duration = Duration::from_millis(24);

#[derive(Clone, Copy, PartialEq, Debug)]
enum Tab {
    Chat,
    History,
    Table,
    Pdf,
}

struct Rows(Vec<Column>);

impl TableDelegate for Rows {
    fn columns_count(&self, _: &App) -> usize {
        self.0.len()
    }
    fn rows_count(&self, _: &App) -> usize {
        data::ROWS
    }
    fn column(&self, ix: usize, _: &App) -> Column {
        self.0[ix].clone()
    }
    fn render_td(&mut self, row: usize, col: usize, _: &mut Window, _: &mut Context<TableState<Self>>) -> impl IntoElement {
        cell(row, col)
    }
    fn cell_label(&self, row: usize, col: usize, _: &App) -> Option<SharedString> {
        Some(cell(row, col).into())
    }
}

fn cell(row: usize, col: usize) -> String {
    match col {
        0 => format!("TEST-{row:06}"),
        1 => ["Hà Nội", "Đà Nẵng", "TP. Hồ Chí Minh", "Cần Thơ"][row % 4].into(),
        _ => format!("{}", (row * 7919 + col * 104_729) % 9_999_999),
    }
}

struct Spike {
    tab: Tab,
    composer: Entity<TextareaState>,
    sent: Vec<SharedString>,
    stream: Entity<TextViewState>,
    streaming: Option<Task<()>>,
    history: ListState,
    table: Entity<TableState<Rows>>,
    pdf: Entity<PdfView>,
    scale: f32,
    bench: Option<Bench>,
    _enter: Subscription,
}

struct Bench {
    name: String,
    started: Instant,
    startup_ms: Option<u128>,
    step: usize,
    idle_frames_at: Option<u64>,
}

impl Spike {
    fn new(bench: Option<String>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let composer = cx.new(|cx| {
            TextareaState::new(window, cx).auto_grow(2, 8).submit_on_enter(true).placeholder("Gõ thử tiếng Việt ở đây")
        });
        let enter = cx.subscribe_in(&composer, window, |this, input, event, window, cx| {
            // GPUI Kit báo Enter cả khi bộ gõ đang soạn dở; lúc đó Enter chỉ để chốt từ.
            if matches!(event, InputEvent::PressEnter { shift: false, .. }) && !input.read(cx).is_composing() {
                let text = input.read(cx).value();
                if !text.trim().is_empty() {
                    this.sent.push(text);
                    input.update(cx, |i, cx| i.set_value("", window, cx));
                    cx.notify();
                }
            }
        });
        composer.update(cx, |c, cx| c.focus(window, cx));
        let columns = ["Mã", "Khu vực", "Tháng 1", "Tháng 2", "Tháng 3", "Tháng 4", "Tháng 5", "Tổng"]
            .iter()
            .enumerate()
            .map(|(i, n)| Column::new(format!("c{i}"), *n).width(px(130.)))
            .collect();
        let tab = match bench.as_deref() {
            Some("history") => Tab::History,
            Some("table") => Tab::Table,
            Some("pdf") => Tab::Pdf,
            _ => Tab::Chat,
        };
        let mut this = Self {
            tab,
            composer,
            sent: vec![],
            stream: cx.new(|cx| TextViewState::markdown("", cx).scrollable(true)),
            streaming: None,
            history: ListState::new(data::MESSAGES, ListAlignment::Top, px(300.)),
            table: cx.new(|cx| TableState::new(Rows(columns), window, cx)),
            pdf: cx.new(|_| PdfView::new(data::pdf(data::PDF_PAGES))),
            scale: 1.0,
            bench: bench.map(|name| Bench { name, started: Instant::now(), startup_ms: None, step: 0, idle_frames_at: None }),
            _enter: enter,
        };
        if this.bench.as_ref().is_some_and(|b| b.name == "stream") {
            this.start_stream(cx);
        }
        this
    }

    /// Phát lại Markdown dài, gom theo nhịp 24 ms. Khoảng 60 KB trong 12 giây, nhanh hơn model thật nhiều lần.
    fn start_stream(&mut self, cx: &mut Context<Self>) {
        self.stream = cx.new(|cx| TextViewState::markdown("", cx).scrollable(true));
        let stream = self.stream.clone();
        self.streaming = Some(cx.spawn(async move |_, cx| {
            let text = data::long_markdown();
            let chars: Vec<char> = text.chars().collect();
            let per_tick = chars.len() / (12_000 / FLUSH.as_millis() as usize) + 1;
            for part in chars.chunks(per_tick) {
                cx.background_executor().timer(FLUSH).await;
                let part: String = part.iter().collect();
                stream.update(cx, |s, cx| s.push_str(&part, cx));
            }
        }));
        cx.notify();
    }

    fn set_scale(&mut self, scale: f32, cx: &mut Context<Self>) {
        self.scale = scale;
        Theme::update(cx, |t| {
            t.font_size = px(16. * scale);
            t.mono_font_size = px(13. * scale);
        });
        self.history.remeasure();
        cx.notify();
    }

    fn drive_bench(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(b) = &mut self.bench else { return };
        if b.startup_ms.is_none() {
            let spawned: u128 = std::env::var("SPAWNED_MS").ok().and_then(|v| v.parse().ok()).unwrap_or(0);
            let now = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_millis();
            b.startup_ms = Some(now.saturating_sub(spawned));
        }
        let elapsed = b.started.elapsed();
        if b.name == "idle" {
            let frames = window.frame_duration_snapshot().draw_duration_histogram.len();
            if elapsed > Duration::from_secs(3) && b.idle_frames_at.is_none() {
                b.idle_frames_at = Some(frames);
            }
        }
        b.step += 1;
        let step = b.step;
        match b.name.as_str() {
            "history" => self.history.scroll_by(px(60.)),
            "table" => self.table.update(cx, |t, cx| t.scroll_to_row((step * 3) % data::ROWS, cx)),
            "pdf" => {
                let y = -px((step * 24) as f32);
                self.pdf.read(cx).scroll.0.borrow().base_handle.set_offset(point(px(0.), y));
                self.pdf.update(cx, |_, cx| cx.notify());
            }
            _ => {}
        }
        cx.notify();
    }

    fn report(&self, window: &Window, cx: &App) {
        let Some(b) = &self.bench else { return };
        let s = window.frame_duration_snapshot();
        let q = |h: &dyn Fn(f64) -> u64| format!("p50 {:.2} p95 {:.2} p99 {:.2}", h(0.5) as f64 / 1e6, h(0.95) as f64 / 1e6, h(0.99) as f64 / 1e6);
        let (d, i) = (&s.draw_duration_histogram, &s.present_interval_histogram);
        let pid = std::process::id().to_string();
        let sh = |cmd: &str| {
            let o = std::process::Command::new("/bin/sh").args(["-c", cmd]).output().unwrap();
            String::from_utf8_lossy(&o.stdout).trim().to_string()
        };
        let rss: u64 = sh(&format!("ps -o rss= -p {pid}")).parse().unwrap_or(0);
        println!(
            "{:8} startup {} ms | frames {} | draw ms: {} max {:.1} | present interval ms: {} max {:.1} | RSS {} MB | {} | refresh {:?} scale {}",
            b.name, b.startup_ms.unwrap_or(0), d.len(), q(&|x| d.value_at_quantile(x)), d.max() as f64 / 1e6,
            q(&|x| i.value_at_quantile(x)), i.max() as f64 / 1e6, rss / 1024,
            sh(&format!("footprint -p {pid} 2>/dev/null | grep -m1 -oE 'Footprint: [0-9.]+ [KMG]B'")),
            s.by_refresh_interval.iter().filter_map(|r| r.refresh_interval).collect::<Vec<_>>(), window.scale_factor(),
        );
        match b.name.as_str() {
            "idle" => println!("         khung hình vẽ thêm trong 5 s rảnh: {}", d.len() - b.idle_frames_at.unwrap_or(0)),
            "pdf" => {
                let p = self.pdf.read(cx);
                println!("         trang đã render {} | cache cao nhất {} MB", p.rendered, p.peak_bytes >> 20);
            }
            "stream" => println!("         độ dài Markdown {} KB", data::long_markdown().len() >> 10),
            _ => {}
        }
    }

    fn chat(&self, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .size_full()
            .flex()
            .flex_col()
            .gap_3()
            .child(
                div().flex_1().min_h_0().child(
                    // Ảnh từ xa trong Markdown là đường rò dữ liệu: không bao giờ tải.
                    TextView::new(&self.stream)
                        .image_source(|_| ImageSource::Custom(std::sync::Arc::new(|_, _| None)))
                        .selectable(true)
                        .size_full(),
                ),
            )
            .children(self.sent.iter().rev().take(4).rev().map(|t| {
                div().px_3().py_2().bg(cx.theme().secondary).child(t.clone())
            }))
            .child(Textarea::new(&self.composer).aria_label("Tin nhắn"))
    }
}

impl Render for Spike {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let animate = self.bench.as_ref().is_some_and(|b| b.name != "idle" || b.startup_ms.is_none());
        if animate {
            let this = cx.entity();
            window.on_next_frame(move |window, cx| this.update(cx, |t, cx| t.drive_bench(window, cx)));
        }
        let tab = |label: &'static str, t: Tab| {
            Button::new(label).label(label).when(self.tab == t, |b| b.outline()).on_click(cx.listener(move |this, _, _, cx| {
                this.tab = t;
                cx.notify();
            }))
        };
        let bar = div()
            .flex()
            .flex_wrap()
            .gap_2()
            .child(tab("Chat", Tab::Chat))
            .child(tab("10.000 tin", Tab::History))
            .child(tab("100.000 dòng", Tab::Table))
            .child(tab("PDF", Tab::Pdf))
            .child(Button::new("stream").label("Stream thử").on_click(cx.listener(|this, _, _, cx| this.start_stream(cx))))
            .child(Button::new("theme").label("Sáng/tối").on_click(cx.listener(|_, _, window, cx| {
                let next = if cx.theme().mode.is_dark() { ThemeMode::Light } else { ThemeMode::Dark };
                Theme::change(next, Some(window), cx);
            })))
            .children([1.0, 1.25, 1.5, 2.0].map(|s| {
                let label = format!("{}%", (s * 100.0) as u32);
                Button::new(SharedString::from(label.clone())).label(label).on_click(cx.listener(move |this, _, _, cx| this.set_scale(s, cx)))
            }));
        let body = match self.tab {
            Tab::Chat => self.chat(cx).into_any_element(),
            Tab::History => list(self.history.clone(), |ix, _, _| {
                div().p_3().child(TextView::markdown(("m", ix), data::message(ix)).selectable(true)).into_any_element()
            })
            .size_full()
            .into_any_element(),
            Tab::Table => DataTable::new(&self.table).into_any_element(),
            Tab::Pdf => self.pdf.clone().into_any_element(),
        };
        div()
            .size_full()
            .flex()
            .flex_col()
            .gap_3()
            .p_4()
            .bg(cx.theme().background)
            .text_color(cx.theme().foreground)
            .child(bar)
            .child(div().flex_1().min_h_0().child(body))
    }
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let bench = (args.first().map(String::as_str) == Some("--bench")).then(|| args.get(1).cloned().unwrap_or("idle".into()));
    gpui_kit::application().run(move |cx| {
        gpui_kit::init(cx);
        Theme::change(ThemeMode::Dark, None, cx);
        let options = WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(Bounds::centered(None, size(px(1200.), px(800.)), cx))),
            titlebar: Some(TitlebarOptions { title: Some("GPUI spike - dữ liệu test".into()), ..Default::default() }),
            ..Default::default()
        };
        let running = bench.clone();
        let window = gpui_kit::open_window(options, cx, move |window, cx| cx.new(|cx| Spike::new(bench, window, cx)));
        cx.spawn(async move |cx| {
            let (window, view) = window.await.expect("mở cửa sổ");
            let _ = cx.update(|cx| cx.activate(true));
            let Some(name) = running else { return };
            let secs = if name == "stream" { 14 } else { 8 };
            if name == "idle" {
                cx.background_executor().timer(Duration::from_secs(3)).await;
                let _ = window.update(cx, |_, window, cx| {
                    let frames = window.frame_duration_snapshot().draw_duration_histogram.len();
                    view.update(cx, |v, _| v.bench.as_mut().unwrap().idle_frames_at = Some(frames));
                });
                cx.background_executor().timer(Duration::from_secs(5)).await;
            } else {
                cx.background_executor().timer(Duration::from_secs(secs)).await;
            }
            let _ = window.update(cx, |_, window, cx| {
                view.read(cx).report(window, cx);
                cx.quit();
            });
        })
        .detach();
    });
}
