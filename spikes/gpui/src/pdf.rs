//! Xem PDF: trang được render thành ảnh ở luồng nền, cache giới hạn theo dung lượng.

use gpui_kit::*;
use hayro::hayro_interpret::InterpreterSettings;
use hayro::hayro_syntax::Pdf;
use hayro::vello_cpu::color::palette::css::WHITE;
use hayro::{PixmapSettings, RenderCache, RenderSettings};
use std::collections::{HashSet, VecDeque};
use std::sync::Arc;

const BUDGET: usize = 64 << 20;
const MAX_IN_FLIGHT: usize = 3;
pub const PAGE: Size<f32> = Size { width: 595.0, height: 842.0 };

pub struct PdfView {
    pdf: Arc<Pdf>,
    cache: VecDeque<(usize, Arc<RenderImage>)>,
    bytes: usize,
    pub peak_bytes: usize,
    pub rendered: usize,
    in_flight: HashSet<usize>,
    pub scroll: UniformListScrollHandle,
}

impl PdfView {
    pub fn new(data: Vec<u8>) -> Self {
        Self {
            pdf: Arc::new(Pdf::new(data).expect("PDF test hợp lệ")),
            cache: VecDeque::new(),
            bytes: 0,
            peak_bytes: 0,
            rendered: 0,
            in_flight: HashSet::new(),
            scroll: UniformListScrollHandle::new(),
        }
    }

    fn page(&mut self, ix: usize, scale: f32, cx: &mut Context<Self>) -> Option<Arc<RenderImage>> {
        if let Some(at) = self.cache.iter().position(|(p, _)| *p == ix) {
            let hit = self.cache.remove(at)?;
            self.cache.push_back(hit.clone());
            return Some(hit.1);
        }
        if self.in_flight.len() < MAX_IN_FLIGHT && self.in_flight.insert(ix) {
            let pdf = self.pdf.clone();
            let work = cx.background_spawn(async move { render_page(&pdf, ix, scale) });
            cx.spawn(async move |this, cx| {
                let image = work.await;
                let _ = this.update(cx, |this, cx| {
                    this.in_flight.remove(&ix);
                    this.rendered += 1;
                    this.bytes += size_of_image(&image);
                    this.cache.push_back((ix, image));
                    while this.bytes > BUDGET {
                        let Some((_, old)) = this.cache.pop_front() else { break };
                        this.bytes -= size_of_image(&old);
                        cx.drop_image(old, None);
                    }
                    this.peak_bytes = this.peak_bytes.max(this.bytes);
                    cx.notify();
                });
            })
            .detach();
        }
        None
    }
}

fn size_of_image(i: &RenderImage) -> usize {
    i.as_bytes(0).map_or(0, <[u8]>::len)
}

fn render_page(pdf: &Pdf, ix: usize, scale: f32) -> Arc<RenderImage> {
    let map = hayro::render(
        &pdf.pages()[ix],
        &RenderCache::new(),
        &InterpreterSettings::default(),
        &RenderSettings::default(),
        &PixmapSettings { x_scale: scale, y_scale: scale, bg_color: WHITE },
    );
    let (w, h) = (u32::from(map.width()), u32::from(map.height()));
    let mut data = map.data_as_u8_slice().to_vec();
    // GPUI nhận BGRA. Nền trắng đục nên alpha nhân sẵn không ảnh hưởng.
    data.chunks_exact_mut(4).for_each(|p| p.swap(0, 2));
    let buffer = image::RgbaImage::from_raw(w, h, data).expect("đủ byte");
    Arc::new(RenderImage::new(vec![image::Frame::new(buffer)]))
}

impl Render for PdfView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let scale = window.scale_factor();
        uniform_list(
            "pdf",
            self.pdf.pages().len(),
            cx.processor(move |this: &mut Self, range: std::ops::Range<usize>, _, cx| {
                range
                    .map(|ix| {
                        let page = div().w(px(PAGE.width)).h(px(PAGE.height)).bg(white());
                        div().w_full().flex().justify_center().pb_4().child(match this.page(ix, scale, cx) {
                            Some(i) => page.child(img(i).size_full()),
                            None => page.text_color(black()).p_4().child(format!("Đang vẽ trang {}…", ix + 1)),
                        })
                    })
                    .collect::<Vec<_>>()
            }),
        )
        .track_scroll(&self.scroll)
        .size_full()
    }
}
