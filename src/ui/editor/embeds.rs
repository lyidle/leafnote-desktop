//! ListState virtualizes Markdown rows, but a single row may contain many
//! image references. Only construct controls, resolve paths and request pixels
//! for the portion of that row intersecting GPUI's current list clip.
use super::*;
use crate::ui::images::error_tooltip;
use crate::ui::popup::MenuHint as _;

const GAP: f32 = 4.;

impl Editor {
    fn picture_height(&self, at: u64) -> Pixels {
        self.picture_heights
            .get(&at)
            .copied()
            .unwrap_or(px(EMBED_HEIGHT))
    }

    pub(super) fn pictures_height(&self, pictures: &[media::Media]) -> Pixels {
        pictures.iter().fold(px(0.), |total, item| {
            total + self.picture_height(item.at) + px(2. * GAP)
        })
    }

    pub(super) fn visible_pictures(
        &mut self,
        index: usize,
        bounds: Bounds<Pixels>,
        ink: Ink,
        w: &mut Window,
        cx: &mut Cx,
    ) -> Vec<AnyElement> {
        let mut controls = Vec::new();
        let clip = w.content_mask().bounds;
        if !bounds.intersects(&clip) {
            return controls;
        }
        let settings = &self.session.read(cx).config;
        let allow = settings.allow_remote;
        let t = &settings.profiles[self.sticky as usize].typography;
        let doc = self.doc.read(cx);
        let Some(data) = &doc.data else {
            return controls;
        };
        let row = &data.outline.rows[index];
        let (left, right) = plan::image_insets(row, t);
        let x = px(plan::horizontal(left, bounds.size.width.into()));
        let width = bounds.size.width - x - px(plan::horizontal(right, bounds.size.width.into()));
        if width <= px(0.) {
            return controls;
        }
        let dir = doc.path.parent().unwrap_or(std::path::Path::new("."));
        let base = doc.slice.as_ref().map_or(0, |s| s.start.byte);
        let mut visible = Vec::new();
        let mut y = bounds.top() + px(GAP);
        for item in data.images_on(row.range.clone()) {
            if y >= clip.bottom() {
                break;
            }
            let height = self.picture_height(item.at);
            if y + height > clip.top() {
                let request = Request::embedded(
                    media::resolve(dir, &item.src),
                    width.into(),
                    clip.size.height.into(),
                    w.scale_factor(),
                );
                let origin = point(bounds.left() + x, y);
                visible.push((item.at, request, origin, height));
            }
            y += height + px(2. * GAP);
        }

        for (local, request, origin, height) in visible {
            let at = base + local;
            let picture = self.images.update(cx, |s, cx| s.get(request, allow, cx));
            let mut area = hit(format!("embed-{at}"), ink)
                .w(width)
                .h(height)
                .bg(rgb(ink.bg))
                .overflow_hidden();
            let measured = match picture {
                Picture::Loading => {
                    area = area.child(
                        label(tr("正在载入图片…"), 14., ink.sub)
                            .min_w_0()
                            .truncate(),
                    );
                    height
                }
                Picture::Error(err) => {
                    area = area
                        .child(
                            label(err.to_string(), 14., ink.sub)
                                .w_full()
                                .px(px(6.))
                                .text_center()
                                .line_height(px(20.))
                                .line_clamp(2),
                        )
                        .menu_hint(error_tooltip(err));
                    px(56.)
                }
                Picture::Ready(pic) => {
                    let size = pic.size(0);
                    area = area.child(img(pic).size_full().object_fit(ObjectFit::Contain));
                    px((size.height.0 as f32).clamp(52., EMBED_HEIGHT))
                }
            };
            // Preserve geometry when scrolling evicts pixels, or the note
            // folds and drops its entire cache. Never retain a texture here.
            if measured != height {
                self.picture_heights.insert(local, measured);
                w.request_animation_frame();
            }
            let mut element = area
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .on_click(cx.listener(move |_, _, _, cx| cx.emit(Action::Gallery(at))))
                .into_any_element();
            element.prepaint_as_root(
                origin,
                size(width, height).map(AvailableSpace::Definite),
                w,
                cx,
            );
            controls.push(element);
        }
        controls
    }
}
