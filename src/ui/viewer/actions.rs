use super::*;

impl Viewer {
    fn scroll_image_vertical(&mut self, id: &str, ctx: &egui::Context) {
        let screen = self.mobile_viewport.unwrap_or_else(|| ctx.viewport_rect());
        let canvas = self.image_canvas(screen, ctx).size();
        let Some((bottom, top)) = self.vertical_pan_limits(canvas, ctx) else {
            if self.current_images_pending()
                && (self.presentation.images.is_empty()
                    || self
                        .presentation
                        .images
                        .iter()
                        .any(|image| self.opens_image_from_top(image.rect.size())))
            {
                return;
            }
            match id {
                "scroll-image-top" => self.run("first", ctx),
                "scroll-image-bottom" => self.run("last", ctx),
                _ => {}
            }
            return;
        };
        let current = self.pan.y.clamp(bottom, top);
        let target = match id {
            "scroll-image-up" => current + canvas.y * 0.1,
            "scroll-image-down" => current - canvas.y * 0.1,
            "scroll-image-page-up" => current + canvas.y,
            "scroll-image-page-down" => current - canvas.y,
            "scroll-image-top" => top,
            "scroll-image-bottom" => bottom,
            _ => return,
        };
        let target = target.clamp(bottom, top);
        if self.pan.y != target {
            self.pan.y = target;
            ctx.request_repaint();
        }
    }

    #[cfg(all(target_os = "macos", not(test)))]
    fn pick_mac_source(&mut self, folder: bool) {
        let initial = if folder {
            self.archive_source()
                .and_then(Path::parent)
                .or(self.folder.as_deref())
        } else {
            self.archive_source()
                .or(self.files.get(self.focus_index).map(PathBuf::as_path))
                .or(self.folder.as_deref())
        };
        let supported = [media::EXTENSIONS, crate::core::archive::EXTENSIONS].concat();
        match crate::platform::mac_access::select(folder, initial, &supported) {
            Ok(Some(selection)) => {
                for access in selection.access {
                    if folder && self.can_reconnect_folder(&access.path) {
                        self.mac_access = Some(access);
                        self.reconnect_folder();
                    } else if selection.warning.is_some() {
                        let previous = self.mac_access.take();
                        self.open(access.path.clone());
                        if self.mac_access.is_some() {
                            self.mac_access = Some(access);
                        } else {
                            self.mac_access = previous;
                        }
                    } else if self.open_from_user(access.path.clone()) {
                        self.library.open = false;
                    }
                }
                if let Some(error) = selection.warning {
                    self.last_error = error;
                }
            }
            Ok(None) => {}
            Err(error) => self.last_error = error,
        }
    }
    pub(super) fn run(&mut self, id: &str, ctx: &egui::Context) {
        if self.files.is_empty()
            && !(self.listing.is_some()
                && matches!(
                    id,
                    "prev" | "next" | "page-prev" | "page-next" | "check-prev" | "check-next"
                ))
            && matches!(
                id,
                "prev"
                    | "next"
                    | "page-prev"
                    | "page-next"
                    | "first"
                    | "last"
                    | "scroll-image-top"
                    | "scroll-image-bottom"
                    | "select-all"
                    | "check"
                    | "clear-selection"
                    | "check-prev"
                    | "check-next"
                    | "metadata"
                    | "bookmark"
                    | "share"
                    | "reveal"
                    | "move"
                    | "normalize-names"
                    | "convert-images"
                    | "trash"
                    | "slideshow"
                    | "random"
                    | "in"
                    | "out"
                    | "rotate-left"
                    | "rotate-right"
                    | "flip-horizontal"
                    | "flip-vertical"
            )
        {
            self.show_toast(ctx, tr("no-open-images"));
            return;
        }
        if !self.command_available(id) {
            if self.source_list_pending() || self.library.opening_preview_active() {
                self.show_toast(ctx, tr("rename-wait-for-list"));
            } else if id == "normalize-names" {
                self.show_toast(ctx, tr("rename-invalid-source"));
            }
            return;
        }
        if !self.landscape && is_layout_command(id) {
            self.show_toast(
                ctx,
                crate::i18n::value_label("layout", tr("orientation-landscape")),
            );
            return;
        }
        if self.blocked_in_archive(ctx, id) {
            return;
        }
        #[cfg(target_os = "ios")]
        if matches!(id, "open-image" | "folder") {
            self.cancel_ios_recovery();
        }
        if self.mobile_swipe.take().is_some() {
            self.touch_gesture.cancel();
        }
        match id {
            "select-all" => {
                if self.random {
                    self.show_toast(ctx, tr("checks-are-not-available-in-random-mode"));
                    return;
                }
                if self.listing.is_some() {
                    self.show_toast(ctx, tr("rename-wait-for-list"));
                    return;
                }
                self.check_navigation = None;
                self.checked.extend(self.files.iter().cloned());
            }
            "check" => self.toggle_focused_checks(ctx),
            "clear-selection" => self.clear_selection(ctx),
            "check-prev" | "check-next" => self.move_page_with_checks(ctx, id == "check-next"),
            "move" => self.open_move_dialog(ctx),
            "convert-images" => self.open_convert_dialog(ctx),
            "normalize-names" => self.open_rename_dialog_for_files(ctx),
            "trash" => self.trash_files(ctx),
            "undo-trash" => self.undo(ctx),
            "ai-workflow" => self.open_workflow(ctx),
            "metadata" => {
                if self.inspector.open {
                    self.inspector.close();
                } else {
                    self.inspector.open = true;
                }
                self.controls_hide_at = Some(0.);
            }
            "new-window" => {
                self.new_window(None);
            }
            "reveal" => self.reveal_current(ctx),
            "share" => {
                #[cfg(any(target_os = "ios", target_os = "android"))]
                if let Some(path) = self.files.get(self.focus_index) {
                    crate::platform::mobile::share(path);
                }
                #[cfg(not(any(target_os = "ios", target_os = "android")))]
                if crate::platform::reveal_file::supported() {
                    self.reveal_current(ctx);
                }
            }
            "orientation"
            | "orientation-auto"
            | "orientation-portrait"
            | "orientation-landscape" => {
                let mode = id.strip_prefix("orientation-").unwrap_or(
                    match self.settings.orientation.as_str() {
                        "auto" => "portrait",
                        "portrait" => "landscape",
                        _ => "auto",
                    },
                );
                self.settings.orientation = mode.into();
                self.save();
            }
            "close-window" => ctx.send_viewport_cmd(egui::ViewportCommand::Close),
            "close-all" => {
                let result = self
                    .close_signal
                    .as_mut()
                    .ok_or_else(|| {
                        "App state is unavailable; cannot close other windows.".to_owned()
                    })
                    .and_then(|signal| signal.broadcast());
                match result {
                    Ok(()) => self.request_graceful_close(ctx),
                    Err(error) => self.last_error = error,
                }
            }
            "minimize" => {
                #[cfg(all(target_os = "macos", not(test)))]
                crate::platform::mac_open::minimize();
                #[cfg(any(not(target_os = "macos"), test))]
                ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(true));
            }
            "maximize" => {
                if self.fullscreen {
                    return;
                }
                let maximized = ctx.input(|i| i.viewport().maximized.unwrap_or(false));
                ctx.send_viewport_cmd(egui::ViewportCommand::Maximized(!maximized));
            }
            "open-image" => {
                #[cfg(any(target_os = "ios", target_os = "android"))]
                crate::platform::mobile::pick();
                #[cfg(all(target_os = "macos", not(test)))]
                self.pick_mac_source(false);
                #[cfg(not(any(
                    target_os = "ios",
                    target_os = "android",
                    all(target_os = "macos", not(test))
                )))]
                {
                    let archives = crate::core::archive::EXTENSIONS;
                    let supported = [media::EXTENSIONS, archives].concat();
                    let mut dialog = rfd::FileDialog::new()
                        .add_filter(tr("images-and-archives"), &supported)
                        .add_filter(tr("images"), media::EXTENSIONS)
                        .add_filter(tr("archives"), archives);
                    let shown = self
                        .archive_source()
                        .or(self.files.get(self.focus_index).map(PathBuf::as_path));
                    if let Some(path) = shown {
                        if let Some(folder) = path.parent() {
                            dialog = dialog.set_directory(folder);
                        }
                        if let Some(name) = path.file_name().and_then(|name| name.to_str()) {
                            dialog = dialog.set_file_name(name);
                        }
                    } else if let Some(folder) = self.folder.as_deref().filter(|f| f.is_dir()) {
                        dialog = dialog.set_directory(folder);
                    }
                    if let Some(paths) = dialog.pick_files() {
                        for path in paths {
                            if self.open_from_user(path) {
                                self.library.open = false;
                            }
                        }
                    }
                }
            }
            "folder" => {
                #[cfg(any(target_os = "ios", target_os = "android"))]
                crate::platform::mobile::pick_folder();
                #[cfg(all(target_os = "macos", not(test)))]
                self.pick_mac_source(true);
                #[cfg(not(any(
                    target_os = "ios",
                    target_os = "android",
                    all(target_os = "macos", not(test))
                )))]
                if let Some(p) = rfd::FileDialog::new().pick_folder()
                    && self.open_from_user(p)
                {
                    self.library.open = false;
                }
            }
            "open" if crate::app::is_mobile() => self.open_mobile_home(ctx),
            "open" => {
                self.menu_open = false;
                self.settings_open = false;
                self.library.open = !self.library.open;
                if self.library.open {
                    self.remember_page();
                    self.reload_library();
                }
            }
            "bookmark" => self.open_bookmark_dialog(),
            "prev" => self.move_page(ctx, false),
            "next" => self.move_page(ctx, true),
            "page-prev" => self.move_single_page(ctx, false),
            "page-next" => self.move_single_page(ctx, true),
            "first" => self.focus_navigation(ctx, 0),
            "last" => self.focus_navigation(ctx, self.files.len().saturating_sub(1)),
            "scroll-image-up"
            | "scroll-image-down"
            | "scroll-image-page-up"
            | "scroll-image-page-down"
            | "scroll-image-top"
            | "scroll-image-bottom" => self.scroll_image_vertical(id, ctx),
            "single" | "spread-left" | "spread-right" => {
                self.check_navigation = None;
                if self.settings.spread != (id != "single") {
                    self.spread_shifted = false;
                }
                self.settings.spread = id != "single";
                self.settings.rtl = id == "spread-left";
                self.pan = Vec2::ZERO;
                self.save();
            }
            "rotate-right" | "rotate-left" => {
                self.settings.rotation_quarter_turns = (self.settings.rotation_quarter_turns
                    + if id == "rotate-right" { 1 } else { 3 })
                    % 4;
                std::mem::swap(
                    &mut self.settings.flip_horizontal,
                    &mut self.settings.flip_vertical,
                );
                self.pan = Vec2::ZERO;
                self.canvas_drag = None;
                self.details.clear();
                self.save();
            }
            "flip-horizontal" => {
                self.settings.flip_horizontal = !self.settings.flip_horizontal;
                self.save();
            }
            "flip-vertical" => {
                self.settings.flip_vertical = !self.settings.flip_vertical;
                self.save();
            }
            "spread" => {
                self.check_navigation = None;
                if !self.settings.spread || self.settings.rtl {
                    self.spread_shifted = false;
                }
                if !self.settings.spread {
                    self.settings.spread = true;
                    self.settings.rtl = false;
                } else if !self.settings.rtl {
                    self.settings.rtl = true;
                } else {
                    self.settings.spread = false;
                    self.settings.rtl = false;
                }
                self.pan = Vec2::ZERO;
                self.save();
            }
            "rtl" => {
                self.check_navigation = None;
                self.settings.rtl = !self.settings.rtl;
                self.save();
            }
            "cover" => {
                self.check_navigation = None;
                self.spread_shifted = false;
                self.settings.cover = !self.settings.cover;
                self.save();
            }
            "random" => {
                if !self.random && !self.checked.is_empty() {
                    self.random_prompt = true;
                    self.release_held_input();
                } else {
                    self.toggle_random();
                }
            }
            "slideshow" => {
                self.slideshow = !self.slideshow;
                self.slide_deadline = None;
            }
            "slideshow-decrease" | "slideshow-increase" => {
                let interval = if id == "slideshow-decrease" {
                    self.settings.slide_ms.saturating_sub(limits::TIME_STEP_MS)
                } else {
                    self.settings.slide_ms.saturating_add(limits::TIME_STEP_MS)
                }
                .clamp(*limits::TIME_MS.start(), *limits::TIME_MS.end());
                if interval != self.settings.slide_ms {
                    self.settings.slide_ms = interval;
                    self.slide_deadline = None;
                    self.save();
                }
                self.show_slide_interval_toast(ctx);
            }
            "fit" | "fill" | "actual" | "width" | "height" => {
                self.settings.view_mode = id.to_owned();
                self.zoom = 1.0;
                self.zoom_override = None;
                self.zoom_input = None;
                self.pan = Vec2::ZERO;
                self.save();
            }
            "in" => self.change_zoom(ctx, ZOOM_STEP),
            "out" => self.change_zoom(ctx, 1. / ZOOM_STEP),
            "fullscreen" => {
                #[cfg(target_os = "macos")]
                if self.native_fullscreen {
                    ctx.send_viewport_cmd(egui::ViewportCommand::Fullscreen(false));
                    return;
                }
                #[cfg(any(target_os = "ios", target_os = "android"))]
                {
                    self.fullscreen = !self.fullscreen;
                }
                #[cfg(not(any(target_os = "ios", target_os = "android")))]
                {
                    self.fullscreen =
                        !ctx.input(|i| i.viewport().fullscreen.unwrap_or(self.fullscreen));
                    #[cfg(all(target_os = "macos", not(test)))]
                    {
                        self.fullscreen = crate::platform::mac_open::fullscreen(
                            self.fullscreen,
                            self.settings.blackout_other_monitors,
                        );
                    }
                    #[cfg(any(not(target_os = "macos"), test))]
                    ctx.send_viewport_cmd(egui::ViewportCommand::Fullscreen(self.fullscreen));
                }
            }
            "chrome" => {
                self.controls_pinned = !self.fixed_controls();
                self.controls_hide_at = Some(0.);
                if !self.controls_pinned {
                    self.inspector.close();
                }
            }
            "settings" => {
                self.settings_open = !self.settings_open;
                self.close_shortcut_editing();
            }
            "remember" => {
                self.settings.remember_recent = !self.settings.remember_recent;
                self.save();
            }
            "clear" => self.library.clear_prompt = true,
            "export" => {
                #[cfg(any(target_os = "ios", target_os = "android"))]
                if let Some(store) = &self.store {
                    match crate::platform::mobile::settings_export_path()
                        .and_then(|path| store.export(&path, &self.settings).map(|()| path))
                    {
                        Ok(path) => crate::platform::mobile::export_settings(&path),
                        Err(error) => self.last_error = error,
                    }
                }
                #[cfg(not(any(target_os = "ios", target_os = "android")))]
                if let Some(path) = rfd::FileDialog::new()
                    .set_file_name("nabi-view-settings.json")
                    .add_filter("JSON", &["json"])
                    .save_file()
                    && let Some(store) = &self.store
                    && let Err(e) = store.export(&path, &self.settings)
                {
                    self.last_error = e;
                }
            }
            "import" => {
                #[cfg(any(target_os = "ios", target_os = "android"))]
                crate::platform::mobile::import_settings();
                #[cfg(not(any(target_os = "ios", target_os = "android")))]
                if let Some(path) = rfd::FileDialog::new()
                    .add_filter("JSON", &["json"])
                    .pick_file()
                {
                    self.import_settings_from(&path);
                }
            }
            "about" | "licenses" => {
                self.menu_open = false;
                self.library.open = false;
                self.library.dialog = None;
                self.move_dialog = None;
                self.settings_open = true;
                self.settings_section = settings::ABOUT_SECTION;
                self.close_shortcut_editing();
                self.zoom_input = None;
            }
            _ => {}
        }
        self.show_action_toast(id, ctx);
    }

    fn reveal_current(&mut self, ctx: &egui::Context) {
        if self.reveal_job.is_none()
            && crate::platform::reveal_file::supported()
            && let Some(path) = self
                .archive_source()
                .map(Path::to_owned)
                .or_else(|| self.files.get(self.focus_index).cloned())
        {
            let (sender, receiver) = std::sync::mpsc::channel();
            let context = ctx.clone();
            match std::thread::Builder::new()
                .name("file-manager".into())
                .spawn(move || {
                    let _ = sender.send(crate::platform::reveal_file::reveal(&path));
                    context.request_repaint();
                }) {
                Ok(_) => self.reveal_job = Some(receiver),
                Err(error) => self.last_error = error.to_string(),
            }
        }
    }

    pub(super) fn poll_reveal(&mut self) {
        use std::sync::mpsc::TryRecvError;
        let Some(receiver) = &self.reveal_job else {
            return;
        };
        let result = match receiver.try_recv() {
            Ok(result) => result,
            Err(TryRecvError::Empty) => return,
            Err(TryRecvError::Disconnected) => Err(tr("file-manager-request-failed").into()),
        };
        self.reveal_job = None;
        if let Err(error) = result {
            self.last_error = error;
        }
    }

    pub(super) fn import_settings_from(&mut self, path: &Path) {
        let Some(store) = &self.store else { return };
        match store.import(path).and_then(|settings| {
            validate_keys(&settings)?;
            store.replace_from_import(&settings)?;
            Ok(settings)
        }) {
            Ok(settings) => self.replace_settings(settings),
            Err(error) => self.last_error = error,
        }
    }

    pub(super) fn replace_settings(&mut self, settings: Settings) {
        let language_changed = self.settings.language != settings.language;
        self.settings = settings;
        self.sync_disk_cache();
        self.release_held_input();
        self.close_shortcut_editing();
        if language_changed {
            crate::i18n::set_language(self.settings.language.clone());
            crate::platform::locale::set_application_language(&self.settings.language);
        }
        self.focus(self.focus_index);
    }
}
