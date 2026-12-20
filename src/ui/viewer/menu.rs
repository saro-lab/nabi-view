use super::*;

const GROUPS: &[(&str, &[&str])] = &[
    ("menu-basic", &["open", "settings"]),
    ("menu-size", &["fit", "width", "height", "fill", "actual"]),
    ("menu-layout", &["single", "spread-left", "spread-right"]),
    (
        "menu-position",
        &[
            "rotate-right",
            "rotate-left",
            "flip-horizontal",
            "flip-vertical",
        ],
    ),
    (
        "menu-macros",
        &["normalize-names", "convert-images", "trash", "undo-trash"],
    ),
];
const GAP: f32 = 8.;
const LABEL_INSET: f32 = 36.;

impl Viewer {
    pub(super) fn default_menu_visible(&self) -> bool {
        self.files.is_empty()
            && self.listing.is_none()
            && !self.settings_open
            && !self.library.modal()
            && !self.dialog_open()
            && !self.random_prompt
            && self.zoom_input.is_none()
            && self.file_job.is_none()
    }

    pub(super) fn menu_visible(&self) -> bool {
        self.menu_open || self.default_menu_visible()
    }

    pub(super) fn menu_window(&mut self, ctx: &egui::Context) {
        if !self.menu_visible() {
            return;
        }
        let default_menu = self.default_menu_visible();

        let mut selected = None;
        let mut close = false;
        let dismissed = overlay::show_menu(ctx, self.fullscreen, default_menu, |ui| {
            if default_menu {
                if overlay::compact(ctx) {
                    crate::ui::direction::window_header(ui, |ui| {
                        ui.heading(tr("menu"));
                    });
                    ui.add_space(4.);
                }
            } else {
                close = overlay::header(ui, "menu", "menu-close");
            }
            egui::ScrollArea::vertical()
                .id_salt("command-menu-scroll")
                .max_height(ui.available_height().max(1.))
                .auto_shrink([false, false])
                .scroll_source(scroll_source(crate::app::is_mobile()))
                .show(ui, |ui| {
                    let width = (ui.available_width() - 14.).max(100.);
                    let columns = ((width + GAP) / (117. + GAP)).floor().clamp(1., 5.) as usize;
                    let tile_width = (width - GAP * (columns - 1) as f32) / columns as f32;
                    ui.spacing_mut().item_spacing = egui::vec2(GAP, 3.);
                    for (index, &(title, group)) in GROUPS.iter().enumerate() {
                        ui.add_space(if index == 0 { 8. } else { 20. });
                        ui.allocate_ui_with_layout(
                            egui::vec2(width, 24.),
                            crate::ui::direction::flow(),
                            |ui| {
                                group_title(ui, tr(title));
                            },
                        );
                        for row in group.chunks(columns) {
                            crate::ui::direction::horizontal(ui, |ui| {
                                for &id in row {
                                    let keys = if crate::app::is_mobile() {
                                        String::new()
                                    } else {
                                        self.shortcut_text(id)
                                    };
                                    if tile(
                                        ui,
                                        id,
                                        tr(command_label(id)),
                                        &keys,
                                        tile_width,
                                        self.menu_active(id),
                                        self.command_available(id)
                                            && (self.landscape || !is_layout_command(id)),
                                    )
                                    .clicked()
                                    {
                                        selected = Some(id);
                                    }
                                }
                            });
                        }
                    }
                });
        });
        if close || dismissed || selected.is_some() {
            self.menu_open = false;
            self.release_held_input();
        }
        if let Some(id) = selected {
            self.run(id, ctx);
        }
    }

    fn menu_active(&self, id: &str) -> bool {
        match id {
            "fit" | "width" | "height" | "fill" | "actual" => {
                self.zoom_override.is_none() && self.settings.view_mode == id
            }
            "single" => !self.settings.spread,
            "spread-left" => self.settings.spread && self.settings.rtl,
            "spread-right" => self.settings.spread && !self.settings.rtl,
            "flip-horizontal" => self.settings.flip_horizontal,
            "flip-vertical" => self.settings.flip_vertical,
            _ => false,
        }
    }
}

fn group_title(ui: &mut egui::Ui, title: &str) {
    let color = Color32::from_gray(195);
    let label = egui::Label::new(RichText::new(title).size(12.).color(color));
    let (pos, galley, response) = label.layout_in_ui(ui);
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Label, true, title));
    if ui.is_rect_visible(response.rect) {
        ui.painter().galley(pos, galley.clone(), color);
        ui.painter()
            .galley(pos + egui::vec2(0.65, 0.), galley, color);
    }
}

fn tile(
    ui: &mut egui::Ui,
    id: &str,
    label: &str,
    keys: &str,
    width: f32,
    active: bool,
    available: bool,
) -> egui::Response {
    let (_, rect) = ui.allocate_space(egui::vec2(
        width,
        if crate::app::is_mobile() {
            TOUCH_TARGET
        } else {
            31.
        },
    ));
    let response = ui.interact(
        rect,
        egui::Id::unique(("menu-command", id)),
        egui::Sense::click(),
    );
    response.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, true, active, label));
    if ui.is_rect_visible(rect) {
        let color = if !available {
            MUTED
        } else if active {
            ACCENT
        } else {
            INK
        };
        let painter = ui.painter();
        if response.hovered() || response.has_focus() {
            painter.rect_filled(rect, 6., Color32::from_white_alpha(22));
        }
        if response.has_focus() {
            focus_ring(painter, rect);
        }
        let rtl = crate::i18n::is_rtl();
        let x = if rtl {
            rect.right() - 14.
        } else {
            rect.left() + 14.
        };
        chrome_icons::paint(painter, egui::pos2(x, rect.center().y), id, color, active);
        let mut job = egui::text::LayoutJob::simple(
            label.to_owned(),
            FontId::proportional(13.),
            color,
            width - LABEL_INSET - 3.,
        );
        job.wrap.max_rows = 2;
        let text = painter.layout_job(job);
        let x = if rtl {
            rect.right() - LABEL_INSET - text.size().x
        } else {
            rect.left() + LABEL_INSET
        };
        painter.galley(
            egui::pos2(x, rect.center().y - text.size().y / 2.),
            text,
            color,
        );
    }
    if crate::app::is_mobile() {
        return response;
    }
    response.hover_text(if keys.is_empty() {
        label.to_owned()
    } else {
        format!("{label}\n{keys}")
    })
}
