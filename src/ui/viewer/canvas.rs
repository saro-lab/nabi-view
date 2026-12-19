use super::*;

fn image_points_per_pixel(ctx: &egui::Context) -> f32 {
    let native = if crate::app::is_mobile() {
        1.
    } else {
        ctx.native_pixels_per_point().unwrap_or(1.)
    };
    native / ctx.pixels_per_point()
}

#[derive(Default)]
struct PanBounds {
    min: Vec2,
    max: Vec2,
    top_aligned: bool,
}

impl PanBounds {
    fn can_pan(&self) -> bool {
        (self.max - self.min).max_elem() > 0.001
    }
}

fn image_pan_bounds(rect: Rect, slot: Rect) -> (Vec2, Vec2) {
    (
        (slot.max - rect.max).min(Vec2::ZERO),
        (slot.min - rect.min).max(Vec2::ZERO),
    )
}

impl Viewer {
    pub(super) fn opens_image_from_top(&self, size: Vec2) -> bool {
        self.settings.open_tall_images_from_top && size.y > 3. * size.x
    }

    pub(super) fn image_scale(&self, size: Vec2, slot: Vec2, ctx: &egui::Context) -> f32 {
        self.image_scale_for(size, slot, ctx, self.zoom, self.zoom_override)
    }

    pub(super) fn image_scale_for(
        &self,
        size: Vec2,
        slot: Vec2,
        ctx: &egui::Context,
        zoom: f32,
        zoom_override: Option<f32>,
    ) -> f32 {
        let unit = image_points_per_pixel(ctx);
        if let Some(zoom) = zoom_override {
            return zoom * unit;
        }
        let x = slot.x / size.x;
        if self.opens_image_from_top(size) {
            return x * zoom;
        }
        let y = slot.y / size.y;
        let factor = match self.settings.view_mode.as_str() {
            "actual" => return zoom * unit,
            "fill" => x.max(y),
            "width" => x,
            "height" => y,
            _ => x.min(y),
        };
        factor.min(self.settings.small_image_percent as f32 / 100. * unit) * zoom
    }

    pub(super) fn base_image_rect(
        &self,
        size: Vec2,
        shown: Vec2,
        slot: Rect,
        col: usize,
        spread: bool,
    ) -> Rect {
        let x = if !spread {
            slot.center().x
        } else if col == 0 {
            slot.right() - shown.x / 2.
        } else {
            slot.left() + shown.x / 2.
        };
        if self.opens_image_from_top(size) {
            Rect::from_min_size(egui::pos2(x - shown.x / 2., slot.top()), shown)
        } else {
            Rect::from_center_size(egui::pos2(x, slot.center().y), shown)
        }
    }

    pub(super) fn image_canvas(&self, screen: Rect) -> Rect {
        let reserve_controls = if crate::app::is_mobile() {
            !self.fullscreen
        } else {
            !self.hide_controls
        };
        if reserve_controls && !self.settings_open {
            return self.chrome_layout(screen).canvas;
        }
        self.unobstructed_rect(screen)
    }

    pub(super) fn update_fit_limit(&mut self, screen: Rect, pixels_per_point: f32) {
        let size = self.image_canvas(screen).size();
        if !size.is_finite()
            || size.x <= 0.
            || size.y <= 0.
            || !pixels_per_point.is_finite()
            || pixels_per_point <= 0.
        {
            return;
        }
        let pixels = (size.max_elem() * pixels_per_point).clamp(1024., MAX_DECODE_SIDE as f32);
        self.fit_limit = (pixels.ceil() as u32).div_ceil(512) * 512;
    }

    fn canvas_pan_bounds(&self, canvas: Vec2, ctx: &egui::Context) -> PanBounds {
        let (first, last) = self.focus_span();
        let spread = first != last;
        let slot = Rect::from_min_size(
            egui::Pos2::ZERO,
            egui::vec2(canvas.x / if spread { 2. } else { 1. }, canvas.y),
        );
        let transform = ImageTransform::from_settings(&self.settings);
        let mut bounds = PanBounds::default();
        for index in first..=last {
            let Some(picture) = self
                .files
                .get(index)
                .and_then(|path| self.pictures.get(path))
            else {
                continue;
            };
            let size = transform.size(egui::vec2(
                picture.original[0] as f32,
                picture.original[1] as f32,
            ));
            let shown = size * self.image_scale(size, slot.size(), ctx);
            let col = if self.settings.rtl {
                last - index
            } else {
                index - first
            };
            let rect = self.base_image_rect(size, shown, slot, col, spread);
            let (min, max) = image_pan_bounds(rect, slot);
            bounds.min = bounds.min.min(min);
            bounds.max = bounds.max.max(max);
            bounds.top_aligned |= self.opens_image_from_top(size);
        }
        bounds
    }

    pub(super) fn images_can_pan(&self, canvas: Vec2, ctx: &egui::Context) -> bool {
        self.canvas_pan_bounds(canvas, ctx).can_pan()
    }

    pub(super) fn vertical_pan_limits(
        &self,
        canvas: Vec2,
        ctx: &egui::Context,
    ) -> Option<(f32, f32)> {
        let bounds = self.canvas_pan_bounds(canvas, ctx);
        (bounds.top_aligned || bounds.max.y - bounds.min.y > 0.001)
            .then_some((bounds.min.y, bounds.max.y))
    }

    pub(super) fn zoom_percent(&self, ctx: &egui::Context) -> f32 {
        if let Some(zoom) = self.zoom_override {
            return zoom * 100.;
        }
        let Some(picture) = self
            .files
            .get(self.focus_index)
            .and_then(|p| self.pictures.get(p))
        else {
            return self.zoom * 100.;
        };
        let (a, b) = self.focus_span();
        let mut slot = self.image_canvas(ctx.viewport_rect()).size();
        if a != b {
            slot.x /= 2.;
        }
        self.image_scale(
            ImageTransform::from_settings(&self.settings).size(egui::vec2(
                picture.original[0] as f32,
                picture.original[1] as f32,
            )),
            slot,
            ctx,
        ) / image_points_per_pixel(ctx)
            * 100.
    }

    pub(super) fn change_zoom(&mut self, ctx: &egui::Context, factor: f32) {
        let percent = clamp_zoom_percent(self.zoom_percent(ctx) * factor);
        self.zoom_override = Some(percent / 100.);
    }

    pub(super) fn wheel_zoom(&mut self, ctx: &egui::Context, up: bool) -> bool {
        let before = self.zoom_percent(ctx);
        let next = clamp_zoom_percent(before * if up { ZOOM_STEP } else { 1. / ZOOM_STEP });
        let stopped = (before < 100. && next >= 100.) || (before > 100. && next <= 100.);
        self.zoom_override = Some(if stopped { 1. } else { next / 100. });
        ctx.request_repaint();
        stopped
    }

    fn metadata_overlays(&self, canvas: Rect) -> Vec<Rect> {
        let mut base = canvas.shrink(6.);
        if let Some(top) = self
            .folder_issue
            .as_ref()
            .and_then(|issue| issue.notice_top)
        {
            base.max.y = base.max.y.min(top - 6.).max(base.min.y);
        }
        if !crate::app::is_mobile()
            && self.controls_visible
            && self.hide_controls
            && !self.settings_open
        {
            base.min.y += TOP_BAR_HEIGHT;
        }
        let mut overlays = vec![Rect::from_min_max(
            base.min,
            egui::pos2(canvas.center().x, base.bottom()),
        )];
        let (first, last) = self.focus_span();
        if first != last {
            overlays.push(Rect::from_min_max(
                egui::pos2(canvas.center().x, base.top()),
                base.max,
            ));
        }
        overlays
    }

    fn reading_metadata(&self, ctx: &egui::Context, overlays: &[Rect]) -> bool {
        self.inspector.open
            && !self.transition_waiting
            && ctx
                .pointer_hover_pos()
                .is_some_and(|p| overlays.iter().any(|overlay| overlay.contains(p)))
    }

    pub(super) fn canvas(&mut self, root: &mut egui::Ui) {
        let ctx = &root.ctx().clone();
        #[cfg(any(target_os = "ios", test))]
        let source_refreshing = self.ios_photos_refreshing();
        #[cfg(not(any(target_os = "ios", test)))]
        let source_refreshing = false;
        if self.cache_budget() > 0
            && (self.zoom_override.is_some()
                || self.settings.view_mode == "actual"
                || self.zoom > 1.1)
        {
            self.trim_cache(self.cache_budget() / 3);
        }
        let detail_budget = if self.cache_budget() > 0 && !self.renaming() && !source_refreshing {
            self.cache_budget().saturating_sub(
                self.cache_bytes()
                    .saturating_sub(self.details.retained_bytes()),
            )
        } else {
            0
        };
        self.details
            .begin(ctx, self.render_state.as_ref(), detail_budget);
        let background = Color32::from_rgb(
            self.settings.background_rgb[0],
            self.settings.background_rgb[1],
            self.settings.background_rgb[2],
        );
        egui::CentralPanel::default()
            .frame(egui::Frame::NONE.fill(background))
            .show(root, |ui| {
                let screen = ui.available_rect_before_wrap();
                self.update_fit_limit(screen, ctx.pixels_per_point());
                let canvas = self.image_canvas(screen);
                let response = ui.allocate_rect(canvas, egui::Sense::click_and_drag());
                if self.files.is_empty() {
                    self.canvas_pointer(ctx, &response, false);
                    return;
                }
                if crate::app::is_mobile() {
                    let reading = self.reading_metadata(ctx, &self.metadata_overlays(canvas));
                    self.touch_canvas(ctx, &response, reading);
                }
                let ppp = ctx.pixels_per_point();
                let (first, last) = self.focus_span();
                let mut ids = vec![first];
                if first != last {
                    ids.push(last);
                    if self.settings.rtl {
                        ids.reverse();
                    }
                }
                let pending = ids.iter().any(|&index| {
                    let path = &self.files[index];
                    !self.pictures.contains_key(path) && !self.failures.contains_key(path)
                });
                self.transition_waiting = pending && !self.presentation.images.is_empty();
                let image_transform = ImageTransform::from_settings(&self.settings);
                if self.paint_mobile_swipe(ui, canvas, background) {
                } else if self.transition_waiting {
                    self.presentation.paint(
                        ui,
                        canvas,
                        image_transform,
                        background,
                        self.settings.transparency_checker,
                    );
                } else {
                    let pan_bounds = self.canvas_pan_bounds(canvas.size(), ctx);
                    if !pan_bounds.can_pan() {
                        self.pan = Vec2::ZERO;
                        if matches!(self.canvas_drag, Some(CanvasDrag::Image { .. })) {
                            self.canvas_drag = None;
                        }
                    } else if pan_bounds.top_aligned {
                        self.pan = self.pan.clamp(pan_bounds.min, pan_bounds.max);
                    }
                    let mut presented = Vec::new();
                    let spread = ids.len() > 1;
                    let width = canvas.width() / ids.len() as f32;
                    for (col, &index) in ids.iter().enumerate() {
                        let slot = Rect::from_min_size(
                            canvas.min + egui::vec2(width * col as f32, 0.),
                            egui::vec2(width, canvas.height()),
                        );
                        let path = &self.files[index];
                        if let Some(p) = self.pictures.get(path) {
                            let size = image_transform
                                .size(egui::vec2(p.original[0] as f32, p.original[1] as f32));
                            let factor = self.image_scale(size, slot.size(), ctx);
                            let shown = size * factor;
                            let rect = self.base_image_rect(size, shown, slot, col, spread);
                            let pan = if spread && pan_bounds.top_aligned {
                                let (min, max) = image_pan_bounds(rect, slot);
                                self.pan.clamp(min, max)
                            } else {
                                self.pan
                            };
                            let mut rect = rect.translate(pan);
                            if (factor * ppp - 1.).abs() < 0.0001 {
                                rect = Rect::from_min_size(
                                    egui::pos2(
                                        (rect.min.x * ppp).round() / ppp,
                                        (rect.min.y * ppp).round() / ppp,
                                    ),
                                    shown,
                                );
                            }
                            if self.settings.transparency_checker {
                                crate::ui::transparency::paint(
                                    &ui.painter().with_clip_rect(slot),
                                    rect,
                                    12.,
                                );
                            }
                            image_transform.paint(
                                &ui.painter().with_clip_rect(slot),
                                p.hdr
                                    .as_ref()
                                    .filter(|hdr| hdr.active())
                                    .map_or_else(|| p.handle.id(), |hdr| hdr.id()),
                                rect,
                            );
                            presented.push(PresentedImage {
                                hdr: p.hdr.clone(),
                                handle: p.handle.clone(),
                                rect,
                                clip: slot,
                                backdrop: rect,
                            });
                            let source_px_per_texel =
                                p.original[0] as f32 / p.handle.resolution_vec2().x;
                            let needs_detail = factor * ppp * source_px_per_texel > 1.02
                                && source_px_per_texel > 1.02;
                            if needs_detail && p.animation.is_none() {
                                if let Some(layer) = self.details.paint(
                                    col,
                                    path,
                                    p.original,
                                    rect,
                                    slot,
                                    image_transform,
                                    ctx,
                                    ui,
                                    background,
                                    self.settings.transparency_checker,
                                    1. / source_px_per_texel,
                                ) {
                                    presented.push(layer);
                                }
                            }
                        } else {
                            let error = self.failures.get(path);
                            let caption = match error {
                                Some(error) => format!(
                                    "{}\nERROR\n{}",
                                    path.file_name().unwrap_or_default().to_string_lossy(),
                                    error
                                ),
                                None => tr("opening-image-dialog").to_owned(),
                            };
                            ui.painter().with_clip_rect(slot).text(
                                slot.center(),
                                egui::Align2::CENTER_CENTER,
                                caption,
                                FontId::proportional(14.),
                                MUTED,
                            );
                        }
                    }
                    self.presentation = Presentation {
                        images: presented,
                        canvas: Some(canvas),
                        pan: self.pan,
                        image_transform,
                    };
                }
                #[cfg(not(any(windows, target_os = "linux")))]
                if !self.settings_open
                    && self.presentation.images.iter().any(|image| {
                        image.hdr.is_some() && image.rect.intersect(image.clip).is_positive()
                    })
                {
                    ctx.request_repaint_after(std::time::Duration::from_millis(500));
                }
                let overlays = self.metadata_overlays(canvas);
                let reading = self.reading_metadata(ctx, &overlays);
                if !self.transition_waiting
                    && !self.settings_open
                    && !source_refreshing
                    && (self.inspector.open || !pending)
                {
                    let visible: Vec<_> = ids.iter().map(|&i| self.files[i].as_path()).collect();
                    self.inspector.observe(ctx, &visible);
                    if self.inspector.open {
                        self.inspector.configure(
                            self.settings.metadata_font_size,
                            self.settings.reduce_motion,
                        );
                        let copied = self.inspector.show(ui, &overlays);
                        if copied {
                            self.show_toast(ctx, tr("copied"));
                        }
                    }
                }
                if crate::app::is_mobile() {
                    return;
                }
                self.canvas_pointer(ctx, &response, reading);
                if !reading
                    && !self.settings_open
                    && !self.overlay_open()
                    && !self.popup_open_at_input
                {
                    if response.double_clicked() {
                        let action = self.settings.mouse.double_click.clone();
                        self.mouse_click(ctx, &action);
                    }
                    if response.hovered()
                        && ctx.input(|i| i.focused)
                        && self.zoom_input.is_none()
                        && !ctx.any_popup_open()
                    {
                        let mut stopped_at_actual = false;
                        for event in ctx.input(|i| i.events.clone()) {
                            match event {
                                egui::Event::MouseWheel {
                                    delta, modifiers, ..
                                } => {
                                    let scroll = if modifiers.shift && delta.y == 0. {
                                        delta.x
                                    } else {
                                        delta.y
                                    };
                                    if !scroll.is_finite() || scroll == 0. {
                                        continue;
                                    }
                                    let mouse = &self.settings.mouse;
                                    let action = if modifiers.command {
                                        &mouse.primary_wheel
                                    } else if modifiers.shift {
                                        &mouse.shift_wheel
                                    } else {
                                        &mouse.wheel
                                    };
                                    let up = (scroll > 0.) != mouse.reverse_wheel;
                                    match action.as_str() {
                                        "zoom" if !stopped_at_actual => {
                                            stopped_at_actual = self.wheel_zoom(ctx, up);
                                        }
                                        "page" => self.move_page(ctx, !up),
                                        "select-page" => {
                                            self.run(
                                                if up { "check-prev" } else { "check-next" },
                                                ctx,
                                            );
                                        }
                                        _ => {}
                                    }
                                }
                                egui::Event::Zoom(factor) if factor.is_finite() && factor > 0. => {
                                    self.change_zoom(ctx, factor);
                                }
                                _ => {}
                            }
                        }
                    }
                }
            });
        self.details.finish();
        if self.details.pending() {
            self.cancel_prefetch();
            self.media.clear_thumbnail();
            self.thumb_ticket = None;
        }
    }

    fn drag_action(&self, modifiers: egui::Modifiers) -> &str {
        let mouse = &self.settings.mouse;
        if modifiers.ctrl || modifiers.command {
            &mouse.primary_drag
        } else {
            &mouse.drag
        }
    }

    fn over_image(&self, point: egui::Pos2) -> bool {
        self.presentation
            .images
            .iter()
            .any(|image| image.rect.intersect(image.clip).contains(point))
    }

    pub(super) fn mouse_click(&mut self, ctx: &egui::Context, action: &str) {
        self.canvas_drag = None;
        self.release_held_input();
        match action {
            crate::core::settings::CLICK_MENU => self.menu_open = true,
            crate::core::settings::MOUSE_NONE => {}
            id if command_supported(id) => self.run(id, ctx),
            _ => {}
        }
    }

    pub(super) fn canvas_pointer(
        &mut self,
        ctx: &egui::Context,
        response: &egui::Response,
        reading: bool,
    ) {
        if crate::app::is_mobile() {
            self.touch_canvas(ctx, response, reading);
            return;
        }
        if self.settings_open
            || (self.overlay_open() && !self.default_menu_visible())
            || self.popup_open_at_input
            || self.zoom_input.is_some()
            || !ctx.input(|i| i.focused)
        {
            self.canvas_drag = None;
            return;
        }
        let can_pan = self.images_can_pan(response.rect.size(), ctx);
        if !reading {
            let mouse = &self.settings.mouse;
            let clicked = [
                (response.secondary_clicked(), &mouse.right_click),
                (response.middle_clicked(), &mouse.middle_click),
                (
                    response.clicked_by(egui::PointerButton::Extra1),
                    &mouse.back_button,
                ),
                (
                    response.clicked_by(egui::PointerButton::Extra2),
                    &mouse.forward_button,
                ),
            ]
            .into_iter()
            .find_map(|(clicked, action)| clicked.then(|| action.clone()));
            if let Some(action) = clicked {
                self.mouse_click(ctx, &action);
                return;
            }
        }
        if ctx.input(|i| i.pointer.primary_pressed()) {
            self.canvas_drag = None;
            if !reading && response.contains_pointer() {
                let press = ctx.input(|i| {
                    i.events.iter().find_map(|event| match event {
                        egui::Event::PointerButton {
                            pos,
                            button: egui::PointerButton::Primary,
                            pressed: true,
                            modifiers,
                        } => Some((*pos, *modifiers)),
                        _ => None,
                    })
                });
                if let Some((pointer_origin, modifiers)) = press {
                    let window = (!self.fullscreen).then_some(CanvasDrag::Window);
                    self.canvas_drag = match self.drag_action(modifiers) {
                        "pan" if can_pan && self.over_image(pointer_origin) => {
                            (!self.transition_waiting).then_some(CanvasDrag::Image {
                                pointer_origin,
                                pan_origin: self.pan,
                            })
                        }
                        "pan" | "window" => window,
                        _ => None,
                    };
                }
            }
        }
        match self.canvas_drag {
            Some(CanvasDrag::Window) if !self.fullscreen => {
                window_frame::drag(ctx, response);
            }
            Some(CanvasDrag::Image {
                pointer_origin,
                pan_origin,
            }) if response.dragged_by(egui::PointerButton::Primary)
                || response.drag_stopped_by(egui::PointerButton::Primary) =>
            {
                if let Some(pointer) = ctx.pointer_interact_pos() {
                    let pan = pan_origin + (pointer - pointer_origin);
                    if self.pan != pan {
                        self.pan = pan;
                        ctx.request_repaint();
                    }
                }
                ctx.set_cursor_icon(egui::CursorIcon::Grabbing);
            }
            _ => {
                if !reading
                    && can_pan
                    && !self.transition_waiting
                    && response.hovered()
                    && ctx
                        .pointer_hover_pos()
                        .is_some_and(|pointer| self.over_image(pointer))
                    && self.drag_action(ctx.input(|i| i.modifiers)) == "pan"
                {
                    ctx.set_cursor_icon(egui::CursorIcon::Grab);
                }
            }
        }
        if !ctx.input(|i| i.pointer.primary_down()) {
            self.canvas_drag = None;
        }
    }
}
