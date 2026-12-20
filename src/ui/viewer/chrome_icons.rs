use super::{
    ACCENT, HOVER, INK, MUTED, NARROW_WIDTH, SELECTION_FILL, TITLE_BUTTON_WIDTH, TOUCH_TARGET,
    egui, focus_ring, tr,
};
use egui::emath::GuiRounding as _;

pub(super) fn heading(ui: &mut egui::Ui, icon: &str, text: egui::RichText) {
    let (rect, _) = ui.allocate_exact_size(egui::vec2(28., 24.), egui::Sense::hover());
    paint(ui.painter(), rect.center(), icon, INK, false);
    ui.heading(text.color(MUTED));
}

pub(super) fn button_with_shortcut(
    ui: &mut egui::Ui,
    name: &str,
    label: &str,
    active: bool,
    keys: &str,
) -> egui::Response {
    let size = size(ui);
    sized_button(ui, name, label, active, keys, size)
}

pub(super) fn size(ui: &egui::Ui) -> f32 {
    if crate::app::is_mobile() {
        TOUCH_TARGET
    } else if ui.ctx().viewport_rect().width() < NARROW_WIDTH {
        28.
    } else {
        32.
    }
}

pub(super) fn sized_button(
    ui: &mut egui::Ui,
    name: &str,
    label: &str,
    active: bool,
    keys: &str,
    size: f32,
) -> egui::Response {
    let (_, rect) = ui.allocate_space(egui::Vec2::splat(size));
    draw_button(ui, name, label, active, keys, rect, false)
}

pub(super) fn standard_title_size() -> f32 {
    if crate::app::is_mobile() {
        TOUCH_TARGET
    } else {
        TITLE_BUTTON_WIDTH
    }
}

pub(super) fn standard_title_button(
    ui: &mut egui::Ui,
    name: &str,
    label: &str,
    active: bool,
    keys: &str,
) -> egui::Response {
    sized_button(ui, name, label, active, keys, standard_title_size())
}

pub(super) fn compact_title_button(
    ui: &mut egui::Ui,
    name: &str,
    label: &str,
    active: bool,
    keys: &str,
) -> egui::Response {
    let width = TITLE_BUTTON_WIDTH / ui.ctx().zoom_factor();
    let (_, rect) = ui.allocate_space(egui::vec2(width, ui.max_rect().height()));
    draw_button(ui, name, label, active, keys, rect, true)
}

fn draw_button(
    ui: &egui::Ui,
    name: &str,
    label: &str,
    active: bool,
    keys: &str,
    rect: egui::Rect,
    compact: bool,
) -> egui::Response {
    let response = ui.interact(
        rect,
        egui::Id::unique((
            "titlebar",
            if name.starts_with("spread") {
                "spread"
            } else if name.starts_with("orientation") {
                "orientation"
            } else if name == "settings-back" {
                "settings-close"
            } else {
                name
            },
        )),
        egui::Sense::click(),
    );
    response
        .widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, true, active, tr(label)));
    let rect = if compact {
        let size = (24. / ui.ctx().zoom_factor()).min(rect.height());
        egui::Rect::from_center_size(rect.center(), egui::Vec2::splat(size))
    } else {
        rect
    };
    let painter = ui.painter();
    let color = match (active, name) {
        (true, "pin") => INK,
        (true, _) => ACCENT,
        (false, _) => MUTED,
    };
    if active || response.hovered() || response.has_focus() {
        painter.rect_filled(
            rect,
            6.,
            if active && name != "pin" {
                SELECTION_FILL
            } else {
                HOVER
            },
        );
    }
    if response.has_focus() {
        focus_ring(painter, rect);
    }
    if compact {
        let layer = ui.layer_id();
        let first = ui.ctx().graphics_mut(|g| g.entry(layer).next_idx());
        paint(painter, rect.center(), name, color, active);
        let height = 12. / ui.ctx().zoom_factor();
        ui.ctx().graphics_mut(|g| {
            let list = g.entry(layer);
            let mut bounds = egui::Rect::NOTHING;
            for entry in list.all_entries().skip(first.0) {
                bounds |= entry.shape.visual_bounding_rect();
            }
            if bounds.is_positive() {
                let scale = height / bounds.height();
                let offset = rect.center().to_vec2() - bounds.center().to_vec2() * scale;
                let transform = egui::emath::TSTransform::new(offset, scale);
                for i in first.0..list.next_idx().0 {
                    list.mutate_shape(egui::layers::ShapeIdx(i), |entry| {
                        entry.shape.transform(transform)
                    });
                }
            }
        });
    } else {
        paint(painter, rect.center(), name, color, active);
    }
    tooltip(response, label, keys)
}

#[cfg(any(windows, test))]
pub(super) fn window_button(
    ui: &mut egui::Ui,
    rect: egui::Rect,
    name: &str,
    keys: &str,
) -> egui::Response {
    let response = ui.interact(
        rect,
        egui::Id::unique(("titlebar", name)),
        egui::Sense::click(),
    );
    let label = super::command_label(if name == "close" {
        "close-window"
    } else {
        name
    });
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, tr(label)));
    let painter = ui.painter();
    let background = match (response.hovered(), name) {
        (true, "close") => egui::Color32::from_rgb(196, 43, 28),
        (true, _) => HOVER,
        _ => super::BAR,
    };
    if response.hovered() {
        painter.rect_filled(rect, 0., background);
    }
    if response.has_focus() {
        focus_ring(painter, rect);
    }

    let scale = painter.pixels_per_point();
    let zoom = ui.ctx().zoom_factor();
    let width = (scale / zoom).round().max(1.) / scale;
    let stroke = egui::Stroke::new(width, INK);
    let size = egui::Vec2::splat((10. * scale / zoom).round() / scale);
    let glyph =
        egui::Rect::from_min_size((rect.center() - size * 0.5).round_to_pixels(scale), size);
    match name {
        "minimize" => {
            let min =
                egui::pos2(glyph.left(), rect.center().y - width * 0.5).round_to_pixels(scale);
            let line = egui::Rect::from_min_size(min, egui::vec2(size.x, width));
            painter.rect_filled(line, 0., INK);
        }
        "maximize" if ui.input(|i| i.viewport().maximized == Some(true)) => {
            let offset = (2. * scale / zoom).round() / scale;
            let mut back = glyph;
            back.min.x += offset;
            back.max.y -= offset;
            let front = back.translate(egui::vec2(-offset, offset));
            painter.rect_stroke(back, 0., stroke, egui::StrokeKind::Inside);
            painter.rect(front, 0., background, stroke, egui::StrokeKind::Inside);
        }
        "maximize" => {
            painter.rect_stroke(glyph, 0., stroke, egui::StrokeKind::Inside);
        }
        "close" => {
            let cross = glyph.shrink(width * 0.5);
            painter.line_segment([cross.left_top(), cross.right_bottom()], stroke);
            painter.line_segment([cross.right_top(), cross.left_bottom()], stroke);
        }
        _ => unreachable!(),
    }
    tooltip(response, label, keys)
}

pub(super) fn tooltip(response: egui::Response, label: &str, keys: &str) -> egui::Response {
    response.on_hover_ui(|ui| {
        widen_tooltip(ui);
        ui.label(tr(label));
        if !keys.is_empty() {
            ui.label(egui::RichText::new(keys).size(11.).weak());
        }
    })
}

pub(super) trait HoverText {
    fn hover_text(self, text: impl AsRef<str>) -> Self;
}

impl HoverText for egui::Response {
    fn hover_text(self, text: impl AsRef<str>) -> Self {
        self.on_hover_ui(|ui| {
            widen_tooltip(ui);
            ui.label(text.as_ref());
        })
    }
}

fn widen_tooltip(ui: &mut egui::Ui) {
    let margin = ui.style().spacing.menu_margin.sum().x + 16.;
    ui.set_max_width((ui.ctx().viewport_rect().width() - margin).clamp(80., 720.));
}

type Point = (f32, f32);

#[derive(Clone, Copy)]
struct Glyph<'a> {
    painter: &'a egui::Painter,
    center: egui::Pos2,
    stroke: egui::Stroke,
    x: egui::Vec2,
    y: egui::Vec2,
}

impl Glyph<'_> {
    fn at(self, (x, y): Point) -> egui::Pos2 {
        self.center + self.x * x + self.y * y
    }

    fn mirrored(self) -> Self {
        Self { x: -self.x, ..self }
    }

    fn transposed(self) -> Self {
        Self {
            x: self.y,
            y: self.x,
            ..self
        }
    }

    fn half_turn(self) -> Self {
        Self {
            x: -self.x,
            y: -self.y,
            ..self
        }
    }

    fn dot(self, at: Point, radius: f32) {
        self.painter
            .circle_filled(self.at(at), radius, self.stroke.color);
    }

    fn circle(self, at: Point, radius: f32) {
        self.painter.circle_stroke(self.at(at), radius, self.stroke);
    }

    fn rect(self, from: Point, to: Point, radius: u8) {
        let rect = egui::Rect::from_two_pos(self.at(from), self.at(to));
        self.painter.add(
            egui::epaint::RectShape::stroke(rect, radius, self.stroke, egui::StrokeKind::Middle)
                .with_round_to_pixels(false),
        );
    }

    fn open_stroke(self, points: Vec<egui::Pos2>) {
        for &end in [points.first().unwrap(), points.last().unwrap()] {
            self.painter
                .circle_filled(end, self.stroke.width / 2., self.stroke.color);
        }
        self.painter.add(egui::Shape::line(points, self.stroke));
    }

    fn line(self, from: Point, to: Point) {
        self.open_stroke(vec![self.at(from), self.at(to)]);
    }

    fn contour(self, points: &[Point], closed: bool) {
        let mut path = Vec::with_capacity(points.len() * 5);
        for (index, &point) in points.iter().enumerate() {
            let corner = self.at(point);
            if !closed && (index == 0 || index + 1 == points.len()) {
                path.push(corner);
                continue;
            }
            let incoming = self.at(points[(index + points.len() - 1) % points.len()]) - corner;
            let outgoing = self.at(points[(index + 1) % points.len()]) - corner;
            let inset = 1.5_f32
                .min(incoming.length() * 0.4)
                .min(outgoing.length() * 0.4);
            let a = corner + incoming.normalized() * inset;
            let b = corner + outgoing.normalized() * inset;
            for t in [0., 0.25, 0.5, 0.75, 1.] {
                path.push(a.lerp(corner, t).lerp(corner.lerp(b, t), t));
            }
        }
        if closed {
            self.painter
                .add(egui::Shape::closed_line(path, self.stroke));
        } else {
            self.open_stroke(path);
        }
    }

    fn path(self, points: &[Point]) {
        self.contour(points, false);
    }

    fn outline(self, points: &[Point]) {
        self.contour(points, true);
    }

    fn arc(self, (x, y): Point, radius: f32, start: f32, end: f32) {
        let steps = ((end - start).abs() / 12.).ceil() as usize;
        let points = (0..=steps)
            .map(|step| {
                let angle = (start + (end - start) * step as f32 / steps as f32).to_radians();
                self.at((x + radius * angle.cos(), y + radius * angle.sin()))
            })
            .collect();
        self.open_stroke(points);
    }

    fn arrowhead(self, tip: Point, a: Point, b: Point) {
        self.line(a, tip);
        self.line(tip, b);
    }

    fn folder(self, name: &str) {
        let left = (-8.75, 7.);
        let top = (-8.75, -7.);
        let tab = (-3.25, -7.);
        let shoulder = (-0.5, -4.5);
        match name {
            "open" => {
                self.path(&[left, top, tab, shoulder, (7.5, -4.5), (7.5, -0.5)]);
                self.outline(&[left, (-5.75, -0.5), (9.25, -0.5), (6.5, 7.)]);
            }
            "reveal" | "move" => {
                self.path(&[
                    (-1.75, 7.),
                    left,
                    top,
                    tab,
                    shoulder,
                    (7.5, -4.5),
                    (7.5, -2.),
                ]);
                if name == "reveal" {
                    self.circle((3., 2.25), 3.25);
                    self.line((5.4, 4.65), (9., 8.25));
                } else {
                    self.line((-1.5, 3.), (9., 3.));
                    self.arrowhead((9., 3.), (5.5, -0.5), (5.5, 6.5));
                }
            }
            _ => {
                self.outline(&[left, top, tab, shoulder, (8.75, -4.5), (8.75, 7.)]);
                self.line((-5.5, -1.), (5.5, -1.));
            }
        }
    }

    fn frame_corners(self) {
        for x in [-1., 1.] {
            for y in [-1., 1.] {
                self.path(&[(4.75 * x, 8.5 * y), (8.5 * x, 8.5 * y), (8.5 * x, 4.75 * y)]);
            }
        }
    }
}

pub(super) fn paint(
    painter: &egui::Painter,
    center: egui::Pos2,
    name: &str,
    color: egui::Color32,
    active: bool,
) {
    let g = Glyph {
        painter,
        center: center.round_to_pixels(painter.pixels_per_point()),
        stroke: egui::Stroke::new(1.6, color),
        x: egui::Vec2::X,
        y: egui::Vec2::Y,
    };
    match name {
        "open" | "folder" | "workflow-browse" | "move-browse" | "library-folder" | "move"
        | "reveal" => g.folder(name),
        "library-open" => {
            g.rect((-8.75, -7.75), (8.75, 7.75), 3);
            g.dot((3.75, -3.), 1.45);
            g.path(&[
                (-8.25, 4.5),
                (-3., -0.75),
                (1.75, 4.),
                (4., 1.75),
                (8.25, 6.),
            ]);
        }
        "workflow-save" | "share" => {
            let download = name == "workflow-save";
            let rim = if download { 3.25 } else { -1.5 };
            g.path(&[(-7.5, rim), (-7.5, 8.), (7.5, 8.), (7.5, rim)]);
            if download {
                g.line((0., -8.), (0., 2.25));
                g.arrowhead((0., 2.25), (-3.5, -1.25), (3.5, -1.25));
            } else {
                g.line((0., 2.5), (0., -8.));
                g.arrowhead((0., -8.), (-3.5, -4.5), (3.5, -4.5));
            }
        }
        "bookmark" => {
            g.outline(&[
                (-6.25, -8.5),
                (6.25, -8.5),
                (6.25, 8.5),
                (0., 4.75),
                (-6.25, 8.5),
            ]);
        }
        "convert-images" => {
            g.rect((-8.75, -8.25), (3.25, 4.25), 2);
            g.path(&[(-8., 1.), (-4.5, -2.5), (-1., 1.)]);
            g.line((-0.75, 6.25), (9., 6.25));
            g.arrowhead((9., 6.25), (5.75, 3.), (5.75, 9.5));
        }
        "rename" | "normalize-names" => {
            g.outline(&[
                (-8., 7.75),
                (-7., 2.75),
                (4.25, -8.5),
                (8.25, -4.5),
                (-3., 6.75),
            ]);
            g.line((1.75, -5.75), (5.75, -1.75));
        }
        "new-window" | "maximize" => {
            g.rect((-8.75, -7.5), (8.75, 7.5), 3);
            g.line((-8.5, -3.), (8.5, -3.));
            if name == "new-window" {
                g.line((-2.5, 2.25), (2.5, 2.25));
                g.line((0., -0.25), (0., 4.75));
            }
        }
        "ai-workflow" => {
            g.rect((-10., -8.), (10., 8.), 3);
            g.line((-5.2, 3.2), (-2.6, -3.2));
            g.line((-2.6, -3.2), (0., 3.2));
            g.line((-4.25, 0.91), (-0.95, 0.91));
            g.line((3.83, -3.2), (3.83, 3.2));
            for y in [-3.2, 3.2] {
                g.line((2.46, y), (5.2, y));
            }
        }
        "metadata" => {
            g.circle((0., 0.), 8.25);
            g.dot((0., -3.75), 1.);
            g.line((0., -0.25), (0., 4.));
        }
        "fit" | "fill" | "width" | "height" | "actual" | "fullscreen" => {
            g.frame_corners();
            match name {
                "fit" => g.rect((-4., -5.5), (4., 5.5), 1),
                "fill" => {
                    for side in [g, g.half_turn()] {
                        side.line((1.25, -1.25), (5.25, -5.25));
                        side.path(&[(2.25, -5.25), (5.25, -5.25), (5.25, -2.25)]);
                    }
                }
                "width" | "height" => {
                    let axis = if name == "height" { g.transposed() } else { g };
                    axis.line((-6.5, 0.), (6.5, 0.));
                    for side in [axis, axis.mirrored()] {
                        side.arrowhead((6.5, 0.), (3.75, -2.75), (3.75, 2.75));
                    }
                }
                "actual" => {
                    for x in [-3.5, 5.5] {
                        g.path(&[(x - 2., -1.75), (x, -3.5), (x, 3.5)]);
                    }
                    for y in [-1.75, 1.75] {
                        g.dot((0., y), 0.85);
                    }
                }
                _ => {}
            }
        }
        "rotate-left" | "rotate-right" => {
            let direction = if name == "rotate-left" {
                g.mirrored()
            } else {
                g
            };
            direction.arc((0., 0.), 7.5, 78., 354.);
            direction.arrowhead((7.5, 0.), (3.75, -2.75), (9.25, -4.5));
        }
        "flip-horizontal" | "flip-vertical" => {
            let axis = if name == "flip-vertical" {
                g.transposed()
            } else {
                g
            };
            for y in [-7.5, -1., 5.5] {
                axis.line((0., y), (0., y + 2.));
            }
            for side in [axis, axis.mirrored()] {
                side.outline(&[(3.25, -5.75), (8.75, 5.75), (3.25, 5.75)]);
            }
        }
        "check" | "select-all" | "clear-selection" | "close-all" => {
            let stack = matches!(name, "select-all" | "close-all");
            let (offset, half) = if stack { (1.75, 7.) } else { (0., 8.) };
            if stack {
                g.path(&[(-8.75, 3.5), (-8.75, -8.75), (3.5, -8.75)]);
            }
            g.rect(
                (offset - half, offset - half),
                (offset + half, offset + half),
                2,
            );
            if matches!(name, "close-all" | "clear-selection") {
                for x in [-3., 3.] {
                    g.line((offset - x, offset - 3.), (offset + x, offset + 3.));
                }
            } else {
                g.path(&[
                    (offset - 4., offset),
                    (offset - 1.25, offset + 2.75),
                    (offset + 4., offset - 2.75),
                ]);
            }
        }
        "trash" | "move-history-clear" | "move-history-remove" => {
            g.line((-8., -4.75), (8., -4.75));
            g.path(&[(-3.25, -5.), (-2.5, -8.25), (2.5, -8.25), (3.25, -5.)]);
            g.path(&[(-6.25, -4.5), (-5.5, 8.25), (5.5, 8.25), (6.25, -4.5)]);
            for x in [-2., 2.] {
                g.line((x, -1.5), (x, 4.75));
            }
        }
        "undo-trash" => {
            g.arrowhead((-8.5, -2.75), (-4., -7.25), (-4., 1.75));
            g.line((-8.5, -2.75), (3., -2.75));
            g.arc((3., 2.25), 5., -90., 90.);
            g.line((3., 7.25), (-1.75, 7.25));
        }
        "minimize" => g.line((-7.5, 0.), (7.5, 0.)),
        "zoom-in" | "zoom-out" => {
            g.line((-6., 0.), (6., 0.));
            if name == "zoom-in" {
                g.line((0., -6.), (0., 6.));
            }
        }
        "slideshow" if active => {
            for x in [-3.25, 3.25] {
                g.line((x, -6.5), (x, 6.5));
            }
        }
        "slideshow" => g.outline(&[(-5.5, -7.75), (8., 0.), (-5.5, 7.75)]),
        "random" => {
            g.path(&[(-8.75, 5.), (-5., 5.), (3.75, -5.), (8.5, -5.)]);
            g.path(&[(-8.75, -5.), (-5., -5.), (-2.5, -2.25)]);
            g.path(&[(1.75, 2.75), (3.75, 5.), (8.5, 5.)]);
            for y in [-5., 5.] {
                g.arrowhead((8.5, y), (5.5, y - 3.), (5.5, y + 3.));
            }
        }
        "spread" | "single" => {
            g.rect((-6.5, -8.25), (6.5, 8.25), 2);
            g.line((-3.25, -1.75), (3.25, -1.75));
            g.line((-3.25, 2.), (1.5, 2.));
        }
        "spread-ltr" | "spread-rtl" | "spread-left" | "spread-right" => {
            g.rect((-9.25, -7.), (9.25, 7.), 2);
            g.line((0., -6.75), (0., 6.75));
            let direction = if matches!(name, "spread-rtl" | "spread-left") {
                g.mirrored()
            } else {
                g
            };
            for y in [-1.75, 1.75] {
                direction.line((-6.75, y), (-2.75, y));
            }
            direction.arrowhead((6.75, 0.), (4., -2.75), (4., 2.75));
        }
        "pin" => {
            let head = [
                (-4.5, -8.),
                (4.5, -8.),
                (3.25, -2.5),
                (5.75, 1.25),
                (5.75, 2.5),
                (-5.75, 2.5),
                (-5.75, 1.25),
                (-3.25, -2.5),
            ];
            if active {
                painter.add(egui::Shape::convex_polygon(
                    [head[0], head[1], head[2], head[7]]
                        .map(|p| g.at(p))
                        .to_vec(),
                    color,
                    egui::Stroke::NONE,
                ));
                painter.add(egui::Shape::convex_polygon(
                    head[2..].iter().map(|&p| g.at(p)).collect(),
                    color,
                    egui::Stroke::NONE,
                ));
            }
            g.outline(&head);
            g.line((0., 2.5), (0., 8.));
        }
        "menu" => {
            for y in [-5.25, 0., 5.25] {
                g.line((-7.75, y), (7.75, y));
            }
        }
        "settings" => {
            let mut teeth = Vec::with_capacity(24);
            for tooth in 0..6 {
                for (angle, radius) in [(-24., 6.75), (-14., 8.75), (14., 8.75), (24., 6.75)] {
                    let angle = (tooth as f32 * 60. + angle).to_radians();
                    teeth.push((radius * angle.cos(), radius * angle.sin()));
                }
            }
            g.outline(&teeth);
            g.circle((0., 0.), 2.75);
        }
        "settings-back" => {
            let arrow = if crate::i18n::is_rtl() {
                g.mirrored()
            } else {
                g
            };
            arrow.line((-8., 0.), (8., 0.));
            arrow.arrowhead((-8., 0.), (-1.5, -6.5), (-1.5, 6.5));
        }
        "close"
        | "workflow-close"
        | "convert-close"
        | "settings-close"
        | "menu-close"
        | "library-close"
        | "move-close"
        | "normalize-names-close"
        | "close-window" => {
            g.line((-6., -6.), (6., 6.));
            g.line((-6., 6.), (6., -6.));
        }
        "orientation-portrait" | "orientation-landscape" => {
            let device = if name == "orientation-landscape" {
                g.transposed()
            } else {
                g
            };
            device.rect((-5.5, -8.75), (5.5, 8.75), 2);
            device.line((-1.75, 5.75), (1.75, 5.75));
        }
        "orientation-auto" => {
            g.rect((-3.25, -5.25), (3.25, 5.25), 1);
            for side in [g, g.half_turn()] {
                side.arc((0., 0.), 8.75, 191., 259.);
                side.arrowhead((-1.7, -8.6), (-4.25, -9.5), (-3.25, -6.25));
            }
        }
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn render(
        ctx: &egui::Context,
        icon: &str,
        active: bool,
        center: egui::Pos2,
        scale: f32,
    ) -> Vec<egui::Shape> {
        let mut input = egui::RawInput::default();
        input
            .viewports
            .get_mut(&egui::ViewportId::ROOT)
            .unwrap()
            .native_pixels_per_point = Some(scale);
        ctx.run_pass(input, |ctx| {
            paint(&ctx.debug_painter(), center, icon, INK, active);
        })
        .shapes
        .into_iter()
        .map(|s| s.shape)
        .collect()
    }

    #[test]
    fn compact_title_glyphs_keep_equal_padding_and_height_at_different_scales() {
        for (zoom, dpi, height) in [
            (1., 1., 28.),
            (0.5, 1.25, 32.),
            (1.25, 1.5, 28.),
            (1.75, 1.75, 32.),
            (2., 2., 28.),
        ] {
            let ctx = egui::Context::default();
            ctx.options_mut(|o| o.zoom_factor = zoom);
            // Atlas discs include transparent padding outside the visible stroke caps.
            ctx.tessellation_options_mut(|o| o.prerasterized_discs = false);
            let mut input = egui::RawInput::default();
            input
                .viewports
                .get_mut(&input.viewport_id)
                .unwrap()
                .native_pixels_per_point = Some(dpi);
            let bar = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(96., height) / zoom);
            let output = ctx.run_ui(input, |ui| {
                let mut row = ui.new_child(
                    egui::UiBuilder::new()
                        .max_rect(bar)
                        .layout(egui::Layout::left_to_right(egui::Align::Center)),
                );
                row.spacing_mut().item_spacing.x = 0.;
                for name in ["pin", "open", "menu"] {
                    compact_title_button(&mut row, name, name, name == "pin", "");
                }
            });
            for name in ["pin", "open", "menu"] {
                let button = ctx
                    .read_response(egui::Id::unique(("titlebar", name)))
                    .unwrap()
                    .rect;
                let glyph = output
                    .shapes
                    .iter()
                    .filter(|s| {
                        !matches!(s.shape, egui::Shape::Rect(_))
                            && button.contains(s.shape.visual_bounding_rect().center())
                    })
                    .cloned()
                    .collect();
                let mut bounds = egui::Rect::NOTHING;
                for primitive in ctx.tessellate(glyph, output.pixels_per_point) {
                    if let egui::epaint::Primitive::Mesh(mesh) = primitive.primitive {
                        bounds |= mesh.calc_bounds();
                    }
                }
                let center = bounds.center().y * zoom;
                let ink = bounds.height() * zoom - 1. / dpi;
                assert!(
                    (center - height / 2.).abs() < 0.1,
                    "{name} {zoom}×: {center}"
                );
                assert!((ink - 12.).abs() < 0.15, "{name} {zoom}×: {ink}");
            }
        }
    }

    #[test]
    fn windows_caption_buttons_keep_full_hit_targets_and_pixel_aligned_symbols() {
        let rect = egui::Rect::from_min_size(
            egui::pos2(32., 32.),
            egui::vec2(40., super::super::COMPACT_TOP_BAR_HEIGHT),
        );
        for scale in [1., 1.25, 1.5, 2., 3.] {
            for (name, maximized, parts) in [
                ("minimize", false, 1),
                ("maximize", false, 1),
                ("maximize", true, 2),
                ("close", false, 2),
            ] {
                let ctx = egui::Context::default();
                let mut input = egui::RawInput::default();
                let viewport = input.viewports.get_mut(&egui::ViewportId::ROOT).unwrap();
                viewport.native_pixels_per_point = Some(scale);
                viewport.maximized = Some(maximized);
                let draw = |ui: &mut egui::Ui| {
                    let response = window_button(ui, rect, name, "");
                    assert_eq!(response.rect, rect);
                    assert_eq!(response.id, egui::Id::unique(("titlebar", name)));
                };
                let output = ctx.run_ui(input.clone(), draw);
                let mut bounds = egui::Rect::NOTHING;
                let mut count = 0;
                for shape in output.shapes {
                    let part = shape.shape.visual_bounding_rect();
                    if part.is_positive() {
                        bounds |= part;
                        count += 1;
                    }
                }
                assert_eq!(count, parts);
                assert!((bounds.width() - 10.).abs() * scale <= 0.501);
                assert!(((bounds.center() - rect.center()) * scale).abs().max_elem() <= 0.501);
                for corner in [bounds.min, bounds.max] {
                    let pixels = corner.to_vec2() * scale;
                    assert!((pixels - pixels.round()).abs().max_elem() < 0.001);
                }
                input.events.push(egui::Event::PointerMoved(rect.center()));
                let hovered = ctx.run_ui(input, draw);
                assert!(hovered.shapes.iter().any(|shape| {
                    matches!(&shape.shape, egui::Shape::Rect(bg) if bg.rect == rect
                        && bg.corner_radius == egui::CornerRadius::ZERO
                        && (bg.fill.r() > bg.fill.g()) == (name == "close"))
                }));
            }
        }
    }

    #[test]
    fn command_glyphs_fit_the_smallest_icon_slot() {
        let icons = [
            "open folder library-open library-folder workflow-browse move-browse",
            "workflow-save share move reveal bookmark convert-images rename normalize-names",
            "new-window maximize ai-workflow metadata fit fill width height actual fullscreen",
            "rotate-left rotate-right flip-horizontal flip-vertical",
            "check select-all clear-selection close-all trash move-history-clear move-history-remove",
            "undo-trash minimize zoom-in zoom-out slideshow random",
            "spread single spread-ltr spread-rtl spread-left spread-right pin menu settings",
            "close workflow-close convert-close settings-close settings-back menu-close library-close",
            "move-close normalize-names-close close-window",
            "orientation-portrait orientation-landscape orientation-auto",
        ];
        let ctx = egui::Context::default();
        let safe = egui::Rect::from_center_size(egui::pos2(32., 32.), egui::Vec2::splat(22.));
        for icon in icons.into_iter().flat_map(str::split_whitespace) {
            for active in [false, true] {
                let mut bounds = egui::Rect::NOTHING;
                for shape in render(&ctx, icon, active, safe.center(), 1.) {
                    assert!(!matches!(shape, egui::Shape::Text(_)), "{icon}");
                    bounds |= shape.visual_bounding_rect();
                }
                assert!(
                    bounds.is_positive() && safe.contains_rect(bounds),
                    "{icon}: {bounds:?}"
                );
            }
        }
    }

    #[test]
    fn ai_letters_leave_equal_space_inside_all_four_edges() {
        let ctx = egui::Context::default();
        let center = egui::pos2(32.5, 32.25);
        for scale in [1., 1.25, 1.5, 2., 3.] {
            let mut letters = egui::Rect::NOTHING;
            let mut frame = None;
            for shape in render(&ctx, "ai-workflow", false, center, scale) {
                if let egui::Shape::Rect(border) = shape {
                    frame = Some(border.rect.shrink(border.stroke.width * 0.5));
                } else {
                    letters |= shape.visual_bounding_rect();
                }
            }
            let frame = frame.unwrap();
            let pixel_center = frame.center().to_vec2() * scale;
            assert!((pixel_center - pixel_center.round()).abs().max_elem() < 0.001);
            assert!(((frame.center() - center) * scale).abs().max_elem() <= 0.501);
            let gaps = [
                letters.left() - frame.left(),
                frame.right() - letters.right(),
                letters.top() - frame.top(),
                frame.bottom() - letters.bottom(),
            ];
            for gap in gaps {
                assert!(
                    (2.5..3.5).contains(&gap) && (gap - gaps[0]).abs() <= 0.25,
                    "{scale}×: {gaps:?}"
                );
            }
        }
    }
}
