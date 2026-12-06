use super::*;
use crate::core::file_rename::{self, CheckedPlan, Plan};
use std::sync::Arc;
use std::sync::mpsc::{self, Receiver, TryRecvError};

pub(super) struct RenameDialog {
    original: Plan,
    draft: Option<Plan>,
    conflict: Option<String>,
    completed: HashSet<usize>,
    issues: HashSet<PathBuf>,
    pub(super) progress: Option<Receiver<usize>>,
    finished: bool,
    baseline: Option<Arc<CheckedPlan>>,
    checked: Option<Arc<CheckedPlan>>,
    pub(super) error: String,
    validation: Option<Receiver<Result<CheckedPlan, file_rename::Error>>>,
    replace_tab: bool,
    digits: usize,
    from: String,
    to: String,
}
impl RenameDialog {
    fn plan(&self) -> &Plan {
        self.draft
            .as_ref()
            .or_else(|| self.checked.as_ref().map(|c| &c.plan))
            .unwrap_or(&self.original)
    }

    fn row_colors(&self, index: usize, entry: &file_rename::Entry) -> (Option<Color32>, Color32) {
        use super::convert_images::{CONFLICT_TEXT, PROBLEM_FILL, SUCCESS_FILL};
        if self.issues.contains(&entry.source) || self.issues.contains(&entry.target) {
            (Some(PROBLEM_FILL), Color32::WHITE)
        } else if self.completed.contains(&index) {
            (Some(SUCCESS_FILL), Color32::WHITE)
        } else if self
            .conflict
            .as_ref()
            .is_some_and(|name| *name == file_rename::name_key(&entry.target))
        {
            (None, CONFLICT_TEXT)
        } else {
            (None, INK)
        }
    }

    fn validate(&mut self, candidate: Result<Plan, file_rename::Error>, ctx: &egui::Context) {
        let candidate = match candidate {
            Ok(plan) => plan,
            Err(error) => {
                self.error = error.display();
                return;
            }
        };
        self.draft = Some(candidate.clone());
        self.conflict = None;
        let (send, receive) = mpsc::channel();
        let baseline = self.baseline.clone();
        let repaint = ctx.clone();
        match std::thread::Builder::new()
            .name("check-image-names".into())
            .spawn(move || {
                let _ = send.send(file_rename::check(candidate, baseline.as_deref()));
                repaint.request_repaint();
            }) {
            Ok(_) => {
                self.validation = Some(receive);
                self.error.clear();
            }
            Err(error) => self.error = error.to_string(),
        }
    }
    pub(super) fn finish(&mut self, result: Option<&file_rename::RenameResult>) {
        self.finished = true;
        self.progress = None;
        self.completed.clear();
        if let Some(result) = result {
            let renamed: HashMap<_, _> = result.renamed.iter().map(|(a, b)| (a, b)).collect();
            self.completed = self
                .plan()
                .entries
                .iter()
                .enumerate()
                .filter(|(_, e)| renamed.get(&e.source) == Some(&&e.target))
                .map(|(i, _)| i)
                .collect();
            self.issues = result.errors.iter().map(|e| e.path.clone()).collect();
            self.error = result
                .errors
                .iter()
                .map(|e| e.display())
                .collect::<Vec<_>>()
                .join("\n");
        }
    }

    fn poll(&mut self, ctx: &egui::Context) {
        if let Some(progress) = &self.progress {
            self.completed.extend(progress.try_iter());
        }
        let Some(receiver) = &self.validation else {
            return;
        };
        match receiver.try_recv() {
            Ok(Ok(checked)) => {
                let checked = Arc::new(checked);
                self.baseline.get_or_insert_with(|| checked.clone());
                self.checked = Some(checked);
                self.draft = None;
                self.validation = None;
                self.error.clear();
            }
            Ok(Err(error)) => {
                if error.message == "rename-conflict" {
                    self.conflict = Some(file_rename::name_key(&error.path));
                } else {
                    self.draft = None;
                }
                self.validation = None;
                self.error = error.display();
            }
            Err(TryRecvError::Disconnected) => {
                self.validation = None;
                self.error = tr("the-file-operation-could-not-be-completed").into();
            }
            Err(TryRecvError::Empty) => {
                ctx.request_repaint_after(std::time::Duration::from_millis(100))
            }
        }
    }
}

impl Viewer {
    pub(super) fn renaming(&self) -> bool {
        self.rename_dialog.is_some() && self.file_job.is_some()
    }

    pub(super) fn open_rename_dialog_for_files(&mut self, ctx: &egui::Context) {
        if self.file_job.is_some() {
            self.show_toast(ctx, tr("a-file-operation-is-still-in-progress"));
            return;
        }
        if self.listing.is_some() {
            self.show_toast(ctx, tr("rename-wait-for-list"));
            return;
        }
        if self.files.is_empty() {
            return;
        }
        let plan = Plan::new(&self.files);
        let mut dialog = RenameDialog {
            digits: plan.digits(),
            original: plan.clone(),
            baseline: None,
            checked: None,
            error: String::new(),
            validation: None,
            replace_tab: false,
            from: String::new(),
            to: String::new(),
            draft: None,
            conflict: None,
            completed: HashSet::new(),
            issues: HashSet::new(),
            progress: None,
            finished: false,
        };
        dialog.validate(Ok(plan), ctx);
        self.rename_dialog = Some(dialog);
        self.menu_open = false;
        self.library.open = false;
        self.zoom_input = None;
        self.release_held_input();
        self.canvas_drag = None;
    }

    pub(super) fn rename_window(&mut self, ctx: &egui::Context) {
        let Some(mut dialog) = self.rename_dialog.take() else {
            return;
        };
        dialog.poll(ctx);
        let busy = self.file_job.is_some();
        let validating = dialog.validation.is_some();
        let editable = !busy && !validating && !dialog.finished;
        let mut close = false;
        let mut submit = false;
        let mut preview = false;
        let mut reset = false;
        let modal = overlay::show(ctx, "normalize-names-window", self.fullscreen, |ui| {
            close = overlay::title_row(ui, "normalize-names", "normalize-names-close");
            let body_height = (ui.available_height() - forms::height() - forms::GAP).max(1.);
            egui::ScrollArea::vertical()
                .id_salt("rename-form")
                .max_height(body_height)
                .min_scrolled_height(body_height)
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    ui.add_enabled_ui(editable, |ui| {
                        crate::ui::direction::horizontal(ui, |ui| {
                            let width = (ui.available_width() - ui.spacing().item_spacing.x) / 2.;
                            for (replace, label) in
                                [(false, "rename-folder-tab"), (true, "rename-replace-tab")]
                            {
                                if ui
                                    .add_sized(
                                        [width, forms::height()],
                                        egui::Button::new(tr(label))
                                            .selected(dialog.replace_tab == replace)
                                            .wrap(),
                                    )
                                    .clicked()
                                {
                                    dialog.replace_tab = replace;
                                }
                            }
                        });
                        ui.add_space(6.);
                        if dialog.replace_tab {
                            let narrow = ui.available_width() < 430.;
                            if narrow {
                                ui.add_sized(
                                    [ui.available_width(), forms::height()],
                                    forms::text_edit(&mut dialog.from)
                                        .id(egui::Id::unique("rename-from"))
                                        .hint_text(tr("rename-from")),
                                );
                                ui.add_sized(
                                    [ui.available_width(), forms::height()],
                                    forms::text_edit(&mut dialog.to)
                                        .id(egui::Id::unique("rename-to"))
                                        .hint_text(tr("rename-to")),
                                );
                                preview = ui
                                    .add_enabled(
                                        !dialog.from.is_empty(),
                                        egui::Button::new(tr("rename-preview")),
                                    )
                                    .clicked();
                            } else {
                                ui.horizontal(|ui| {
                                    let button_width = ui
                                        .painter()
                                        .layout_no_wrap(
                                            tr("rename-preview").into(),
                                            egui::TextStyle::Button.resolve(ui.style()),
                                            INK,
                                        )
                                        .size()
                                        .x
                                        + 2. * ui.spacing().button_padding.x;
                                    let width = (ui.available_width()
                                        - button_width
                                        - 2. * ui.spacing().item_spacing.x)
                                        / 2.;
                                    ui.add_sized(
                                        [width, forms::height()],
                                        forms::text_edit(&mut dialog.from)
                                            .id(egui::Id::unique("rename-from"))
                                            .hint_text(tr("rename-from")),
                                    );
                                    ui.add_sized(
                                        [width, forms::height()],
                                        forms::text_edit(&mut dialog.to)
                                            .id(egui::Id::unique("rename-to"))
                                            .hint_text(tr("rename-to")),
                                    );
                                    preview = ui
                                        .add_enabled(
                                            !dialog.from.is_empty(),
                                            egui::Button::new(tr("rename-preview")),
                                        )
                                        .clicked();
                                });
                            }
                        } else {
                            ui.push_id("rename-folder-inputs", |ui| {
                                ui.horizontal_wrapped(|ui| {
                                    ui.label(tr("rename-digits"));
                                    forms::number(
                                        ui,
                                        egui::DragValue::new(&mut dialog.digits).range(1..=20),
                                    );
                                    preview = ui.button(tr("rename-preview")).clicked();
                                });
                            });
                        }
                    });
                    if !dialog.error.is_empty() {
                        egui::ScrollArea::vertical()
                            .id_salt("rename-errors")
                            .max_height(70.)
                            .show(ui, |ui| {
                                ui.colored_label(WARNING, &dialog.error);
                            });
                    }
                    if busy || validating {
                        ui.horizontal(|ui| {
                            ui.spinner();
                            ui.label(tr(if busy {
                                "rename-working"
                            } else {
                                "rename-checking"
                            }));
                        });
                    }
                    ui.add_space(8.);
                    let total = dialog.plan().entries.len();
                    let skipped = if busy || dialog.finished {
                        total - dialog.plan().changes()
                    } else {
                        0
                    };
                    let processed = dialog.completed.len() + skipped;
                    let mut title = format!("{} ({processed}/{total})", tr("rename-preview-title"));
                    if skipped > 0 {
                        title.push_str(&format!(" / {} {skipped}", tr("convert-skipped")));
                    }
                    if !dialog.issues.is_empty() {
                        title.push_str(&format!(
                            " / {} {}",
                            tr("convert-errors"),
                            dialog.issues.len()
                        ));
                    }
                    ui.label(RichText::new(title).small().color(MUTED));
                    forms::preview_frame().show(ui, |ui| {
                        let list_height = ui.available_height().max(36.);
                        ui.spacing_mut().item_spacing.y = 0.;
                        let row_height = forms::preview_row_height(ui);
                        egui::ScrollArea::vertical()
                            .id_salt("rename-preview-list")
                            .max_height(list_height)
                            .min_scrolled_height(list_height)
                            .auto_shrink([false, false])
                            .show_rows(ui, row_height, dialog.plan().entries.len(), |ui, rows| {
                                ui.with_layout(egui::Layout::top_down(egui::Align::Min), |ui| {
                                    for index in rows {
                                        let entry = &dialog.plan().entries[index];
                                        let name = entry
                                            .target
                                            .file_name()
                                            .unwrap_or_default()
                                            .to_string_lossy();
                                        let (fill, color) = dialog.row_colors(index, entry);
                                        let (text_rect, row) =
                                            forms::preview_row(ui, row_height, fill);
                                        let mut text_ui = ui.new_child(
                                            egui::UiBuilder::new().max_rect(text_rect).layout(
                                                egui::Layout::left_to_right(egui::Align::Center),
                                            ),
                                        );
                                        text_ui.add(
                                            egui::Label::new(
                                                RichText::new(name.as_ref()).color(color),
                                            )
                                            .halign(egui::Align::Min)
                                            .truncate()
                                            .selectable(false),
                                        );
                                        row.hover_text(name.as_ref());
                                    }
                                });
                            });
                    });
                });
            if dialog.finished {
                close |= ui
                    .add_sized(
                        [ui.available_width(), forms::height()],
                        egui::Button::new(tr("access-close")),
                    )
                    .clicked();
                return;
            }
            crate::ui::direction::horizontal(ui, |ui| {
                let width = (ui.available_width() - ui.spacing().item_spacing.x) / 2.;
                let mut button = |enabled, label| {
                    ui.add_enabled_ui(enabled, |ui| {
                        ui.add_sized(
                            [width, forms::height()],
                            egui::Button::new(tr(label)).truncate(),
                        )
                    })
                    .inner
                    .hover_text(tr(label))
                    .clicked()
                };
                reset = button(editable, "reset");
                submit = button(
                    editable
                        && dialog.checked.is_some()
                        && dialog.error.is_empty()
                        && dialog.plan().changes() > 0,
                    "rename-commit",
                );
            });
        });
        if (close || modal.should_close()) && !busy {
            ctx.memory_mut(|memory| {
                if let Some(id) = memory.focused() {
                    memory.surrender_focus(id);
                }
            });
            self.release_held_input();
            return;
        }
        if reset {
            dialog.checked = None;
            dialog.validate(Ok(dialog.original.clone()), ctx);
        } else if preview {
            let candidate = if dialog.replace_tab {
                dialog.plan().replace(&dialog.from, &dialog.to)
            } else {
                dialog.plan().folder_names(dialog.digits)
            };
            dialog.validate(candidate, ctx);
        }
        let checked = submit.then(|| dialog.checked.as_deref().cloned()).flatten();
        self.rename_dialog = Some(dialog);
        if let Some(checked) = checked {
            self.start_rename(checked, ctx);
        }
    }

    pub(super) fn reflect_renamed_files(&mut self, renamed: &[(PathBuf, PathBuf)]) {
        let mapping: HashMap<_, _> = renamed.iter().cloned().collect();
        let remap = |path: PathBuf| mapping.get(&path).cloned().unwrap_or(path);
        for path in &mut self.files {
            *path = remap(std::mem::take(path));
        }
        self.checked = self.checked.drain().map(remap).collect();
        for entry in &mut self.undo_history {
            if let checked_files::UndoEntry::Selection(paths) = entry {
                *paths = paths.drain().map(remap).collect();
            }
        }
        self.sorting.stamps = self
            .sorting
            .stamps
            .drain()
            .map(|(path, stamp)| (remap(path), stamp))
            .collect();
        let changed: Vec<_> = renamed
            .iter()
            .flat_map(|(a, b)| [a.clone(), b.clone()])
            .collect();
        self.refresh_folder(self.files.clone(), &changed);
        self.inspector.invalidate();
        self.check_navigation = None;
        if let Some(store) = &self.store
            && let Err(error) = store.rename_library_images(renamed)
        {
            self.last_error = error;
        }
        self.remember_page();
        self.reload_library();
    }
}
