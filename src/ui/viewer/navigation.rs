use super::*;

fn unsupported_image(path: &Path) -> String {
    crate::i18n::format("unsupported-image", &[("path", &path.to_string_lossy())])
}

impl Viewer {
    pub fn new_window(&mut self, path: Option<&Path>) -> bool {
        if crate::app::is_mobile() {
            if let Some(path) = path {
                self.open(path.to_owned());
            }
            return path.is_some();
        }
        #[cfg(test)]
        if let Some(requests) = &mut self.launched_folders {
            requests.extend(path.map(Path::to_owned));
            return true;
        }
        #[cfg(not(any(target_os = "ios", target_os = "android")))]
        if let Err(error) = crate::app::launch_viewer(path) {
            self.last_error = error;
            return false;
        }
        true
    }

    pub(super) fn request_graceful_close(&mut self, ctx: &egui::Context) {
        self.closing_all = true;
        if self.file_job.is_some() {
            self.close_after_file_job = true;
            self.show_toast(
                ctx,
                tr("the-window-will-close-when-the-file-operation-finishes"),
            );
        } else {
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        }
    }

    pub(super) fn can_reconnect_folder(&self, selected: &Path) -> bool {
        let opening_file = self.listing.is_some() && self.files.len() == 1;
        if crate::app::is_mobile()
            || self.in_archive()
            || (self.folder_issue.is_none() && !opening_file)
        {
            return false;
        }
        let Some(folder) = self.folder.as_ref() else {
            return false;
        };
        if selected == folder {
            return true;
        }
        selected.is_dir()
            && crate::core::paths::canonicalize(folder).is_ok_and(|current| {
                crate::core::paths::canonicalize(selected).is_ok_and(|path| path == current)
            })
    }

    pub(super) fn reconnect_folder(&mut self) {
        // Navigation queued before the user granted access must not move the current photo.
        self.pending_steps.clear();
        self.listing = self
            .folder
            .clone()
            .map(|folder| self.media.request_folder(folder));
        self.folder_watch = self.listing;
        self.library.open = false;
        self.release_held_input();
    }

    pub(super) fn open_from_user(&mut self, path: PathBuf) -> bool {
        #[cfg(test)]
        if let Some(requests) = &mut self.deferred_mobile_open_requests {
            requests.push(path);
            return true;
        }
        #[cfg(target_os = "ios")]
        {
            if self.open_ios_source(&path) {
                return true;
            }
            self.cancel_ios_recovery();
        }
        #[cfg(all(target_os = "macos", not(test)))]
        let access = {
            match crate::platform::mac_access::resolve(&path) {
                Ok(access) => access,
                Err(_) => {
                    let folder =
                        !media::is_supported(&path) && !crate::core::archive::is_archive(&path);
                    match crate::platform::mac_access::pick_again(&path, folder) {
                        Ok(Some(access)) => access,
                        Ok(None) => return false,
                        Err(error) => {
                            self.last_error = error;
                            return false;
                        }
                    }
                }
            }
        };
        #[cfg(all(target_os = "macos", not(test)))]
        let path = access.path.clone();
        #[cfg(any(target_os = "ios", target_os = "android", test))]
        if crate::core::documents::source_record(&path).is_some() {
            self.open(path);
            return true;
        }
        if self.can_reconnect_folder(&path) {
            #[cfg(all(target_os = "macos", not(test)))]
            {
                self.mac_access = Some(access);
            }
            self.reconnect_folder();
            return true;
        }
        if !path.is_dir() && !media::is_supported(&path) && archive::target(&path).is_none() {
            self.last_error = unsupported_image(&path);
            return false;
        } else if self.files.is_empty() && self.listing.is_none() {
            self.open(path);
        } else {
            return self.new_window(Some(&path));
        }
        true
    }

    pub(super) fn open(&mut self, path: PathBuf) {
        if self.renaming() {
            self.last_error = tr("a-file-operation-is-still-in-progress").into();
            return;
        }
        #[cfg(all(target_os = "macos", not(test)))]
        let access = match crate::platform::mac_access::resolve(&path) {
            Ok(access) => access,
            Err(error) => {
                self.last_error = error;
                return;
            }
        };
        #[cfg(all(target_os = "macos", not(test)))]
        let path = access.path.clone();
        self.remember_page();
        #[cfg(target_os = "ios")]
        if self.open_ios_source(&path) {
            return;
        }
        #[cfg(target_os = "android")]
        if self.open_android_source(&path) {
            return;
        }
        #[cfg(test)]
        let path = crate::core::documents::source_local_path(&path).unwrap_or(path);
        self.toast = None;
        let path = normalize_open_path(path);
        if let Some((source, start)) = archive::target(&path) {
            self.open_archive(source, start, None);
            #[cfg(all(target_os = "macos", not(test)))]
            {
                self.mac_access = Some(access);
            }
            return;
        }
        let directory = path.is_dir();
        if !directory && !media::is_supported(&path) {
            self.last_error = unsupported_image(&path);
            return;
        }
        let focused_path = if directory {
            self.files
                .get(self.focus_index)
                .filter(|p| p.parent() == Some(path.as_path()))
                .cloned()
        } else {
            Some(path.clone())
        };
        let folder = if directory {
            Some(path)
        } else {
            path.parent().map(Path::to_owned)
        };
        if self.folder != folder {
            self.forget_selection();
        }
        self.reset_view();
        #[cfg(all(target_os = "macos", not(test)))]
        {
            self.mac_access = Some(access);
        }
        self.files = focused_path.into_iter().collect();
        self.folder = folder.clone();
        self.library.remember = folder.clone().filter(|_| !crate::core::NATIVE_MOBILE);
        self.queue_images();
        self.listing = folder.map(|p| self.media.request_folder(p));
        self.folder_watch = self.listing;
    }

    pub(super) fn reset_view(&mut self) {
        self.folder_issue = None;
        #[cfg(all(target_os = "macos", not(test)))]
        {
            self.mac_access = None;
        }
        self.random_prompt = false;
        self.details.clear();
        self.media.clear_slot(0);
        self.media.clear_slot(1);
        self.tickets = [None, None];
        self.cancel_prefetch();
        self.prefetch_blocked.clear();
        self.pending_steps.clear();
        self.check_navigation = None;
        self.inspector.invalidate();
        self.span_cache.get_mut().take();
        self.archives.close();
        self.files.clear();
        self.sorting.stamps.clear();
        self.focus_index = 0;
        self.spread_shifted = false;
        self.pan = Vec2::ZERO;
        self.canvas_drag = None;
        self.touch_gesture.cancel();
        self.mobile_swipe = None;
        self.zoom = 1.0;
        self.zoom_override = None;
        self.zoom_input = None;
        self.last_error.clear();
        self.failures.clear();
        self.pictures.clear();
        self.page_sizes.clear();
        self.presentation = Presentation::default();
        self.transition_waiting = false;
        self.media.clear_thumbnail();
        self.thumbs.clear();
        self.thumb_ticket = None;
        self.thumb_errors.clear();
        self.held_prefetch.clear();
        self.library.open = false;
        self.move_dialog = None;
        self.rename_dialog = None;
        self.convert_dialog = None;
        self.workflow_dialog = None;
    }

    pub(super) fn spread_active(&self) -> bool {
        self.settings.spread && self.landscape
    }

    pub(super) fn focus_span(&self) -> (usize, usize) {
        let key = (
            self.focus_index,
            self.files.len(),
            self.spread_active(),
            self.settings.cover,
            self.spread_shifted,
            self.layout_monitor,
        );
        if let Some(cache) = self
            .span_cache
            .borrow()
            .as_ref()
            .filter(|cache| cache.key == key)
        {
            return cache.span;
        }
        let span = self.page_span(self.focus_index);
        *self.span_cache.borrow_mut() = Some(SpanCache { key, span });
        span
    }

    pub(super) fn page_span(&self, index: usize) -> (usize, usize) {
        adaptive_focus_span(
            index,
            self.files.len(),
            self.spread_active(),
            self.settings.cover,
            self.spread_shifted,
            |index| {
                self.page_sizes
                    .get(&self.files[index])
                    .or_else(|| self.pictures.get(&self.files[index]).map(|p| &p.original))
                    .is_some_and(|size| width_limited(*size, self.layout_monitor))
            },
        )
    }

    pub(super) fn move_page(&mut self, ctx: &egui::Context, forward: bool) {
        if self.source_list_pending() {
            return;
        }
        if self.listing.is_some() {
            if self.pending_steps.len() < MAX_PENDING_STEPS {
                self.pending_steps.push((forward, NavigationStep::Spread));
            }
            return;
        }
        self.check_navigation = None;
        if self.files.len() == 1 {
            self.focus_navigation(ctx, 0);
            return;
        }
        if !self.files.is_empty() {
            let (_, end) = self.focus_span();
            if self.random && forward && end + 1 == self.files.len() {
                let previous: HashSet<_> = self.files[self.focus_span().0..=end]
                    .iter()
                    .cloned()
                    .collect();
                shuffle_paths(&mut self.files);
                if let Some(next) = self.files.iter().position(|p| !previous.contains(p)) {
                    self.files.swap(0, next);
                }
                self.span_cache.get_mut().take();
                self.focus(0);
                self.show_toast(ctx, tr("random-order-has-been-reset-after-a-full-cycle"));
                return;
            }
            let (start, end) = self.focus_span();
            let next = if forward {
                (end + 1) % self.files.len()
            } else if start == 0 {
                self.files.len() - 1
            } else {
                start - 1
            };
            self.focus_navigation(ctx, next);
        } else {
            self.show_toast(ctx, tr("no-open-images"));
        }
    }

    pub(super) fn focus_navigation(&mut self, ctx: &egui::Context, focus_index: usize) {
        if self.focus_index == focus_index {
            self.check_navigation = None;
            if let Some(issue) = &mut self.folder_issue {
                issue.dismissed = false;
            }
            if !self.slideshow {
                self.retry_focused_images();
                self.queue_images();
            }
            return;
        }
        let previous = self.focus_span();
        self.focus(focus_index);
        self.show_navigation_boundary(ctx, previous);
    }

    fn show_navigation_boundary(&mut self, ctx: &egui::Context, previous: (usize, usize)) {
        let (first, last) = self.focus_span();
        if self.random || self.files.is_empty() || previous == (first, last) {
            return;
        }
        if first == 0 {
            self.show_toast(ctx, tr("this-is-the-first-image"));
        } else if last + 1 == self.files.len() {
            self.show_toast(ctx, tr("this-is-the-last-image"));
        }
    }

    pub(super) fn move_single_page(&mut self, ctx: &egui::Context, forward: bool) {
        if self.source_list_pending() {
            return;
        }
        if self.listing.is_some() {
            if self.pending_steps.len() < MAX_PENDING_STEPS {
                self.pending_steps.push((forward, NavigationStep::Page));
            }
            return;
        }
        if self.files.len() == 1 || !self.spread_active() {
            self.move_page(ctx, forward);
            return;
        }
        self.check_navigation = None;
        if self.files.is_empty() {
            return;
        }
        let previous = self.focus_span();
        let (first, _) = previous;
        if self.random && forward && first + 1 == self.files.len() {
            self.spread_shifted = false;
            self.move_page(ctx, true);
            return;
        }
        let next = if forward {
            (first + 1) % self.files.len()
        } else if first == 0 {
            self.files.len() - 1
        } else {
            first - 1
        };
        let span = adaptive_focus_span(
            next,
            self.files.len(),
            true,
            self.settings.cover,
            false,
            |index| {
                self.page_sizes
                    .get(&self.files[index])
                    .or_else(|| self.pictures.get(&self.files[index]).map(|p| &p.original))
                    .is_some_and(|size| width_limited(*size, self.layout_monitor))
            },
        );
        self.spread_shifted = span.0 != next;
        self.focus(next);
        self.show_navigation_boundary(ctx, previous);
    }

    pub(super) fn focus(&mut self, focus_index: usize) {
        self.check_navigation = None;
        if self.focus_index != focus_index {
            self.toast = None;
            self.prefetch_blocked.clear();
            let len = self.files.len().max(1);
            let forward = (focus_index % len + len - self.focus_index % len) % len;
            let backward = (self.focus_index % len + len - focus_index % len) % len;
            let step = forward <= 2 || backward <= 2;
            self.backward = step && forward > 2;
            if !step {
                self.cancel_prefetch();
                self.media.clear_thumbnail();
                self.thumb_ticket = None;
            }
        }
        self.focus_index = focus_index;
        self.pan = Vec2::ZERO;
        self.canvas_drag = None;
        self.touch_gesture.cancel();
        self.mobile_swipe = None;
        self.zoom = 1.0;
        self.zoom_override = None;
        self.zoom_input = None;
        self.slide_deadline = None;
        if !self.slideshow {
            self.retry_focused_images();
        }
        self.queue_images();
    }
}
