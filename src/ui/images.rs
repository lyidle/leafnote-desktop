//! Per-window retention, process-wide single-flight decoding.
mod decoder;
mod pool;
use crate::{
    i18n::{Message, tf, tr},
    markdown::media::Source,
    storage::index::{self, Cancel},
};
use gpui_kit::{AnyView, App, Context, RenderImage, Window, component::tooltip::Tooltip};
use pool::Decoders;
use std::{collections::VecDeque, sync::Arc};

const CACHE_BYTES: usize = if cfg!(target_pointer_width = "32") {
    24
} else {
    32
} * 1024
    * 1024;
const THUMB: u32 = 144;
const EMBED: u32 = 960;
pub const EMBED_HEIGHT: f32 = 300.;
const LARGE: u32 = if cfg!(target_pointer_width = "32") {
    1792
} else {
    2304
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Purpose {
    Body,
    Thumbnail,
    Viewer,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Request {
    pub from: Source,
    pub side: u32,
    height: u32,
    pub turns: u8,
    purpose: Purpose,
}
impl Request {
    pub fn embedded(from: Source, width: f32, viewport: f32, scale: f32) -> Self {
        // The current viewport must fit the per-window budget, including a
        // partially visible image at either end. Short images need fewer
        // bytes in proportion to their actual height. Bucket resize events.
        let slots = (viewport / EMBED_HEIGHT).ceil().max(1.) + 2.;
        let limit = (CACHE_BYTES as f32 / (4. * slots)).sqrt() as u32;
        let requested = ((width.max(EMBED_HEIGHT) * scale / 128.).ceil() as u32) * 128;
        let side = requested.min(EMBED).min(limit / 64 * 64).max(128);
        Self {
            from,
            side,
            // Inline pictures are letterboxed in a 300 logical pixel row.
            // Keep full horizontal resolution for panoramas, but avoid
            // allocating square textures for portraits and large diagrams.
            height: side.min((EMBED_HEIGHT * scale).ceil().max(1.) as u32),
            turns: 0,
            purpose: Purpose::Body,
        }
    }
    pub fn thumbnail(from: Source) -> Self {
        Self {
            from,
            side: THUMB,
            height: THUMB,
            turns: 0,
            purpose: Purpose::Thumbnail,
        }
    }
    pub fn viewer(from: Source, available: f32, turns: u8) -> Self {
        let side = [512, 1024, 1536, LARGE]
            .into_iter()
            .find(|&n| n as f32 >= available)
            .unwrap_or(LARGE);
        Self {
            from,
            side,
            height: side,
            turns: turns % 4,
            purpose: Purpose::Viewer,
        }
    }
    fn is_viewer(&self) -> bool {
        self.purpose == Purpose::Viewer
    }
    fn fits(&self, target: &Self) -> bool {
        self.side >= target.side && self.height >= target.height
    }
    fn covers(&self, pic: &RenderImage, target: &Self) -> bool {
        let size = pic.size(0);
        // Only an image strictly inside both bounds is known to be the
        // original bitmap. A height-limited preview cannot stand in for it.
        self.fits(target)
            || ((size.width.0 as u32) < self.side && (size.height.0 as u32) < self.height)
    }
}

#[derive(Clone)]
pub enum Picture {
    Loading,
    Ready(Arc<RenderImage>),
    Error(Message),
}

// A tooltip can outlive the frame that opened it. Translate on each tooltip render.
pub(super) fn error_tooltip(message: Message) -> impl Fn(&mut Window, &mut App) -> AnyView {
    move |w, cx| {
        let message = message.clone();
        Tooltip::element(move |_, _| message.to_string()).build(w, cx)
    }
}

impl Picture {
    fn bytes(&self) -> usize {
        if let Self::Ready(data) = self {
            data.as_bytes(0).map_or(0, <[u8]>::len)
        } else {
            0
        }
    }
    fn release(self, cx: &mut App) {
        if let Self::Ready(data) = self {
            cx.drop_image(data, None)
        }
    }
}

#[derive(Default)]
pub struct Images {
    entries: VecDeque<(Request, Picture)>,
    pending: VecDeque<Request>,
    active: Vec<(Request, Cancel)>,
    bytes: usize,
}
impl Images {
    pub fn new(cx: &mut Context<Self>) -> Self {
        cx.on_release(|s, cx| s.clear(cx)).detach();
        Self::default()
    }
    pub fn usage(&self) -> u64 {
        self.bytes as u64
    }
    pub fn inventory(&self) -> Vec<String> {
        use crate::storage::index::size_label;
        let decoded = self.entries.iter().filter(|e| e.1.bytes() > 0).count();
        let mut lines = vec![tf(
            "本窗口已解码 {0} 张图片，正在加载 {1} 张，等待 {2} 张",
            &[&decoded, &self.active.len(), &self.pending.len()],
        )];
        for (key, image) in self.entries.iter().rev() {
            let bytes = image.bytes();
            if bytes == 0 {
                continue;
            }
            let kind = match key.purpose {
                Purpose::Thumbnail => tr("缩略图"),
                Purpose::Body => tr("正文图"),
                Purpose::Viewer => tr("查看器"),
            };
            let name = match &key.from {
                Source::Local(path) => path
                    .file_name()
                    .unwrap_or_default()
                    .to_string_lossy()
                    .into_owned(),
                Source::Remote(url) => url::Url::parse(url)
                    .ok()
                    .and_then(|url| url.host_str().map(str::to_owned))
                    .unwrap_or_else(|| tr("网络图片").into()),
                Source::Unavailable => continue,
            };
            lines.push(tf(
                "{0}  ·  {1}  ·  {2}",
                &[&kind, &size_label(bytes as u64), &name],
            ));
        }
        lines
    }
    pub fn invalidate(&mut self, cx: &mut App) {
        cx.default_global::<Decoders>().invalidate();
        self.clear(cx);
    }
    pub(super) fn retry(&mut self, source: &Source) {
        // Errors own no pixels. Keep successful decodes and unrelated work in flight.
        self.entries
            .retain(|(key, picture)| &key.from != source || !matches!(picture, Picture::Error(_)));
    }
    pub fn clear(&mut self, cx: &mut App) {
        for (_, token) in &self.active {
            index::cancel(token);
        }
        self.pending.clear();
        self.bytes = 0;
        for (_, item) in self.entries.drain(..) {
            item.release(cx);
        }
    }
    pub fn trim_gallery(&mut self, cx: &mut App) {
        for (r, token) in &self.active {
            if r.purpose != Purpose::Body {
                index::cancel(token);
            }
        }
        self.pending.retain(|r| r.purpose == Purpose::Body);
        let mut keep = VecDeque::new();
        for (key, picture) in self.entries.drain(..) {
            if key.purpose == Purpose::Body {
                keep.push_back((key, picture));
            } else {
                self.bytes -= picture.bytes();
                picture.release(cx);
            }
        }
        self.entries = keep;
    }
    pub fn get(&mut self, key: Request, allow_remote: bool, cx: &mut Context<Self>) -> Picture {
        if matches!(key.from, Source::Remote(_)) && !allow_remote {
            return Picture::Error(Message::new("网络图片已关闭，可在设置中开启"));
        }
        // A small original fits every view. Do not decode a second copy just
        // because the viewer requested a larger bounding box.
        if let Some(pos) = self.entries.iter().rposition(|(k, p)| {
            *k == key
                || (k.from == key.from
                    && k.turns == key.turns
                    && matches!(p, Picture::Ready(data) if k.covers(data, &key)))
        }) {
            let item = self.entries.remove(pos).unwrap();
            let image = item.1.clone();
            self.entries.push_back(item);
            return image;
        }
        let covers = |r: &Request| {
            r.from == key.from
                && r.turns == key.turns
                && (r.fits(&key) || r.purpose == Purpose::Body)
        };
        if self
            .active
            .iter()
            .any(|(r, abort)| !index::cancelled(abort) && covers(r))
            || self.pending.iter().any(covers)
        {
            return Picture::Loading;
        }
        if key.is_viewer() {
            // Only one full-size picture can be in the foreground.
            for (active, kill) in &self.active {
                if active.is_viewer() {
                    index::cancel(kill);
                }
            }
            self.pending.retain(|r| !r.is_viewer());
            self.pending.push_front(key);
        } else {
            if self.pending.len() >= 40 {
                self.pending.pop_back();
            }
            self.pending.push_back(key);
        }
        self.pump(cx);
        Picture::Loading
    }
    fn pump(&mut self, cx: &mut Context<Self>) {
        while self.active.len() < 2
            && let Some(key) = self.pending.pop_front()
        {
            let token = Cancel::default();
            self.active.push((key.clone(), token.clone()));
            let job = cx.default_global::<Decoders>().job(&key);
            cx.spawn(async move |this, cx| {
                let picture = cx
                    .background_executor()
                    .spawn(job.load(key.clone(), token.clone()))
                    .await;
                let _ = this.update(cx, |s, cx| {
                    s.active.retain(|(_, active)| !Arc::ptr_eq(active, &token));
                    if !index::cancelled(&token) {
                        if key.is_viewer() {
                            // Rotation and zoom temporarily borrow the previous pixels.
                            // Release that atlas entry once the replacement is ready.
                            while let Some(pos) = s.entries.iter().position(|(r, _)| r.is_viewer())
                            {
                                let (_, old) = s.entries.remove(pos).unwrap();
                                s.bytes -= old.bytes();
                                old.release(cx);
                            }
                        }
                        s.bytes += picture.bytes();
                        s.entries.push_back((key, picture));
                        while (s.entries.len() > 160 || s.bytes > CACHE_BYTES)
                            && s.entries.len() > 1
                        {
                            let (_, old) = s.entries.pop_front().unwrap();
                            s.bytes -= old.bytes();
                            old.release(cx);
                        }
                        cx.notify();
                    }
                    s.pump(cx);
                });
            })
            .detach();
        }
    }
    #[cfg(test)]
    pub fn first_pixels(&self) -> Option<Arc<RenderImage>> {
        self.entries.iter().find_map(|(_, pic)| match pic {
            Picture::Ready(image) => Some(image.clone()),
            _ => None,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::{CACHE_BYTES, EMBED_HEIGHT, Images, Picture, Purpose, Request, Source, decoder};
    use crate::i18n::{Message, tr};
    use gpui_kit::RenderImage;
    use std::sync::Arc;

    #[test]
    fn decode_errors_keep_typed_messages_for_later_rendering() {
        for (bytes, key) in [
            (b"\xff".as_slice(), "SVG 文件格式无效"),
            (b"<!ENTITY".as_slice(), "不支持带实体声明的 SVG"),
        ] {
            let error = decoder::vector(bytes, 144, 144).unwrap_err();
            assert!(error.is::<Message>());
            assert_eq!(Message::from_error(&error).to_string(), tr(key));
        }
    }

    #[test]
    fn retry_only_removes_failed_variants_of_the_selected_source() {
        let source = Source::Local("one.png".into());
        let frame = image::Frame::new(image::RgbaImage::new(1, 1));
        let pixels = Arc::new(RenderImage::new([frame]));
        let ready = Picture::Ready(pixels.clone());
        let failed = Picture::Error(Message::new("无法解码图片"));
        let mut cache = Images {
            bytes: ready.bytes(),
            ..Default::default()
        };
        cache.entries.extend([
            (Request::thumbnail(source.clone()), ready),
            (Request::viewer(source.clone(), 800., 0), failed.clone()),
            (
                Request::embedded(source.clone(), 400., 600., 1.),
                failed.clone(),
            ),
            (Request::thumbnail(Source::Unavailable), failed),
        ]);
        cache.retry(&source);
        assert_eq!(cache.entries.len(), 2);
        assert!(Arc::ptr_eq(&cache.first_pixels().unwrap(), &pixels));
        assert_eq!(cache.usage(), 4);
        assert_eq!(cache.entries[1].0.from, Source::Unavailable);
    }

    #[test]
    fn embedded_images_fit_a_tall_viewport_and_keep_a_separate_role() {
        for h in [360., 1080., 2160., 4320., 7680.] {
            let req = Request::embedded(Source::Unavailable, 2000., h, 2.);
            let visible = (h / EMBED_HEIGHT).ceil() as usize + 2;
            assert!(visible * 4 * (req.side as usize).pow(2) <= CACHE_BYTES);
            assert!(!req.is_viewer());
        }
        let small = Request::embedded(Source::Unavailable, 480., 600., 1.);
        assert_eq!(small.side, 512);
        assert_ne!(small, Request::viewer(Source::Unavailable, 480., 0));
    }
    #[test]
    fn vector_images_are_bounded_and_do_not_load_linked_files() -> anyhow::Result<()> {
        let source=br#"<svg xmlns="http://www.w3.org/2000/svg" width="240" height="120"><rect width="100" height="80" fill="blue"/><image href="file:///unrelated.png" width="100" height="100"/></svg>"#;
        let raster = decoder::vector(source, 144, 144)?;
        assert_eq!((raster.width(), raster.height()), (144, 72));
        assert_eq!(raster.into_rgba8().get_pixel(5, 5).0, [0, 0, 255, 255]);
        Ok(())
    }
    #[test]
    fn inline_pixels_follow_row_height_but_gallery_keeps_resolution() -> anyhow::Result<()> {
        let tmp = tempfile::tempdir()?;
        let svg = tmp.path().join("diagram.svg");
        std::fs::write(
            &svg,
            r#"<svg xmlns="http://www.w3.org/2000/svg" width="960" height="960"/>"#,
        )?;
        let source = Source::Local(svg);
        let inline = Request::embedded(source.clone(), 1100., 800., 1.25);
        let pic = decoder::decode(&inline, &Default::default())?;
        assert_eq!(pic.as_bytes(0).unwrap().len(), 375 * 375 * 4);
        let viewer = Request::viewer(source.clone(), 960., 1);
        assert!(!inline.covers(&pic, &viewer));
        assert!(inline.covers(&pic, &Request::thumbnail(source)));
        let pic = decoder::decode(&viewer, &Default::default())?;
        assert_eq!(pic.size(0).height.0, 1024);
        let wide = decoder::vector(
            br#"<svg xmlns="http://www.w3.org/2000/svg" width="3000" height="500"/>"#,
            inline.side,
            inline.height,
        )?;
        assert_eq!((wide.width(), wide.height()), (960, 160));
        Ok(())
    }
    #[test]
    fn thumbnails_resize_turn_and_preserve_channels() -> anyhow::Result<()> {
        let tmp = tempfile::tempdir()?;
        let path = tmp.path().join("one.png");
        image::RgbaImage::from_pixel(500, 200, image::Rgba([12, 40, 219, 255])).save(&path)?;
        let img = decoder::decode(
            &Request {
                from: Source::Local(path),
                side: 100,
                height: 100,
                turns: 1,
                purpose: Purpose::Viewer,
            },
            &Default::default(),
        )?;
        assert_eq!(img.size(0).width.0, 40);
        assert_eq!(img.size(0).height.0, 100);
        assert_eq!(&img.as_bytes(0).unwrap()[..4], &[219, 40, 12, 255]);
        Ok(())
    }
}
