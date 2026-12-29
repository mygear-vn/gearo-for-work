use gfw_core::Paths;
use gfw_desktop::{design, shell};
use gpui_kit::prelude::*;
use gpui_kit::{Bounds, TitlebarOptions, WindowBounds, WindowOptions, px, size};

fn main() {
    if gfw_service::documents::main() || gfw_service::guard::main() {
        return;
    }
    let Some(paths) = Paths::standard() else {
        eprintln!("Không xác định được thư mục người dùng.");
        std::process::exit(1);
    };
    // Đo thời gian mở: `GEARO_WORK_TIMING=<mốc unix ms lúc gọi>`; chỉ in ra stderr.
    let timing: Option<u128> = std::env::var("GEARO_WORK_TIMING").ok().and_then(|v| v.parse().ok());
    gpui_kit::application().with_assets(gpui_kit::assets::Assets).run(move |cx| {
        gpui_kit::init(cx);
        design::install(cx);
        shell::bind_keys(cx);
        let store = shell::Store::start(paths, cx);

        let closing = store.clone();
        cx.on_app_quit(move |cx| {
            #[cfg(feature = "perf")]
            report(cx);
            // Ghi nốt câu trả lời dở và tắt engine trước khi tiến trình kết thúc.
            closing.update(cx, |s, _| s.shutdown());
            async {}
        })
        .detach();
        cx.on_window_closed(|cx, _| {
            if cx.windows().is_empty() {
                cx.quit();
            }
        })
        .detach();

        let options = WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(Bounds::centered(None, size(px(1200.), px(800.)), cx))),
            window_min_size: Some(size(px(760.), px(520.))),
            titlebar: Some(TitlebarOptions { title: Some("Gearo for Work".into()), ..Default::default() }),
            app_id: Some("vn.mygear.gearo-for-work".into()),
            ..Default::default()
        };
        let window =
            gpui_kit::open_window(options, cx, move |window, cx| cx.new(|cx| shell::Shell::new(store, window, cx)));
        cx.spawn(async move |cx| match window.await {
            Ok((window, _)) => {
                cx.update(|cx| cx.activate(true));
                if let Some(start) = timing {
                    let _ = window.update(cx, |_, window, _| {
                        window.on_next_frame(move |_, _| {
                            let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH);
                            eprintln!("startup_ms {}", now.map_or(0, |n| n.as_millis()).saturating_sub(start));
                        });
                    });
                }
            }
            Err(e) => {
                eprintln!("Không mở được cửa sổ: {e}");
                cx.update(|cx| cx.quit());
            }
        })
        .detach();
    });
}

/// Thời gian dựng khung hình của cả phiên, in khi thoát.
#[cfg(feature = "perf")]
fn report(cx: &mut gpui_kit::App) {
    for window in cx.windows() {
        let _ = window.update(cx, |_, window, _| {
            let s = window.frame_duration_snapshot();
            for (name, h) in [("draw", &s.draw_duration_histogram), ("interval", &s.present_interval_histogram)] {
                let ms = |q: f64| h.value_at_quantile(q) as f64 / 1e6;
                eprintln!(
                    "{name}_ms frames {} p50 {:.2} p95 {:.2} p99 {:.2} max {:.2}",
                    h.len(),
                    ms(0.5),
                    ms(0.95),
                    ms(0.99),
                    h.max() as f64 / 1e6
                );
            }
        });
    }
}
