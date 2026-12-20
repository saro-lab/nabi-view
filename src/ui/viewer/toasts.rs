use super::*;

impl Viewer {
    pub fn show_toast(&mut self, ctx: &egui::Context, message: impl Into<String>) {
        self.toast = Some(Toast {
            message: message.into(),
            deadline: std::time::Instant::now()
                + std::time::Duration::from_millis(self.settings.toast_ms as u64),
            image: self.files.get(self.focus_index).cloned(),
            keep_on_slideshow: false,
        });
        ctx.request_repaint();
    }

    pub(super) fn show_setting_toast(&mut self, ctx: &egui::Context, message: impl Into<String>) {
        self.show_toast(ctx, message);
        if let Some(toast) = &mut self.toast {
            toast.keep_on_slideshow = true;
        }
    }

    pub(super) fn show_slide_interval_toast(&mut self, ctx: &egui::Context) {
        self.show_setting_toast(
            ctx,
            crate::i18n::value_label(
                "slide-interval",
                &format!(
                    "{:.1}{}",
                    self.settings.slide_ms as f64 / 1000.,
                    crate::i18n::seconds_suffix()
                ),
            ),
        );
    }

    pub(super) fn show_action_toast(&mut self, id: &str, ctx: &egui::Context) {
        let toggle = |label, enabled| {
            crate::i18n::value_label(label, tr(if enabled { "on" } else { "off" }))
        };
        let message = match id {
            "single" | "spread-left" | "spread-right" | "spread" => {
                let layout = if !self.settings.spread {
                    "single-page-view"
                } else if self.settings.rtl {
                    "spread-left"
                } else {
                    "spread-right"
                };
                crate::i18n::value_label("layout", tr(layout))
            }
            id if limits::VIEW_MODES.contains(&id) => {
                crate::i18n::value_label("image-display", tr(command_label(id)))
            }
            "in" | "out" => crate::i18n::value_label(
                "zoom",
                &format!("{}%", format_zoom_percent(self.zoom_percent(ctx))),
            ),
            "rotate-right" | "rotate-left" => crate::i18n::value_label(
                "image-rotation",
                &format!("{}°", self.settings.rotation_quarter_turns as u16 * 90),
            ),
            "flip-horizontal" => toggle("flip-horizontally", self.settings.flip_horizontal),
            "flip-vertical" => toggle("flip-vertically", self.settings.flip_vertical),
            "rtl" => crate::i18n::value_label(
                "reading-direction",
                tr(if self.settings.rtl {
                    "right-to-left"
                } else {
                    "left-to-right"
                }),
            ),
            "cover" => toggle("show-first-page-alone", self.settings.cover),
            "slideshow" => toggle("slideshow", self.slideshow),
            "random" if !self.random_prompt => toggle("random-order", self.random),
            "fullscreen" => toggle("full-screen", self.fullscreen),
            "orientation"
            | "orientation-auto"
            | "orientation-portrait"
            | "orientation-landscape" => crate::i18n::value_label(
                "screen-orientation",
                tr(orientation_command(&self.settings.orientation)),
            ),
            "maximize" => tr(if ctx.input(|i| i.viewport().maximized.unwrap_or(false)) {
                "window-restored"
            } else {
                "window-maximized"
            })
            .to_owned(),
            "chrome" => toggle("pin-controls", self.settings.controls_pinned),
            "metadata" => toggle("image-metadata", self.inspector.open),
            "remember" => toggle("remember-recent-items", self.settings.remember_recent),
            "select-all" | "check" | "check-prev" | "check-next"
                if !self.random && !self.files.is_empty() =>
            {
                crate::i18n::format(
                    "value-label",
                    &[
                        ("label", tr("checked-images")),
                        ("value", &self.checked.len().to_string()),
                    ],
                )
            }
            _ => return,
        };
        if matches!(id, "in" | "out") {
            self.show_toast(ctx, message);
        } else {
            self.show_setting_toast(ctx, message);
        }
    }

    pub(super) fn folder_notice(&mut self, ctx: &egui::Context) {
        if self.folder_issue.is_none() {
            return;
        }
        let bounds = self.chrome_layout(ctx.viewport_rect(), ctx).canvas;
        let hidden = self.listing.is_some() || self.settings_open || self.overlay_open();
        let Some(issue) = &mut self.folder_issue else {
            return;
        };
        issue.notice_top = None;
        if issue.dismissed || hidden {
            return;
        }
        let limited = issue.error == media::FolderError::AccessDenied && self.files.len() == 1;
        let message = if limited {
            tr("photo-access-limited")
        } else {
            tr("this-folder-is-unavailable-use-open-folder-to-locate-it")
        };
        let mut open = false;
        let mut dismiss = false;
        let response = egui::Area::new(egui::Id::unique("folder-access"))
            .order(egui::Order::Foreground)
            .movable(false)
            .pivot(egui::Align2::CENTER_BOTTOM)
            .fixed_pos(bounds.center_bottom() - egui::vec2(0., 8.))
            .constrain_to(bounds)
            .show(ctx, |ui| {
                egui::Frame::popup(ui.style())
                    .fill(BAR)
                    .inner_margin(8.)
                    .show(ui, |ui| {
                        ui.set_max_width((bounds.width() - 36.).clamp(0., 520.));
                        let size = egui::vec2(ui.available_width(), ui.spacing().interact_size.y);
                        ui.allocate_ui_with_layout(
                            size,
                            crate::ui::direction::flow().with_main_wrap(true),
                            |ui| {
                                let label = ui.label(RichText::new(message).color(INK));
                                match &issue.error {
                                    media::FolderError::AccessDenied if limited => {
                                        label.on_hover_text(tr("single-image-access"));
                                    }
                                    media::FolderError::Other(error) => {
                                        label.on_hover_text(error);
                                    }
                                    _ => {}
                                }
                                open = ui
                                    .button(RichText::new(tr("open-folder")).color(ACCENT))
                                    .clicked();
                                dismiss =
                                    ui.button("×").on_hover_text(tr("access-close")).clicked();
                            },
                        );
                    });
            });
        issue.dismissed = dismiss;
        issue.notice_top = Some(response.response.rect.top());
        if open {
            self.run("folder", ctx);
        }
    }

    pub(super) fn notice_overlay(&mut self, ctx: &egui::Context) {
        if self.last_error.is_empty() {
            return;
        }
        let layout = self.chrome_layout(ctx.viewport_rect(), ctx);
        let bounds = layout.canvas;
        egui::Area::new(egui::Id::unique("notice"))
            .order(egui::Order::Foreground)
            .fixed_pos(bounds.min + egui::vec2(14., 5.))
            .constrain_to(bounds)
            .show(ctx, |ui| {
                ui.set_max_width((bounds.width() - 28.).max(0.));
                ui.horizontal_wrapped(|ui| {
                    if ui.small_button("×").clicked() {
                        self.last_error.clear();
                    }
                    ui.label(
                        RichText::new(crate::i18n::value_label("error-details", &self.last_error))
                            .color(WARNING),
                    );
                });
            });
    }

    pub(super) fn toast_overlay(&mut self, ctx: &egui::Context, chrome_visible: bool) {
        let Some(toast) = &self.toast else { return };
        let now = std::time::Instant::now();
        if now >= toast.deadline || toast.image.as_ref() != self.files.get(self.focus_index) {
            self.toast = None;
            return;
        }
        ctx.request_repaint_after(toast.deadline - now);
        let screen = ctx.viewport_rect();
        let bounds = if chrome_visible {
            self.chrome_layout(screen, ctx).canvas
        } else {
            self.unobstructed_rect(screen)
        };
        let rtl = crate::i18n::is_rtl();
        let (align, position) = if rtl {
            (
                egui::Align2::LEFT_TOP,
                bounds.left_top() + egui::vec2(14., 5.),
            )
        } else {
            (
                egui::Align2::RIGHT_TOP,
                bounds.right_top() + egui::vec2(-14., 5.),
            )
        };
        egui::Area::new(egui::Id::unique("viewer-toast"))
            .order(egui::Order::Tooltip)
            .pivot(align)
            .fixed_pos(position)
            .constrain_to(bounds)
            .interactable(false)
            .show(ctx, |ui| {
                egui::Frame::popup(ui.style()).show(ui, |ui| {
                    ui.set_max_width((bounds.width() - 48.).clamp(0., 360.));
                    ui.label(RichText::new(&toast.message).color(INK));
                });
            });
    }
}
