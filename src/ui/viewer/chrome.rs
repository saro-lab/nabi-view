use super::*;

const FILE_COMMANDS: &[&str] = &["trash", "select-all", "move", "bookmark"];

fn compact_bar_spacing(ui: &mut egui::Ui, width: f32) {
    if width < NARROW_WIDTH {
        ui.spacing_mut().item_spacing.x = 4.;
        ui.spacing_mut().button_padding.x = 6.;
    }
}

fn title_label(ui: &mut egui::Ui, label: egui::Label, center_y: f32) -> egui::Response {
    let (mut pos, galley, mut response) = label.truncate().layout_in_ui(ui);
    response.widget_info(|| {
        egui::WidgetInfo::labeled(egui::Role::Label, ui.is_enabled(), galley.text())
    });
    if galley.elided {
        response = response.on_hover_text(galley.text());
    }
    if galley.mesh_bounds.is_positive() {
        pos.y = center_y - galley.mesh_bounds.center().y;
        let mut shape = egui::epaint::TextShape::new(pos, galley, INK);
        if response.has_focus() || response.highlighted() {
            shape.underline = egui::Stroke::new(1., INK);
        }
        ui.painter().add(shape);
    }
    response
}

#[derive(Default)]
struct ThumbnailPaint {
    missing: Option<PathBuf>,
    tapped: Option<usize>,
}

#[derive(Clone, Copy, PartialEq, Eq, serde::Serialize)]
pub(super) struct ToolbarCommand {
    pub id: &'static str,
    icon: &'static str,
    title: &'static str,
    pub enabled: bool,
    active: bool,
}

impl Viewer {
    pub(super) fn update_controls(&mut self, ctx: &egui::Context) {
        if self.overlay_open() && overlay::compact(ctx) {
            self.controls_visible = false;
            self.controls_hide_at = Some(0.);
            return;
        }
        if crate::app::is_mobile() {
            self.controls_visible = !self.fullscreen;
            return;
        }
        let now = ctx.input(|i| i.time);
        let screen = ctx.viewport_rect();
        if ctx.pointer_hover_pos().is_some_and(|p| {
            screen.contains(p)
                && (p.y <= screen.top() + TOP_BAR_HEIGHT
                    || p.y >= screen.bottom() - BOTTOM_CHROME_HEIGHT)
        }) || ctx.any_popup_open()
            || self.menu_visible()
            || self.zoom_input.is_some()
        {
            self.controls_visible = true;
            self.controls_hide_at = None;
            return;
        }
        let hide_at = *self.controls_hide_at.get_or_insert(now + 0.05);
        self.controls_visible = !self.hide_controls || now < hide_at;
        if self.hide_controls && now < hide_at {
            ctx.request_repaint_after(std::time::Duration::from_secs_f64(hide_at - now));
        }
    }

    fn page_counter(&self) -> String {
        if self.source_list_pending() {
            return "…".into();
        }
        let count = self.files.len();
        let (first, last) = self.focus_span();
        let first = (first + 1).min(count);
        let last = (last + 1).min(count);
        if first == last {
            format!("({first}/{count})")
        } else {
            format!("({first}–{last}/{count})")
        }
    }

    pub(super) fn top(&mut self, ctx: &egui::Context) {
        let screen = ctx.viewport_rect();
        let mobile = crate::app::is_mobile();
        let screen = self.unobstructed_rect(Rect::from_min_max(
            screen.min,
            egui::pos2(
                screen.right(),
                (screen.top() + TOP_BAR_HEIGHT).min(screen.bottom()),
            ),
        ));
        egui::Area::new(egui::Id::unique("tools"))
            .order(egui::Order::Foreground)
            .fixed_pos(screen.left_top())
            .movable(false)
            .show(ctx, |ui| {
                if !mobile
                    && !self.fullscreen
                    && let Some(bar) = chrome_drag_target(
                        ui,
                        Rect::from_min_size(
                            screen.left_top(),
                            egui::vec2(screen.width(), TOP_BAR_HEIGHT),
                        ),
                    )
                {
                    if bar.double_clicked() {
                        self.run("maximize", ctx);
                    } else if bar.dragged_by(egui::PointerButton::Primary) {
                        window_frame::drag(ctx, &bar);
                    }
                }
                ui.style_mut().interaction.selectable_labels = false;
                let rtl = crate::i18n::is_rtl();
                let mut window_buttons = [("minimize", "minimize"), ("close", "close-window")];
                if rtl {
                    window_buttons.reverse();
                }
                let window_buttons = window_buttons
                    .into_iter()
                    .filter(|(_, id)| command_supported(id));
                let outer_glyph = if rtl { 16. } else { 12. };
                let trail = (14. - (chrome_icons::size(ui) - outer_glyph) / 2.).round() as i8;
                let (lead, trail): (i8, i8) = if mobile { (14, 14) } else { (14, trail) };
                let (left, right) = if rtl { (trail, lead) } else { (lead, trail) };
                let margin = egui::Margin {
                    left,
                    right,
                    top: 0,
                    bottom: 0,
                };
                let inner = (screen.width() - f32::from(lead + trail)).max(0.);
                egui::Frame::NONE
                    .fill(BAR)
                    .inner_margin(margin)
                    .show(ui, |ui| {
                        ui.set_min_size(egui::vec2(inner, TOP_BAR_HEIGHT));
                        ui.set_max_size(egui::vec2(inner, TOP_BAR_HEIGHT));
                        if mobile {
                            compact_bar_spacing(ui, screen.width());
                        }
                        ui.allocate_ui_with_layout(
                            ui.available_size(),
                            crate::ui::direction::flow(),
                            |ui| {
                                if mobile {
                                    self.mobile_home_button(ui);
                                } else {
                                    let (brand, _) = ui.allocate_exact_size(
                                        egui::vec2(24., 24.),
                                        egui::Sense::hover(),
                                    );
                                    ui.painter().image(
                                        self.toolbar_icon.id(),
                                        brand,
                                        uv(),
                                        Color32::WHITE,
                                    );
                                }
                                let count = 3
                                    + usize::from(self.orientation_available())
                                    + window_buttons.clone().count();
                                let buttons = count as f32
                                    * (chrome_icons::size(ui) + ui.spacing().item_spacing.x);
                                let title_width = (ui.available_width() - buttons).max(20.);
                                let filename = self
                                    .files
                                    .get(self.focus_index)
                                    .and_then(|p| p.file_name())
                                    .map(|p| p.to_string_lossy().into_owned())
                                    .unwrap_or_else(|| tr("app-name").into());
                                #[cfg(target_os = "ios")]
                                let limited = self.ios_photos_limited();
                                #[cfg(not(target_os = "ios"))]
                                let limited = false;
                                let title = ui
                                    .allocate_ui_with_layout(
                                        egui::vec2(title_width, 32.),
                                        crate::ui::direction::flow(),
                                        |ui| {
                                            ui.set_min_width(title_width);
                                            ui.set_max_width(title_width);
                                            let text = if limited {
                                                tr("ios-photo-access-limited")
                                            } else {
                                                &filename
                                            };
                                            let counter = self.page_counter();
                                            let caption = if rtl {
                                                format!("\u{200f}\u{2066}{counter}\u{2069} \u{2068}{text}\u{2069}")
                                            } else {
                                                format!("{counter} {text}")
                                            };
                                            let sense = if limited {
                                                egui::Sense::click()
                                            } else {
                                                egui::Sense::hover()
                                            };
                                            title_label(
                                                ui,
                                                egui::Label::new(caption).sense(sense),
                                                ui.max_rect().center().y,
                                            )
                                        },
                                    )
                                    .inner;
                                #[cfg(target_os = "ios")]
                                if limited && title.clicked() {
                                    self.show_ios_photo_access();
                                }
                                title.hover_text(&filename);

                                if self.orientation_available()
                                    && chrome_icons::button_with_shortcut(
                                        ui,
                                        orientation_command(&self.settings.orientation),
                                        orientation_command(&self.settings.orientation),
                                        self.settings.orientation != "auto",
                                        &self.shortcut_text("orientation"),
                                    )
                                    .clicked()
                                {
                                    self.run("orientation", ctx);
                                }
                                let (control, label, active, command) = if mobile {
                                    (
                                        "fullscreen",
                                        "toggle-full-screen",
                                        self.fullscreen,
                                        "fullscreen",
                                    )
                                } else {
                                    ("pin", "pin-controls", !self.hide_controls, "chrome")
                                };
                                if chrome_icons::button_with_shortcut(
                                    ui,
                                    control,
                                    label,
                                    active,
                                    &self.shortcut_text(command),
                                )
                                .clicked()
                                {
                                    self.run(command, ctx);
                                }
                                for id in if rtl {
                                    ["menu", "open"]
                                } else {
                                    ["open", "menu"]
                                } {
                                    if id == "open" {
                                        if chrome_icons::button_with_shortcut(
                                            ui,
                                            id,
                                            id,
                                            self.library.open,
                                            &self.shortcut_text(id),
                                        )
                                        .clicked()
                                        {
                                            self.run(id, ctx);
                                        }
                                    } else if chrome_icons::button(ui, id, id, self.menu_visible())
                                        .clicked()
                                    {
                                        self.menu_open = !self.menu_visible();
                                        self.release_held_input();
                                        self.canvas_drag = None;
                                    }
                                }
                                for (icon, command) in window_buttons {
                                    if chrome_icons::button_with_shortcut(
                                        ui,
                                        icon,
                                        command,
                                        false,
                                        &self.shortcut_text(command),
                                    )
                                    .clicked()
                                    {
                                        self.run(command, ctx);
                                    }
                                }
                            },
                        );
                    });
            });
    }

    pub(super) fn zoom_control(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        let hint = tr("zoom-10-3000-up-to-2-decimal-places-enter-applies-esc-cancels");
        if let Some(text) = &mut self.zoom_input {
            let cancel = ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, Key::Escape));
            let apply = ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, Key::Enter));
            let mut output = egui::TextEdit::singleline(text)
                .id(egui::Id::unique("zoom-input"))
                .desired_width(if ctx.viewport_rect().width() < NARROW_WIDTH {
                    68.
                } else {
                    82.
                })
                .align(egui::Align2::CENTER_TOP)
                .font(egui::TextStyle::Monospace)
                .char_limit(32)
                .show(ui);
            if self.zoom_input_focus {
                self.zoom_input_focus = false;
                output.response.request_focus();
                output
                    .state
                    .cursor
                    .set_char_range(Some(egui::text::CCursorRange::two(
                        egui::text::CCursor::new(0),
                        egui::text::CCursor::new(text.chars().count()),
                    )));
                output.state.store(ctx, output.response.id);
            }
            let percent = parse_zoom_percent(text);
            if percent.is_none() {
                ui.painter().rect_stroke(
                    output.response.rect,
                    2.,
                    egui::Stroke::new(1_f32, Color32::LIGHT_RED),
                    egui::StrokeKind::Inside,
                );
            }
            let lost_focus = output.response.lost_focus();
            if cancel || (apply && percent.is_some()) || (lost_focus && !apply) {
                if !cancel && let Some(percent) = percent {
                    self.zoom_override = Some(percent / 100.);
                    self.pan = Vec2::ZERO;
                }
                self.zoom_input = None;
                output.response.surrender_focus();
            } else if apply {
                output.response.request_focus();
            }
            output.response.response.clone().hover_text(hint);
        } else {
            let label = format!("{}%", format_zoom_percent(self.zoom_percent(ctx)));
            let (rect, _) = ui.allocate_exact_size(
                egui::vec2(
                    if ctx.viewport_rect().width() < NARROW_WIDTH {
                        76.
                    } else {
                        90.
                    },
                    28.,
                ),
                egui::Sense::hover(),
            );
            let response = ui.interact(rect, egui::Id::unique("zoom-value"), egui::Sense::click());
            response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, &label));
            let visuals = ui.style().interact(&response);
            ui.painter().rect_filled(rect, 4., visuals.weak_bg_fill);
            ui.painter().text(
                rect.center(),
                egui::Align2::CENTER_CENTER,
                &label,
                FontId::monospace(14.),
                visuals.text_color(),
            );
            if response.clicked() {
                self.zoom_input = Some(format_zoom_percent(self.zoom_percent(ctx)));
                self.zoom_input_focus = true;
            }
            response.hover_text(hint);
        }
    }

    pub(super) fn bottom(&mut self, ctx: &egui::Context) {
        let screen = ctx.viewport_rect();
        let layout = self.chrome_layout(screen);
        if layout.side_rails {
            #[cfg(target_os = "ios")]
            if let Some(viewport) = self.mobile_viewport
                && layout.status.right() < viewport.right()
                && self.reserved_regions.iter().any(|r| {
                    r.left() >= layout.status.right()
                        && r.right() >= viewport.right()
                        && r.top() <= viewport.top()
                        && r.bottom() >= viewport.bottom()
                })
            {
                let strip = Rect::from_min_max(
                    egui::pos2(layout.status.right(), viewport.top()),
                    viewport.max,
                );
                egui::Painter::new(ctx.clone(), egui::LayerId::background(), strip)
                    .rect_filled(strip, 0., BAR);
            }
            self.side_status(ctx, layout.status);
            return;
        }
        let mobile = crate::app::is_mobile();
        egui::Area::new(egui::Id::unique("status"))
            .order(egui::Order::Foreground)
            .fixed_pos(layout.status.min)
            .movable(false)
            .show(ctx, |ui| {
                if !mobile {
                    chrome_drag(ui, layout.status);
                }
                ui.style_mut().interaction.selectable_labels = false;
                egui::Frame::NONE
                    .fill(BAR)
                    .inner_margin(egui::Margin::symmetric(14, 0))
                    .show(ui, |ui| {
                        ui.set_min_size(egui::vec2(
                            (layout.status.width() - 28.).max(0.),
                            layout.status.height(),
                        ));
                        ui.set_max_size(egui::vec2(
                            (layout.status.width() - 28.).max(0.),
                            layout.status.height(),
                        ));
                        compact_bar_spacing(ui, layout.status.width());
                        if mobile {
                            egui::ScrollArea::horizontal()
                                .id_salt("status-scroll")
                                .scroll_bar_visibility(
                                    egui::scroll_area::ScrollBarVisibility::AlwaysHidden,
                                )
                                .scroll_source(egui::scroll_area::ScrollSource::ALL)
                                .auto_shrink([false, false])
                                .show(ui, |ui| {
                                    ui.horizontal_centered(|ui| {
                                        self.status_commands(ui, ctx);
                                        let commands = self.mobile_file_commands();
                                        let spacing = ui.spacing().item_spacing.x;
                                        let count = commands.iter().flatten().count();
                                        let width = count as f32
                                            * (chrome_icons::size(ui) + spacing)
                                            + 6.
                                            + spacing;
                                        ui.add_space((ui.available_width() - width).max(0.));
                                        ui.separator();
                                        for id in commands.into_iter().flatten() {
                                            self.file_command_button(ui, ctx, id);
                                        }
                                    });
                                });
                            return;
                        }
                        ui.horizontal_centered(|ui| {
                            self.status_commands(ui, ctx);
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    let zoom_in = chrome_icons::button_with_shortcut(
                                        ui,
                                        "zoom-in",
                                        "zoom-in",
                                        false,
                                        &self.shortcut_text("in"),
                                    )
                                    .clicked();
                                    self.zoom_control(ui, ctx);
                                    let zoom_out = chrome_icons::button_with_shortcut(
                                        ui,
                                        "zoom-out",
                                        "zoom-out",
                                        false,
                                        &self.shortcut_text("out"),
                                    )
                                    .clicked();
                                    ui.separator();
                                    for &id in FILE_COMMANDS {
                                        self.file_command_button(ui, ctx, id);
                                    }
                                    if zoom_in {
                                        self.run("in", ctx);
                                    } else if zoom_out {
                                        self.run("out", ctx);
                                    }
                                },
                            );
                        });
                    });
            });
    }

    fn mobile_file_commands(&self) -> [Option<&'static str>; 5] {
        [
            (!self.checked.is_empty() && self.command_available("clear-selection"))
                .then_some("clear-selection"),
            (self.undo_target().is_some() && self.command_available("undo-trash"))
                .then_some("undo-trash"),
            Some("select-all"),
            Some("trash"),
            Some("bookmark"),
        ]
    }

    fn side_status(&mut self, ctx: &egui::Context, rect: Rect) {
        egui::Area::new(egui::Id::unique("side-status"))
            .order(egui::Order::Foreground)
            .fixed_pos(rect.min)
            .constrain(false)
            .movable(false)
            .show(ctx, |ui| {
                ui.set_max_size(rect.size());
                ui.set_min_size(rect.size());
                ui.set_clip_rect(ui.clip_rect().intersect(rect));
                ui.painter().rect_filled(rect, 0., BAR);
                ui.style_mut().interaction.selectable_labels = false;
                egui::ScrollArea::vertical()
                    .id_salt("side-status-scroll")
                    .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden)
                    .scroll_source(egui::scroll_area::ScrollSource::ALL)
                    .min_scrolled_height(0.)
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        ui.vertical_centered(|ui| {
                            ui.add_space(3.);
                            self.status_commands(ui, ctx);
                            ui.separator();
                            for id in self.mobile_file_commands().into_iter().flatten() {
                                self.file_command_button(ui, ctx, id);
                            }
                            ui.add_space(3.);
                        });
                    });
            });
    }

    fn status_commands(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        for (index, group) in self.status_groups().enumerate() {
            if index != 0 {
                ui.separator();
            }
            for id in group.iter().copied().filter(|id| command_supported(id)) {
                self.toolbar_button(ui, ctx, id);
            }
        }
    }

    fn status_groups(&self) -> impl Iterator<Item = &'static [&'static str]> + use<> {
        [
            if self.landscape { &["spread"][..] } else { &[] },
            &["random", "slideshow"],
            if self.has_workflow() {
                &["reveal", "share", "metadata", "ai-workflow"]
            } else {
                &["reveal", "share", "metadata"]
            },
        ]
        .into_iter()
        .filter(|group| !group.is_empty())
    }

    fn toolbar_command(&self, id: &'static str) -> ToolbarCommand {
        let (icon, label, active) = match id {
            "spread" if !self.settings.spread => ("spread", "single-page-view", false),
            "spread" if self.settings.rtl => ("spread-rtl", "spread-left", true),
            "spread" => ("spread-ltr", "spread-right", true),
            "random" => (id, "random-order", self.random),
            "slideshow" => (id, "slideshow", self.slideshow),
            "metadata" => (id, "image-metadata", self.inspector.open),
            "reveal" => (id, "reveal-in-file-manager", false),
            _ => (id, command_label(id), false),
        };
        let blocked_by_job =
            self.file_job.is_some() && matches!(id, "move" | "select-all" | "trash" | "bookmark");
        ToolbarCommand {
            id,
            icon,
            title: label,
            active,
            enabled: !blocked_by_job && self.command_available(id),
        }
    }

    fn toolbar_button(&mut self, ui: &mut egui::Ui, ctx: &egui::Context, id: &'static str) {
        let command = self.toolbar_command(id);
        let clicked = ui
            .add_enabled_ui(command.enabled, |ui| {
                chrome_icons::button_with_shortcut(
                    ui,
                    command.icon,
                    command.title,
                    command.active,
                    &self.shortcut_text(id),
                )
                .clicked()
            })
            .inner;
        if clicked {
            self.run(id, ctx);
        }
    }

    fn file_command_button(&mut self, ui: &mut egui::Ui, ctx: &egui::Context, id: &'static str) {
        if command_supported(id) {
            self.toolbar_button(ui, ctx, id);
        }
    }

    #[cfg(any(target_os = "ios", test))]
    pub(super) fn mobile_toolbar_commands(&self) -> Vec<ToolbarCommand> {
        self.status_groups()
            .flatten()
            .copied()
            .chain(self.mobile_file_commands().into_iter().flatten())
            .filter(|id| command_supported(id))
            .map(|id| {
                let command = self.toolbar_command(id);
                ToolbarCommand {
                    title: tr(command.title),
                    ..command
                }
            })
            .collect()
    }

    #[cfg(target_os = "ios")]
    pub(super) fn sync_native_toolbar(&mut self, ctx: &egui::Context, visible: bool) {
        use crate::platform::mobile;
        let items = if visible && self.native_toolbar {
            self.mobile_toolbar_commands()
        } else {
            Vec::new()
        };
        if items != self.native_toolbar_items {
            let json =
                serde_json::to_vec(&items).expect("toolbar commands contain only text and flags");
            mobile::set_vertical_toolbar_items(&json);
            self.native_toolbar_items = items;
        }
        for id in mobile::take_toolbar_actions() {
            if self
                .native_toolbar_items
                .iter()
                .any(|item| item.id == id && item.enabled)
                && !self.overlay_open()
                && !self.settings_open
                && !self.fullscreen
            {
                self.run(&id, ctx);
            }
        }
    }

    fn thumbnail_cell(
        &self,
        ui: &mut egui::Ui,
        index: usize,
        focused_pages: &std::ops::RangeInclusive<usize>,
        paint: &mut ThumbnailPaint,
        width: f32,
    ) {
        let path = &self.files[index];
        let (_, r) = ui.allocate_space(egui::vec2(width, THUMBNAIL_HEIGHT));
        let resp = ui.interact(
            r,
            egui::Id::unique(("viewer-thumbnail", path)),
            egui::Sense::click(),
        );
        if !ui.clip_rect().intersects(r) {
            return;
        }
        if focused_pages.contains(&index) {
            ui.painter().rect_filled(r.expand(3.), 3., BAR);
            ui.painter().rect_filled(r.expand(2.), 2., ACCENT);
        }
        ui.painter().rect_filled(r, 1., Color32::from_gray(30));
        let tex = self
            .thumbs
            .get(path)
            .or_else(|| self.pictures.get(path).map(|p| &p.handle));
        if let Some(tex) = tex {
            let size = tex.resolution_vec2();
            let ratio = (r.width() / size.x).max(r.height() / size.y);
            ui.painter().with_clip_rect(r).image(
                tex.id(),
                Rect::from_center_size(r.center(), size * ratio),
                uv(),
                Color32::WHITE,
            );
        } else if !self.thumb_errors.contains(path) && paint.missing.is_none() {
            paint.missing = Some(path.clone());
        }
        let tag = Rect::from_min_size(
            r.left_bottom() - egui::vec2(0., 15.),
            egui::vec2(29_f32.min(width), 15.),
        );
        ui.painter()
            .rect_filled(tag, 1., Color32::from_black_alpha(176));
        ui.painter().text(
            tag.center(),
            egui::Align2::CENTER_CENTER,
            (index + 1).to_string(),
            FontId::monospace(10.),
            INK,
        );
        let checked = self.checked.contains(path);
        let filename = path.file_name().unwrap_or_default().to_string_lossy();
        resp.widget_info(|| {
            let label = if checked {
                format!("{filename} · {}", tr("checked"))
            } else {
                filename.to_string()
            };
            egui::WidgetInfo::selected(
                egui::Role::Button,
                true,
                focused_pages.contains(&index),
                label,
            )
        });
        if resp.has_focus() {
            focus_ring(ui.painter(), r);
        }
        if checked {
            self.paint_check(ui, r, path);
        }
        if resp.hover_text(&filename).clicked() {
            paint.tapped = Some(index);
        }
    }

    fn side_thumbnails(
        &mut self,
        ctx: &egui::Context,
        bounds: Rect,
        focused_pages: &std::ops::RangeInclusive<usize>,
        paint: &mut ThumbnailPaint,
    ) {
        let page = self.files.get(self.focus_index);
        let focus_changed = !self
            .thumbnail_viewport
            .side_anchor
            .as_ref()
            .is_some_and(|(span, path)| span == focused_pages && Some(path) == page);
        let resized = self.thumbnail_viewport.height != bounds.height();
        if focus_changed {
            self.thumbnail_viewport.side_anchor =
                page.map(|path| (focused_pages.clone(), path.clone()));
        }
        self.thumbnail_viewport.height = bounds.height();
        egui::Area::new(egui::Id::unique("side-thumbnails"))
            .order(egui::Order::Foreground)
            .fixed_pos(bounds.min)
            .constrain(false)
            .movable(false)
            .show(ctx, |ui| {
                ui.set_min_size(bounds.size());
                ui.set_max_size(bounds.size());
                ui.set_clip_rect(ui.clip_rect().intersect(bounds));
                ui.painter().rect_filled(bounds, 0., Color32::from_gray(16));
                ui.style_mut().interaction.selectable_labels = false;
                let mut rail = ui.new_child(
                    egui::UiBuilder::new()
                        .max_rect(bounds.shrink2(egui::vec2(0., 3.)))
                        .layout(egui::Layout::top_down(egui::Align::Center)),
                );
                let mut scroll = egui::ScrollArea::vertical()
                    .id_salt("side-thumbnail-scroll")
                    .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden)
                    .scroll_source(egui::scroll_area::ScrollSource::ALL)
                    .min_scrolled_height(0.)
                    .auto_shrink([false, false]);
                if focus_changed || resized {
                    let stride = THUMBNAIL_HEIGHT + rail.spacing().item_spacing.y;
                    let first = *focused_pages.start() as f32 * stride;
                    let last = *focused_pages.end() as f32 * stride + THUMBNAIL_HEIGHT;
                    let offset = self.thumbnail_viewport.scroll_offset;
                    let height = rail.available_height();
                    if resized || first < offset || last > offset + height {
                        let centered = (first + last - height) * 0.5;
                        scroll = scroll.vertical_scroll_offset(centered.max(0.));
                    }
                }
                let card_width = (bounds.width() - 6.).clamp(0., THUMBNAIL_WIDTH);
                let drawn =
                    scroll.show_rows(&mut rail, THUMBNAIL_HEIGHT, self.files.len(), |ui, rows| {
                        ui.set_clip_rect(
                            ui.clip_rect().expand2(egui::vec2(0., 3.)).intersect(bounds),
                        );
                        for index in rows.clone() {
                            self.thumbnail_cell(ui, index, focused_pages, paint, card_width);
                        }
                        rows
                    });
                self.thumbnail_viewport.scroll_offset = drawn.state.clamped_offset().y;
                self.thumbnail_viewport.visible = drawn.inner;
            });
    }

    pub(super) fn thumbnail_bar(&mut self, ctx: &egui::Context) {
        if self.source_list_pending() {
            if self.thumb_ticket.take().is_some() {
                self.media.clear_thumbnail();
            }
            return;
        }
        let mut paint = ThumbnailPaint::default();
        let (focus_start, focus_end) = self.focus_span();
        let focused_pages = focus_start..=focus_end;
        let bounds = self.chrome_layout(ctx.viewport_rect());
        if bounds.side_rails {
            self.side_thumbnails(ctx, bounds.thumbnails, &focused_pages, &mut paint);
        } else {
            self.thumbnail_viewport.side_anchor = None;
            let rect = bounds.thumbnails;
            egui::Area::new(egui::Id::unique("thumbnails"))
                .order(egui::Order::Foreground)
                .fixed_pos(rect.min)
                .movable(false)
                .show(ctx, |ui| {
                    if !crate::app::is_mobile() {
                        chrome_drag(ui, rect);
                    }
                    ui.style_mut().interaction.selectable_labels = false;
                    egui::Frame::NONE
                        .fill(Color32::from_gray(16))
                        .inner_margin(egui::Margin::symmetric(THUMBNAIL_MARGIN as i8, 0))
                        .show(ui, |ui| {
                            let size = egui::vec2(
                                (rect.width() - 2. * THUMBNAIL_MARGIN).max(0.),
                                rect.height(),
                            );
                            ui.set_min_size(size);
                            ui.set_max_size(size);
                            ui.horizontal_centered(|ui| {
                                let visible = thumbnail_range(
                                    self.files.len(),
                                    self.focus_index,
                                    ui.available_width(),
                                    ui.spacing().item_spacing.x,
                                );
                                for index in visible.clone() {
                                    self.thumbnail_cell(
                                        ui,
                                        index,
                                        &focused_pages,
                                        &mut paint,
                                        THUMBNAIL_WIDTH,
                                    );
                                }
                                self.thumbnail_viewport.visible = visible;
                            });
                        });
                });
        }
        if let Some(focus_index) = paint.tapped {
            self.retry_image_at(focus_index);
            if crate::app::is_mobile() && focused_pages.contains(&focus_index) {
                self.toggle_thumbnail_check(ctx, focus_index);
            } else {
                self.focus_navigation(ctx, focus_index);
                return;
            }
        }
        let candidate = paint
            .missing
            .map(|path| (path, media::Urgency::VisibleThumbnail))
            .or_else(|| {
                self.warm_thumbnail_candidate()
                    .map(|path| (path, media::Urgency::RangeThumbnail))
            });
        if let Some((path, urgency)) = candidate {
            #[cfg(any(target_os = "ios", test))]
            if self.ios_photos_refreshing() {
                return;
            }
            if !self.memory_policy.background_allowed() || self.listing.is_some() || self.renaming()
            {
                if self.thumb_ticket.take().is_some() {
                    self.media.clear_thumbnail();
                }
                return;
            }
            let interacting = self.touch_gesture.active() || self.mobile_swipe.is_some();
            if interacting
                && self.thumb_urgency == media::Urgency::RangeThumbnail
                && self.thumb_ticket.take().is_some()
            {
                self.media.clear_thumbnail();
            }
            if interacting
                || self.details.pending()
                || self.library.thumbnails_pending()
                || self.current_images_pending()
            {
                return;
            }
            if self.thumb_ticket.as_ref().is_none_or(|(_, p)| p != &path) {
                let reserved = (THUMBNAIL_DECODE_SIDE * THUMBNAIL_DECODE_SIDE * 4) as usize;
                self.trim_cache(reserved);
                if self.cache_bytes().saturating_add(reserved) > self.cache_budget() {
                    return;
                }
                let id =
                    self.media
                        .request_thumbnail_with(path.clone(), THUMBNAIL_DECODE_SIDE, urgency);
                self.thumb_ticket = Some((id, path));
                self.thumb_urgency = urgency;
            }
        }
    }
}
