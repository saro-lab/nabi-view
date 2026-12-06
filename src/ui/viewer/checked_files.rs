use super::*;
#[cfg(any(not(target_os = "ios"), test))]
use crate::platform::trash::TrashBatchResult;
use crate::platform::trash::{RestoreBatchResult, TrashEntry};
use std::sync::mpsc::{self, Receiver, TryRecvError};

pub(super) struct FileJob {
    receiver: Receiver<FileResult>,
    folder: Option<PathBuf>,
}

pub(super) enum UndoEntry {
    Selection(HashSet<PathBuf>),
    Trash(Vec<TrashEntry>),
    Pending(Option<Vec<TrashEntry>>),
}

enum FileResult {
    #[cfg(any(not(target_os = "ios"), test))]
    Trashed(TrashBatchResult),
    #[cfg(target_os = "ios")]
    Originals(Vec<(PathBuf, i32)>),
    Restored(RestoreBatchResult),
    Moved(crate::core::file_move::MoveResult),
    Renamed(crate::core::file_rename::RenameResult),
}

pub(super) struct CheckNavigation {
    anchor: (usize, usize),
    focus: (usize, usize),
    layout: (bool, bool, bool, Vec2),
    range: std::ops::Range<usize>,
    check: bool,
    before: HashMap<PathBuf, bool>,
}

impl Viewer {
    pub(super) fn clear_selection(&mut self, ctx: &egui::Context) {
        if !self.checked.is_empty() {
            self.check_navigation = None;
            self.release_held_input();
            self.pending_steps
                .retain(|(_, step)| !matches!(step, NavigationStep::Check));
            self.undo_history
                .push(UndoEntry::Selection(std::mem::take(&mut self.checked)));
            self.show_action_toast("check", ctx);
        }
    }

    pub(super) fn forget_selection(&mut self) {
        self.checked.clear();
        self.undo_history
            .retain(|entry| !matches!(entry, UndoEntry::Selection(_)));
    }

    pub(super) fn undo_target(&self) -> Option<usize> {
        let index = self.undo_history.iter().rposition(|entry| match entry {
            UndoEntry::Selection(paths) => self.files.iter().any(|p| paths.contains(p)),
            _ => true,
        })?;
        match &self.undo_history[index] {
            UndoEntry::Selection(_) => Some(index),
            UndoEntry::Trash(_) if self.file_job.is_none() && !self.in_archive() => Some(index),
            _ => None,
        }
    }

    fn finish_pending_undo(&mut self, result: Option<Vec<TrashEntry>>) {
        if let Some(index) = self
            .undo_history
            .iter()
            .position(|e| matches!(e, UndoEntry::Pending(_)))
        {
            let UndoEntry::Pending(backup) = self.undo_history.remove(index) else {
                unreachable!()
            };
            if let Some(entries) = result.or(backup).filter(|entries| !entries.is_empty()) {
                self.undo_history.insert(index, UndoEntry::Trash(entries));
            }
        }
    }

    #[cfg(all(target_os = "macos", not(test)))]
    fn authorize_file_folders(
        &mut self,
        paths: &[PathBuf],
        destination: Option<&Path>,
    ) -> Option<Vec<crate::platform::mac_access::Access>> {
        if !crate::platform::mac_access::sandboxed() {
            return Some(Vec::new());
        }
        let folders: std::collections::BTreeSet<_> = paths
            .iter()
            .filter_map(|path| path.parent().map(Path::to_owned))
            .chain(destination.map(Path::to_owned))
            .collect();
        let mut scopes = Vec::new();
        for folder in folders {
            match crate::platform::mac_access::write_scope(&folder) {
                Ok(Some(scope)) => scopes.push(scope),
                Ok(None) => return None,
                Err(error) => {
                    self.last_error = error;
                    return None;
                }
            }
        }
        Some(scopes)
    }
    pub(super) fn replay_pending_navigation(&mut self, ctx: &egui::Context) {
        for (forward, step) in std::mem::take(&mut self.pending_steps) {
            match step {
                NavigationStep::Spread => self.move_page(ctx, forward),
                NavigationStep::Page => self.move_single_page(ctx, forward),
                NavigationStep::Check => self.move_page_with_checks(ctx, forward),
            }
        }
    }

    pub(super) fn move_page_with_checks(&mut self, ctx: &egui::Context, forward: bool) {
        if self.random {
            self.move_page(ctx, forward);
            self.show_toast(ctx, tr("checks-are-not-available-in-random-mode"));
            return;
        }
        if self.listing.is_some() {
            if self.pending_steps.len() < MAX_PENDING_STEPS {
                self.pending_steps.push((forward, NavigationStep::Check));
            }
            return;
        }
        if self.files.is_empty() {
            self.check_navigation = None;
            return;
        }
        let (first, last) = self.focus_span();
        let layout = (
            self.spread_active(),
            self.settings.cover,
            self.settings.rtl,
            self.layout_monitor,
        );
        let mut selection = self
            .check_navigation
            .take()
            .filter(|selection| selection.focus == (first, last) && selection.layout == layout)
            .unwrap_or_else(|| CheckNavigation {
                anchor: (first, last),
                focus: (first, last),
                layout,
                range: first..first,
                check: !self.files[first..=last]
                    .iter()
                    .all(|path| self.checked.contains(path)),
                before: HashMap::new(),
            });
        let next = if forward && last + 1 < self.files.len() {
            last + 1
        } else if !forward && first > 0 {
            first - 1
        } else {
            self.focus_index
        };
        self.focus_navigation(ctx, next);
        selection.focus = self.focus_span();
        let range = selection.anchor.0.min(selection.focus.0)
            ..selection.anchor.1.max(selection.focus.1) + 1;
        let previous = &selection.range;
        for index in (previous.start..previous.end.min(range.start))
            .chain(previous.start.max(range.end)..previous.end)
        {
            let path = &self.files[index];
            if selection.before.remove(path).unwrap_or(false) {
                self.checked.insert(path.clone());
            } else {
                self.checked.remove(path);
            }
        }
        for index in (range.start..range.end.min(previous.start))
            .chain(range.start.max(previous.end)..range.end)
        {
            let path = &self.files[index];
            selection
                .before
                .insert(path.clone(), self.checked.contains(path));
            if selection.check {
                self.checked.insert(path.clone());
            } else {
                self.checked.remove(path);
            }
        }
        selection.range = range;
        self.check_navigation = Some(selection);
        ctx.request_repaint();
    }

    pub(super) fn toggle_focused_checks(&mut self, ctx: &egui::Context) {
        self.check_navigation = None;
        if self.random {
            self.show_toast(ctx, tr("checks-are-not-available-in-random-mode"));
            return;
        }
        if self.files.is_empty() {
            return;
        }
        let (first, last) = self.focus_span();
        let paths = &self.files[first..=last];
        let uncheck = paths.iter().all(|path| self.checked.contains(path));
        for path in paths {
            if uncheck {
                self.checked.remove(path);
            } else {
                self.checked.insert(path.clone());
            }
        }
        ctx.request_repaint();
    }

    pub(super) fn toggle_thumbnail_check(&mut self, ctx: &egui::Context, index: usize) {
        self.check_navigation = None;
        if self.mobile_swipe.take().is_some() {
            self.touch_gesture.cancel();
        }
        if self.random {
            self.show_toast(ctx, tr("checks-are-not-available-in-random-mode"));
            return;
        }
        let Some(path) = self.files.get(index) else {
            return;
        };
        if !self.checked.remove(path) {
            self.checked.insert(path.clone());
        }
        self.show_action_toast("check", ctx);
        ctx.request_repaint();
    }

    pub(super) fn toggle_random(&mut self) {
        self.check_navigation = None;
        self.spread_shifted = false;
        self.toast = None;
        self.span_cache.get_mut().take();
        let focused_path = self.files.get(self.focus_index).cloned();
        self.random = !self.random;
        if self.random {
            self.forget_selection();
            shuffle_paths(&mut self.files);
            self.focus(0);
        } else {
            let files = std::mem::take(&mut self.files);
            self.files = self.sorted_files(files);
            self.focus(
                self.files
                    .iter()
                    .position(|p| Some(p) == focused_path.as_ref())
                    .unwrap_or(0),
            );
        }
    }

    pub(super) fn random_confirmation(&mut self, ctx: &egui::Context) {
        if !self.random_prompt {
            return;
        }
        if let Some(accept) = confirmation::show(
            ctx,
            "random-clears-checks",
            "clear-checks-and-enable-random-order-confirm",
            Some("enabling-random-order-will-clear-all-checks"),
            "clear-checks-and-continue",
        ) {
            self.random_prompt = false;
            if accept {
                self.toggle_random();
                self.show_action_toast("random", ctx);
            }
        }
    }

    pub(super) fn paint_check(&self, ui: &mut egui::Ui, thumbnail: Rect, path: &Path) {
        let scale = (thumbnail.width() / 22.).clamp(0., 1.);
        let badge = Rect::from_min_size(
            thumbnail.right_top() + egui::vec2(-20., 2.) * scale,
            egui::Vec2::splat(18. * scale),
        );
        ui.painter().rect_filled(badge.expand(scale), 5., ON_ACCENT);
        ui.painter().rect_filled(badge, 4., CHECKED);
        ui.painter().add(egui::Shape::line(
            vec![
                badge.min + egui::vec2(4., 9.) * scale,
                badge.min + egui::vec2(8., 13.) * scale,
                badge.min + egui::vec2(14., 5.) * scale,
            ],
            egui::Stroke::new(2. * scale, ON_ACCENT),
        ));
        ui.interact(
            badge,
            egui::Id::unique(("thumbnail-check", path)),
            egui::Sense::hover(),
        )
        .hover_text(tr("checked"));
    }

    pub(super) fn file_targets(&self) -> Vec<PathBuf> {
        let paths = if self.checked.is_empty() {
            if self.files.is_empty() {
                Vec::new()
            } else {
                let (first, last) = self.focus_span();
                self.files[first..=last].to_vec()
            }
        } else {
            self.files
                .iter()
                .filter(|p| self.checked.contains(*p))
                .cloned()
                .collect()
        };
        #[cfg(any(target_os = "ios", target_os = "android", test))]
        let paths = paths
            .into_iter()
            .filter(|path| crate::core::documents::source_record(path).is_none())
            .collect();
        paths
    }

    fn spawn_file_job(
        &mut self,
        ctx: &egui::Context,
        name: &str,
        work: impl FnOnce() -> FileResult + Send + 'static,
    ) -> Result<(), String> {
        let (sender, receiver) = mpsc::channel();
        let repaint = ctx.clone();
        std::thread::Builder::new()
            .name(name.into())
            .spawn(move || {
                let _ = sender.send(work());
                repaint.request_repaint();
            })
            .map_err(|error| error.to_string())?;
        self.file_job = Some(FileJob {
            receiver,
            folder: self.folder.clone(),
        });
        Ok(())
    }

    pub(super) fn trash_files(&mut self, ctx: &egui::Context) {
        if self.file_job.is_some() {
            self.show_toast(ctx, tr("a-file-operation-is-still-in-progress"));
            return;
        }
        let paths = self.file_targets();
        if paths.is_empty() {
            self.show_toast(ctx, tr("original-delete-unavailable"));
            return;
        }
        #[cfg(target_os = "ios")]
        {
            let Some(batch) = self.mobile_selection.as_ref() else {
                self.show_toast(ctx, tr("original-delete-unavailable"));
                return;
            };
            let source = batch
                .source()
                .map(|record| record.id.clone())
                .unwrap_or_default();
            let folder = batch.is_folder();
            let Some(tokens) = paths
                .iter()
                .map(|p| batch.original_tokens.get(p).cloned())
                .collect::<Option<Vec<_>>>()
            else {
                self.show_toast(ctx, tr("original-delete-unavailable"));
                return;
            };
            let result = self.spawn_file_job(ctx, "delete-originals", move || {
                let results = crate::platform::mobile::delete_originals(&source, folder, &tokens);
                let outcomes: Vec<_> = paths.into_iter().zip(results).collect();
                for (path, result) in &outcomes {
                    if *result == 0 {
                        crate::core::documents::retire_deleted_copy(path);
                    }
                }
                FileResult::Originals(outcomes)
            });
            if let Err(e) = result {
                self.show_toast(ctx, e);
            }
        }
        #[cfg(not(target_os = "ios"))]
        {
            #[cfg(all(target_os = "macos", not(test)))]
            let Some(scopes) = self.authorize_file_folders(&paths, None) else {
                return;
            };
            match self.spawn_file_job(ctx, "trash-images", move || {
                #[cfg(all(target_os = "macos", not(test)))]
                let _scopes = scopes;
                FileResult::Trashed(crate::platform::trash::move_to_trash(paths))
            }) {
                Ok(()) => {
                    self.undo_history.push(UndoEntry::Pending(None));
                    if !REMOVES_FROM_LIST {
                        self.show_toast(ctx, tr("moving-images-to-trash-dialog"));
                    }
                }
                Err(error) => self.last_error = error,
            }
        }
    }

    pub(super) fn start_move(
        &mut self,
        paths: Vec<PathBuf>,
        destination: PathBuf,
        ctx: &egui::Context,
    ) {
        if self.file_job.is_some() || paths.is_empty() {
            return;
        }
        #[cfg(all(target_os = "macos", not(test)))]
        let Some(scopes) = self.authorize_file_folders(&paths, Some(&destination)) else {
            return;
        };
        match self.spawn_file_job(ctx, "move-images", move || {
            #[cfg(all(target_os = "macos", not(test)))]
            let _scopes = scopes;
            FileResult::Moved(crate::core::file_move::move_files(paths, &destination))
        }) {
            Ok(()) => self.show_toast(ctx, tr("moving-images")),
            Err(error) => {
                if let Some(dialog) = &mut self.move_dialog {
                    dialog.error.clone_from(&error);
                }
                self.last_error = error;
            }
        }
    }

    pub(super) fn start_rename(
        &mut self,
        checked: crate::core::file_rename::CheckedPlan,
        ctx: &egui::Context,
    ) {
        if self.file_job.is_some() || checked.plan.changes() == 0 {
            return;
        }
        let paths: Vec<_> = checked
            .plan
            .entries
            .iter()
            .map(|entry| entry.source.clone())
            .collect();
        if paths != self.files || self.in_archive() || crate::app::is_mobile() {
            if let Some(dialog) = &mut self.rename_dialog {
                dialog.error = tr("rename-source-changed").into();
            }
            return;
        }
        #[cfg(all(target_os = "macos", not(test)))]
        let Some(scopes) = self.authorize_file_folders(&paths, None) else {
            return;
        };
        let (progress, receiver) = mpsc::channel();
        match self.spawn_file_job(ctx, "rename-images", move || {
            #[cfg(all(target_os = "macos", not(test)))]
            let _scopes = scopes;
            FileResult::Renamed(crate::core::file_rename::rename(checked, |index| {
                let _ = progress.send(index);
            }))
        }) {
            Ok(()) => {
                if let Some(dialog) = &mut self.rename_dialog {
                    dialog.progress = Some(receiver);
                }
                self.folder_watch = None;
                self.listing = None;
                for slot in 0..2 {
                    self.media.clear_slot(slot);
                    self.tickets[slot] = None;
                }
                self.cancel_prefetch();
                self.media.clear_thumbnail();
                self.thumb_ticket = None;
                self.show_toast(ctx, tr("rename-working"));
            }
            Err(error) => {
                if let Some(dialog) = &mut self.rename_dialog {
                    dialog.error.clone_from(&error);
                }
                self.last_error = error;
            }
        }
    }

    pub(super) fn undo(&mut self, ctx: &egui::Context) {
        let Some(index) = self.undo_target() else {
            self.show_toast(
                ctx,
                tr(if self.file_job.is_some() {
                    "a-file-operation-is-still-in-progress"
                } else {
                    "there-are-no-images-to-restore"
                }),
            );
            return;
        };
        let entries = match &self.undo_history[index] {
            UndoEntry::Selection(paths) => {
                self.checked = self
                    .files
                    .iter()
                    .filter(|path| paths.contains(*path))
                    .cloned()
                    .collect();
                self.undo_history.remove(index);
                self.check_navigation = None;
                self.release_held_input();
                self.show_action_toast("check", ctx);
                return;
            }
            UndoEntry::Trash(entries) => entries.clone(),
            UndoEntry::Pending(_) => unreachable!(),
        };
        #[cfg(all(target_os = "macos", not(test)))]
        let Some(scopes) = self.authorize_file_folders(
            &entries
                .iter()
                .map(|entry| entry.original_path.clone())
                .collect::<Vec<_>>(),
            None,
        ) else {
            return;
        };
        match self.spawn_file_job(ctx, "restore-images", move || {
            #[cfg(all(target_os = "macos", not(test)))]
            let _scopes = scopes;
            FileResult::Restored(crate::platform::trash::restore_batch(entries))
        }) {
            Ok(()) => {
                let UndoEntry::Trash(entries) = self.undo_history.remove(index) else {
                    unreachable!()
                };
                self.undo_history
                    .insert(index, UndoEntry::Pending(Some(entries)));
                if !REMOVES_FROM_LIST {
                    self.show_toast(ctx, tr("restoring-images-from-trash-dialog"));
                }
            }
            Err(error) => self.last_error = error,
        }
    }

    pub(super) fn poll_file_job(&mut self, ctx: &egui::Context) {
        let Some(job) = &self.file_job else { return };
        let same_folder = job.folder == self.folder;
        let result = match job.receiver.try_recv() {
            Ok(result) => result,
            Err(TryRecvError::Empty) => {
                ctx.request_repaint_after(std::time::Duration::from_millis(100));
                return;
            }
            Err(TryRecvError::Disconnected) => {
                self.file_job = None;
                self.finish_pending_undo(None);
                self.close_after_file_job = false;
                self.closing_all = false;
                self.last_error = tr("the-file-operation-could-not-be-completed").into();
                if let Some(dialog) = &mut self.move_dialog {
                    dialog.error.clone_from(&self.last_error);
                }
                if let Some(dialog) = &mut self.rename_dialog {
                    dialog.error.clone_from(&self.last_error);
                    dialog.finish(None);
                }
                self.show_toast(ctx, self.last_error.clone());
                return;
            }
        };
        self.file_job = None;
        let (failed, message) = match result {
            #[cfg(target_os = "ios")]
            FileResult::Originals(results) => {
                let mut removed = Vec::new();
                let mut issue = None;
                for (path, status) in results {
                    if status == 0 {
                        removed.push(path);
                    } else {
                        issue = Some(match status {
                            1 => "convert-cancelled",
                            2 => "photo-delete-access",
                            _ => "original-delete-unavailable",
                        });
                    }
                }
                if same_folder && !removed.is_empty() {
                    let deleted: HashSet<_> = removed.iter().collect();
                    let files = self
                        .files
                        .iter()
                        .filter(|p| !deleted.contains(p))
                        .cloned()
                        .collect();
                    self.refresh_folder(files, &removed);
                }
                (Vec::new(), issue.unwrap_or("images-moved-to-trash"))
            }
            #[cfg(any(not(target_os = "ios"), test))]
            FileResult::Trashed(result) => {
                let removed: HashSet<_> = result
                    .trashed
                    .iter()
                    .map(|entry| entry.original_path.clone())
                    .collect();
                if same_folder {
                    let files = self
                        .files
                        .iter()
                        .filter(|p| !removed.contains(*p))
                        .cloned()
                        .collect();
                    self.refresh_folder(files, &removed.into_iter().collect::<Vec<_>>());
                }
                self.finish_pending_undo(Some(result.trashed));
                (
                    result.failed,
                    if REMOVES_FROM_LIST {
                        "images-removed-from-list"
                    } else {
                        "images-moved-to-trash"
                    },
                )
            }
            FileResult::Moved(result) => {
                let removed: HashSet<_> = result.moved.iter().cloned().collect();
                let files = self
                    .files
                    .iter()
                    .filter(|p| !removed.contains(*p))
                    .cloned()
                    .collect();
                self.refresh_folder(files, &result.moved);
                if !result.moved.is_empty() {
                    self.record_move_destination(&result.destination);
                }
                if result.failed.is_empty() {
                    self.move_dialog = None;
                    ctx.memory_mut(|memory| memory.surrender_focus(egui::Id::unique("move-path")));
                } else if let Some(dialog) = &mut self.move_dialog {
                    dialog.paths = result.failed.iter().map(|(path, _)| path.clone()).collect();
                    dialog.error = result
                        .failed
                        .iter()
                        .map(|(path, error)| format!("{}: {error}", path.display()))
                        .collect::<Vec<_>>()
                        .join("\n");
                }
                (result.failed, "images-moved")
            }
            FileResult::Renamed(result) => {
                self.reflect_renamed_files(&result.renamed);
                let failed: Vec<_> = result
                    .errors
                    .iter()
                    .map(|error| (error.path.clone(), error.display()))
                    .collect();
                if let Some(dialog) = &mut self.rename_dialog {
                    dialog.finish(Some(&result));
                }
                (failed, "rename-complete")
            }
            FileResult::Restored(result) => {
                let restored: HashSet<_> = result
                    .restored
                    .iter()
                    .filter(|p| p.parent() == self.folder.as_deref())
                    .cloned()
                    .collect();
                if !restored.is_empty() {
                    if self.random {
                        self.toggle_random();
                    }
                    let mut files: Vec<_> = self
                        .files
                        .iter()
                        .filter(|p| !restored.contains(*p))
                        .cloned()
                        .collect();
                    files.extend(restored.iter().cloned());
                    self.checked = restored;
                    self.refresh_folder(files, &result.restored);
                }
                self.finish_pending_undo(Some(result.remaining));
                (
                    result.failed,
                    if REMOVES_FROM_LIST {
                        "images-restored-to-list"
                    } else {
                        "images-restored-from-trash"
                    },
                )
            }
        };
        if same_folder && let Some(folder) = &self.folder {
            self.listing = Some(self.media.request_folder(folder.clone()));
            self.folder_watch = self.listing;
        }
        if failed.is_empty() {
            self.show_toast(ctx, tr(message));
        } else {
            self.close_after_file_job = false;
            self.closing_all = false;
            self.last_error = failed
                .iter()
                .map(|(path, error)| format!("{}: {error}", path.display()))
                .collect::<Vec<_>>()
                .join("\n");
            self.show_toast(
                ctx,
                tr("some-images-could-not-be-processed-check-the-error-details"),
            );
        }
        if self.close_after_file_job {
            self.close_after_file_job = false;
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        }
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn hidden_window_defers_native_close_until_file_work_succeeds() {
        use eframe::App;

        for fail in [false, true] {
            for complete_before_close in [false, true] {
                let (mut app, ctx) = viewer();
                let (sender, receiver) = std::sync::mpsc::channel();
                app.file_job = Some(FileJob {
                    receiver,
                    folder: app.folder.clone(),
                });
                let mut result = TrashBatchResult::default();
                if fail {
                    result
                        .failed
                        .push(("image.png".into(), "test error".into()));
                }
                let mut result = Some(result);
                if complete_before_close {
                    sender
                        .send(FileResult::Trashed(result.take().unwrap()))
                        .unwrap();
                }
                let mut input = egui::RawInput {
                    focused: false,
                    ..Default::default()
                };
                let viewport = input.viewports.get_mut(&egui::ViewportId::ROOT).unwrap();
                viewport.minimized = Some(true);
                viewport.events.push(egui::ViewportEvent::Close);
                let mut output = ctx.run_logic(&input, |ctx| {
                    app.logic(ctx, &mut eframe::Frame::_new_kittest());
                });
                assert!(
                    output
                        .viewport_commands
                        .values()
                        .any(|commands| { commands.contains(&egui::ViewportCommand::CancelClose) })
                );
                if !complete_before_close {
                    assert!(app.close_after_file_job);
                    assert!(
                        !output
                            .viewport_commands
                            .values()
                            .any(|commands| { commands.contains(&egui::ViewportCommand::Close) })
                    );
                    sender
                        .send(FileResult::Trashed(result.take().unwrap()))
                        .unwrap();
                    input
                        .viewports
                        .get_mut(&egui::ViewportId::ROOT)
                        .unwrap()
                        .events
                        .clear();
                    output = ctx.run_logic(&input, |ctx| {
                        app.logic(ctx, &mut eframe::Frame::_new_kittest());
                    });
                }
                let closed = output
                    .viewport_commands
                    .values()
                    .any(|commands| commands.contains(&egui::ViewportCommand::Close));
                assert_eq!(closed, !fail);
                assert!(!app.close_after_file_job);
                assert!(app.file_job.is_none());
                assert!(!app.close_request_accepted);
                if fail {
                    assert!(app.last_error.contains("test error"));
                    assert!(!app.closing_all);
                }
            }
        }
    }

    #[test]
    fn close_all_waits_for_file_work_and_does_not_hide_failures() {
        for fail in [false, true] {
            let (mut app, ctx) = viewer();
            let (sender, receiver) = std::sync::mpsc::channel();
            app.file_job = Some(FileJob {
                receiver,
                folder: app.folder.clone(),
            });
            let output = ctx.run_pass(egui::RawInput::default(), |ctx| {
                app.request_graceful_close(ctx)
            });
            assert!(app.close_after_file_job);
            assert!(
                !output
                    .viewport_output
                    .values()
                    .any(|v| v.commands.contains(&egui::ViewportCommand::Close))
            );
            let mut result = TrashBatchResult::default();
            if fail {
                result
                    .failed
                    .push(("image.png".into(), "test error".into()));
            }
            sender.send(FileResult::Trashed(result)).unwrap();
            let output = ctx.run_pass(egui::RawInput::default(), |ctx| app.poll_file_job(ctx));
            let closed = output
                .viewport_output
                .values()
                .any(|v| v.commands.contains(&egui::ViewportCommand::Close));
            assert_eq!(closed, !fail);
            assert!(!app.close_after_file_job);
        }
    }

    use super::*;

    fn viewer() -> (Viewer, egui::Context) {
        let ctx = egui::Context::default();
        let mut viewer = Viewer::new(
            &eframe::CreationContext::_new_kittest(ctx.clone()),
            None,
            Err(String::new()),
        );
        viewer.files = vec!["1.png".into(), "2.png".into(), "3.png".into()];
        (viewer, ctx)
    }

    #[test]
    fn restore_selects_only_local_successes_and_preserves_later_undo_entries() {
        let (mut app, ctx) = viewer();
        let folder = PathBuf::from("album");
        app.folder = Some(folder.clone());
        app.files = app.files.iter().map(|path| folder.join(path)).collect();
        let before: HashSet<_> = app.files[..2].iter().cloned().collect();
        app.checked = before.clone();
        let (sender, receiver) = mpsc::channel();
        app.undo_history.push(UndoEntry::Pending(None));
        app.file_job = Some(FileJob {
            receiver,
            folder: app.folder.clone(),
        });
        app.run("clear-selection", &ctx);
        app.checked.insert(app.files[2].clone());
        let restored = folder.join("4.png");
        sender
            .send(FileResult::Restored(RestoreBatchResult {
                restored: vec![restored.clone(), PathBuf::from("other/5.png")],
                failed: vec![(folder.join("5.png"), "occupied".into())],
                ..Default::default()
            }))
            .unwrap();
        app.poll_file_job(&ctx);
        assert_eq!(app.checked, HashSet::from([restored]));
        assert_eq!(app.files.len(), 4);
        app.run("undo-trash", &ctx);
        assert_eq!(app.checked, before);
        assert!(app.undo_history.is_empty());
    }

    #[test]
    fn restore_from_a_replaced_import_keeps_new_checks_and_listing() {
        let (mut app, ctx) = viewer();
        app.folder = Some("new-import".into());
        app.files = vec!["new-import/page.png".into()];
        let selected = HashSet::from([app.files[0].clone()]);
        app.checked = selected.clone();
        app.listing = Some(23);
        let (sender, receiver) = mpsc::channel();
        app.file_job = Some(FileJob {
            receiver,
            folder: Some("old-import".into()),
        });
        sender
            .send(FileResult::Restored(RestoreBatchResult {
                restored: vec!["old-import/page.png".into()],
                ..Default::default()
            }))
            .unwrap();
        app.poll_file_job(&ctx);
        assert_eq!(app.checked, selected);
        assert_eq!(app.listing, Some(23));
        assert!(app.undo_history.is_empty());
    }

    #[test]
    fn trash_targets_checked_files_or_current_spread_without_mutating_checks() {
        let (mut app, ctx) = viewer();
        assert_eq!(app.file_targets(), vec![PathBuf::from("1.png")]);
        app.settings.spread = true;
        assert_eq!(app.file_targets(), app.files[..2]);
        app.checked.insert(app.files[2].clone());
        assert_eq!(app.file_targets(), vec![app.files[2].clone()]);
        app.toggle_focused_checks(&ctx);
        assert_eq!(app.file_targets(), app.files);
        app.toggle_focused_checks(&ctx);
        assert_eq!(app.file_targets(), vec![app.files[2].clone()]);
        app.refresh_folder(vec!["1.png".into(), "2.png".into()], &[]);
        assert!(app.checked.is_empty());
        assert_eq!(app.file_targets(), app.files);
    }

    #[test]
    fn unlisted_check_shortcuts_are_not_implicitly_enabled() {
        for key in ["Space", "Shift+Left", "Shift+Right", "Delete", "Primary+Z"] {
            let settings = Settings {
                keyboard_shortcuts: Some(vec![KeyboardShortcut {
                    action: "fit".into(),
                    key: key.into(),
                }]),
                ..Default::default()
            };
            assert!(validate_keys(&settings).is_ok(), "{key}");
            for action in ["check", "check-prev", "check-next", "trash", "undo-trash"] {
                assert!(effective_keys(&settings, action).is_empty());
            }
        }
    }

    #[test]
    fn deferred_check_navigation_extends_and_shrinks_from_the_same_anchor() {
        let (mut app, ctx) = viewer();
        app.listing = Some(1);
        for command in ["check-next", "check-next", "check-prev"] {
            app.run(command, &ctx);
        }
        assert_eq!(app.focus_index, 0);
        app.listing = None;
        app.replay_pending_navigation(&ctx);
        assert_eq!(app.focus_index, 1);
        assert_eq!(app.file_targets(), app.files[..2]);
    }

    #[test]
    fn deferred_check_toggles_match_immediate_navigation_in_both_directions() {
        for spread in [false, true] {
            let (mut immediate, ctx) = viewer();
            let (mut deferred, _) = viewer();
            for app in [&mut immediate, &mut deferred] {
                app.settings.spread = spread;
                app.checked.extend(app.files[..2].iter().cloned());
            }
            deferred.listing = Some(1);
            let before = deferred.checked.clone();
            for command in [
                "check-next",
                "check-prev",
                "check-next",
                "next",
                "check-prev",
            ] {
                immediate.run(command, &ctx);
                deferred.run(command, &ctx);
            }
            assert_eq!(
                deferred.checked, before,
                "queued input must not toggle early"
            );
            deferred.listing = None;
            deferred.replay_pending_navigation(&ctx);
            assert_eq!(deferred.focus_index, immediate.focus_index);
            assert_eq!(deferred.checked, immediate.checked);
            let after = deferred.checked.clone();
            deferred.replay_pending_navigation(&ctx);
            assert_eq!(
                deferred.checked, after,
                "queued input must run exactly once"
            );
        }
    }

    #[test]
    fn queued_navigation_finishes_an_existing_range_only_when_replayed() {
        let (mut immediate, ctx) = viewer();
        let (mut deferred, _) = viewer();
        for app in [&mut immediate, &mut deferred] {
            app.files.push("4.png".into());
            app.run("check-next", &ctx);
        }
        deferred.listing = Some(1);
        for command in ["check-next", "next"] {
            immediate.run(command, &ctx);
            deferred.run(command, &ctx);
        }
        assert!(deferred.check_navigation.is_some());
        deferred.listing = None;
        deferred.replay_pending_navigation(&ctx);
        assert_eq!(deferred.focus_index, immediate.focus_index);
        assert_eq!(deferred.checked, immediate.checked);
        assert_eq!(deferred.file_targets(), deferred.files[..3]);
        assert!(deferred.check_navigation.is_none());
    }

    #[test]
    fn range_updates_restore_existing_checks_and_stop_at_both_ends() {
        let (mut app, ctx) = viewer();
        app.checked.insert(app.files[2].clone());
        app.run("check-prev", &ctx);
        assert_eq!(app.focus_index, 0);
        assert_eq!(
            app.file_targets(),
            vec![app.files[0].clone(), app.files[2].clone()]
        );
        app.run("check-next", &ctx);
        assert_eq!(app.file_targets(), app.files);
        app.run("check-next", &ctx);
        app.run("check-next", &ctx);
        assert_eq!(app.focus_index, 2);
        assert_eq!(app.file_targets(), app.files);
        app.run("check-prev", &ctx);
        app.run("check-prev", &ctx);
        assert_eq!(
            app.file_targets(),
            vec![app.files[0].clone(), app.files[2].clone()]
        );

        app.run("prev", &ctx);
        assert_eq!(app.focus_index, 2);
        app.run("check-prev", &ctx);
        assert_eq!(app.file_targets(), app.files[..1]);
        app.run("check-prev", &ctx);
        assert!(app.checked.is_empty());
        app.run("check-next", &ctx);
        assert_eq!(app.file_targets(), app.files[..1]);
    }

    #[test]
    fn folder_changes_discard_range_history_without_reviving_removed_checks() {
        let (mut app, ctx) = viewer();
        app.run("check-next", &ctx);
        let removed = app.files[0].clone();
        app.refresh_folder(app.files[1..].to_vec(), &[]);
        assert!(app.check_navigation.is_none());
        assert!(!app.checked.contains(&removed));
        app.run("check-next", &ctx);
        assert!(app.checked.is_empty());
        assert_eq!(app.focus_index, 1);
        let mut files = app.files.clone();
        files.push(removed.clone());
        app.refresh_folder(files, &[]);
        app.run("check-prev", &ctx);
        assert!(!app.checked.contains(&removed));
    }

    #[test]
    fn layout_changes_finish_the_previous_check_range() {
        for action in [
            "single",
            "spread-left",
            "spread-right",
            "spread",
            "rtl",
            "cover",
        ] {
            let (mut app, ctx) = viewer();
            app.run("check-next", &ctx);
            assert!(app.check_navigation.is_some());
            app.run(action, &ctx);
            assert!(app.check_navigation.is_none(), "{action}");
            assert_eq!(app.file_targets(), app.files[..2], "{action}");
        }
        let (mut app, ctx) = viewer();
        app.run("check-next", &ctx);
        app.run("spread-left", &ctx);
        assert!(app.check_navigation.is_none());
        app.run("check-next", &ctx);
        assert_eq!(app.focus_index, 2);
        assert!(app.checked.is_empty());
        app.run("check-prev", &ctx);
        assert_eq!(app.checked, HashSet::new());
    }
}
