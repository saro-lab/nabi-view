use super::*;

pub(super) struct ChromeLayout {
    pub canvas: Rect,
    pub thumbnails: Rect,
    pub status: Rect,
    pub side_rails: bool,
}

impl ChromeLayout {
    fn new(screen: Rect, native_toolbar: bool, top_height: f32) -> Self {
        let top = (screen.top() + top_height).min(screen.bottom());
        let body = Rect::from_min_max(egui::pos2(screen.left(), top), screen.max);
        if crate::app::is_mobile() && screen.width() > screen.height() {
            let rail_width = THUMBNAIL_BAR_HEIGHT.min(body.width() / 3.);
            let mut canvas = body;
            canvas.min.x += rail_width;
            if !native_toolbar {
                canvas.max.x -= rail_width;
            }
            Self {
                canvas,
                thumbnails: Rect::from_min_max(body.min, canvas.left_bottom()),
                status: Rect::from_min_max(canvas.right_top(), body.max),
                side_rails: true,
            }
        } else {
            let mut canvas = body;
            let status_height = if native_toolbar {
                0.
            } else {
                STATUS_BAR_HEIGHT
            };
            let status_top = (screen.bottom() - status_height).max(top);
            canvas.max.y = (status_top - THUMBNAIL_BAR_HEIGHT).max(top);
            let status = Rect::from_min_max(egui::pos2(screen.left(), status_top), screen.max);
            Self {
                canvas,
                thumbnails: Rect::from_min_max(canvas.left_bottom(), status.right_top()),
                status,
                side_rails: false,
            }
        }
    }
}

impl Viewer {
    pub(super) fn chrome_layout(&self, screen: Rect, ctx: &egui::Context) -> ChromeLayout {
        let mut layout = ChromeLayout::new(screen, self.native_toolbar, top_bar_height(ctx));
        if layout.side_rails {
            let third = screen.width() / 3.;
            let fit = |nominal: Rect, left: bool| {
                let visible = self.unobstructed_rect(nominal);
                if visible.width() >= nominal.width() {
                    return visible;
                }
                let mut corridor = nominal;
                if left {
                    corridor.max.x = screen.left() + third;
                } else {
                    corridor.min.x = screen.right() - third;
                }
                let mut moved = self.unobstructed_rect(corridor);
                let width = nominal.width().min(moved.width());
                if left {
                    moved.max.x = moved.left() + width;
                } else {
                    moved.min.x = moved.right() - width;
                }
                if moved.width() > visible.width() && moved.area() >= visible.area() {
                    moved
                } else {
                    visible
                }
            };
            layout.thumbnails = fit(layout.thumbnails, true);
            if !self.native_toolbar {
                layout.status = fit(layout.status, false);
            }
            layout.canvas.min.x = layout.canvas.left().max(layout.thumbnails.right());
            layout.canvas.max.x = layout.canvas.right().min(layout.status.left());
        } else {
            layout.thumbnails = self.unobstructed_rect(layout.thumbnails);
            layout.status = self.unobstructed_rect(layout.status);
        }
        layout.canvas = self.unobstructed_rect(layout.canvas);
        layout
    }
}

#[derive(Default)]
pub(super) struct ThumbnailViewport {
    pub visible: std::ops::Range<usize>,
    pub side_anchor: Option<(std::ops::RangeInclusive<usize>, PathBuf)>,
    pub scroll_offset: f32,
    pub height: f32,
}
