use super::*;
use crate::core::media::convert::{self, Format, Options};
use std::{
    collections::HashSet,
    io,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
    time::Duration,
};

use super::output_folder::Destination;

#[derive(Clone)]
struct Entry {
    source: PathBuf,
    stem: String,
    label: String,
}
#[derive(Default)]
struct Status {
    done: usize,
    success: usize,
    skipped: HashSet<usize>,
    frame: usize,
    errors: std::collections::BTreeMap<usize, String>,
    finished: bool,
}
struct Job {
    status: Arc<Mutex<Status>>,
    cancel: Arc<AtomicBool>,
}
impl Drop for Job {
    fn drop(&mut self) {
        self.cancel.store(true, Ordering::Relaxed);
    }
}
pub(super) struct Dialog {
    entries: Vec<Entry>,
    current: String,
    options: Options,
    locked: bool,
    prefix: String,
    suffix: String,
    destination: Option<Destination>,
    occupied: HashSet<String>,
    names: Vec<OutputName>,
    error: String,
    listing: Option<mpsc::Receiver<io::Result<HashSet<String>>>>,
    #[cfg(any(target_os = "ios", target_os = "android"))]
    source_id: String,
    #[cfg(any(target_os = "ios", target_os = "android"))]
    picker: Option<mpsc::Receiver<Option<crate::platform::export_folder::Folder>>>,
    job: Option<Job>,
    checking: bool,
    confirm: bool,
    completion_handled: bool,
    last_progress: usize,
    #[cfg(not(any(target_os = "ios", target_os = "android")))]
    source_folder: PathBuf,
    #[cfg(not(any(target_os = "ios", target_os = "android")))]
    folder_input: String,
}
#[derive(Clone)]
struct OutputName {
    name: String,
    conflict: bool,
}

pub(super) const CONFLICT_TEXT: Color32 = Color32::from_rgb(255, 137, 144);
pub(super) const PROBLEM_FILL: Color32 = Color32::from_rgb(116, 41, 46);
pub(super) const SUCCESS_FILL: Color32 = Color32::from_rgb(35, 94, 62);

fn preview_row(
    ui: &mut egui::Ui,
    row_height: f32,
    number_width: f32,
    cells: [&str; 3],
    fill: Option<Color32>,
    color: Color32,
    detail: Option<&str>,
) {
    let (rect, response) = forms::preview_row(ui, row_height, fill);
    let gap = ui.spacing().item_spacing.x;
    let name_width = ((rect.width() - number_width - 2. * gap) / 2.).max(1.);
    let mut x = rect.left();
    for (label, width) in cells
        .into_iter()
        .zip([number_width, name_width, name_width])
    {
        let cell =
            egui::Rect::from_min_size(egui::pos2(x, rect.top()), egui::vec2(width, rect.height()));
        let mut cell_ui = ui.new_child(
            egui::UiBuilder::new()
                .max_rect(crate::ui::direction::mirror(cell, rect))
                .layout(crate::ui::direction::flow()),
        );
        cell_ui.add(
            egui::Label::new(RichText::new(label).color(color))
                .selectable(false)
                .truncate()
                .show_tooltip_when_elided(detail.is_none()),
        );
        x += width + gap;
    }
    if let Some(detail) = detail {
        response.hover_text(detail);
    }
}

impl Dialog {
    #[cfg(any(target_os = "ios", target_os = "android", test))]
    pub(super) fn dismiss_prompt(&mut self) -> bool {
        if std::mem::take(&mut self.confirm) {
            return true;
        }
        if self.offer_folder() {
            self.completion_handled = true;
            return true;
        }
        false
    }

    fn offer_folder(&self) -> bool {
        crate::app::is_mobile()
            && !self.completion_handled
            && self.job.as_ref().is_some_and(|job| {
                let status = job.status.lock().unwrap();
                status.finished && status.success > 0
            })
    }

    pub(super) fn busy(&self) -> bool {
        self.job
            .as_ref()
            .is_some_and(|j| !j.status.lock().unwrap().finished)
    }
    fn plan(&mut self) {
        self.names.clear();
        self.error.clear();
        let mut seen = HashMap::new();
        for entry in &self.entries {
            let name = format!(
                "{}{}{}.{}",
                self.prefix,
                entry.stem,
                self.suffix,
                self.options.format.ext()
            );
            let path = Path::new(&name);
            if path.file_name() != Some(path.as_os_str())
                || !crate::core::file_rename::valid_name(path)
            {
                self.error = tr("rename-invalid-name").into();
            }
            let key = name.to_lowercase();
            let occupied = self.occupied.contains(&key);
            let previous = seen.insert(key, self.names.len());
            if let Some(index) = previous {
                self.names[index].conflict = true;
            }
            self.names.push(OutputName {
                name,
                conflict: occupied || previous.is_some(),
            });
        }
    }
    #[cfg(not(any(target_os = "ios", target_os = "android")))]
    fn select_local(&mut self, path: PathBuf) {
        self.folder_input = path.to_string_lossy().into_owned();
        self.destination = Some(Destination::Local(path.clone()));
        let (tx, rx) = mpsc::channel();
        self.listing = Some(rx);
        std::thread::spawn(move || {
            let result = std::fs::read_dir(path).and_then(|dir| {
                dir.map(|e| e.map(|e| e.file_name().to_string_lossy().to_lowercase()))
                    .collect()
            });
            let _ = tx.send(result);
        });
    }
    fn poll(&mut self) {
        if let Some(rx) = &self.listing
            && let Ok(result) = rx.try_recv()
        {
            self.listing = None;
            match result {
                Ok(names) => {
                    self.occupied = names;
                    self.plan();
                }
                Err(e) => {
                    self.checking = false;
                    self.destination = None;
                    self.error = e.to_string();
                }
            }
        }
        #[cfg(any(target_os = "ios", target_os = "android"))]
        if let Some(rx) = &self.picker {
            match rx.try_recv() {
                Ok(Some(mut folder)) => {
                    self.picker = None;
                    if self.checking
                        && let Some(Destination::Provider(old)) = &self.destination
                    {
                        folder.same_source = old.same_source;
                    }
                    self.occupied = folder.names.drain(..).map(|s| s.to_lowercase()).collect();
                    self.destination = Some(Destination::Provider(folder));
                    self.plan();
                }
                Ok(None) | Err(mpsc::TryRecvError::Disconnected) => {
                    self.picker = None;
                    if self.checking {
                        self.checking = false;
                        self.error = tr("folder-unavailable").into();
                    }
                }
                Err(mpsc::TryRecvError::Empty) => {}
            }
        }
    }
    fn choose(&mut self) {
        #[cfg(not(any(target_os = "ios", target_os = "android")))]
        {
            let mut picker = rfd::FileDialog::new();
            if let Some(Destination::Local(path)) = &self.destination {
                picker = picker.set_directory(path);
            }
            if let Some(path) = picker.pick_folder() {
                self.select_local(path);
            }
        }
        #[cfg(any(target_os = "ios", target_os = "android"))]
        if self.picker.is_none() {
            self.picker = Some(crate::platform::export_folder::pick(&self.source_id, true));
        }
    }
    fn same_folder(&self) -> bool {
        match &self.destination {
            #[cfg(not(any(target_os = "ios", target_os = "android")))]
            Some(Destination::Local(path)) => {
                path == &self.source_folder
                    || path.canonicalize().is_ok_and(|dir| {
                        self.source_folder.canonicalize().ok().as_ref() == Some(&dir)
                    })
            }
            #[cfg(any(target_os = "ios", target_os = "android"))]
            Some(Destination::Provider(folder)) => {
                folder.id == self.source_id || folder.same_source
            }
            None => false,
        }
    }

    fn check_destination(&mut self) {
        match self.destination.clone() {
            #[cfg(not(any(target_os = "ios", target_os = "android")))]
            Some(Destination::Local(path)) => self.select_local(path),
            #[cfg(any(target_os = "ios", target_os = "android"))]
            Some(Destination::Provider(f)) => {
                self.picker = Some(crate::platform::export_folder::pick(&f.id, false));
            }
            None => return,
        }
        self.checking = true;
    }

    fn pending(&self) -> bool {
        #[cfg(any(target_os = "ios", target_os = "android"))]
        if self.picker.is_some() {
            return true;
        }
        self.listing.is_some()
    }

    fn folder_field(&mut self, ui: &mut egui::Ui) {
        crate::ui::direction::horizontal(ui, |ui| {
            #[cfg(any(target_os = "android", target_os = "ios"))]
            let mut path = self
                .destination
                .as_ref()
                .map(Destination::label)
                .unwrap_or_default();
            let button_width = ui
                .painter()
                .layout_no_wrap(
                    tr("change").into(),
                    egui::TextStyle::Button.resolve(ui.style()),
                    INK,
                )
                .size()
                .x
                + 25.;
            let width = (ui.available_width() - button_width - forms::GAP).max(40.);
            #[cfg(any(target_os = "android", target_os = "ios"))]
            ui.add_sized(
                [width, forms::height()],
                forms::text_edit(&mut path)
                    .interactive(false)
                    .hint_text(tr("choose-move-folder")),
            );
            #[cfg(not(any(target_os = "android", target_os = "ios")))]
            {
                let edit = ui.add_sized(
                    [width, forms::height()],
                    forms::text_edit(&mut self.folder_input).hint_text(tr("choose-move-folder")),
                );
                if edit.changed() {
                    self.listing = None;
                    self.destination = None;
                    self.occupied.clear();
                    self.plan();
                }
                if edit.lost_focus() && self.destination.is_none() && !self.folder_input.is_empty()
                {
                    let folder = PathBuf::from(&self.folder_input);
                    if folder.is_absolute() {
                        self.select_local(folder);
                    } else {
                        self.error = tr("choose-absolute-move-path").into();
                    }
                }
            }
            if ui
                .add_sized(
                    [button_width, forms::height()],
                    egui::Button::new(tr("change")),
                )
                .clicked()
            {
                self.choose();
            }
        });
    }

    fn name_fields(&mut self, ui: &mut egui::Ui) {
        let mut changed = false;
        ui.columns(3, |cols| {
            changed |= cols[0]
                .add(
                    forms::text_edit(&mut self.prefix)
                        .hint_text(tr("convert-prefix"))
                        .desired_width(f32::INFINITY),
                )
                .changed();
            changed |= cols[1]
                .add(
                    forms::text_edit(&mut self.suffix)
                        .hint_text(tr("convert-suffix"))
                        .desired_width(f32::INFINITY),
                )
                .changed();
            let old = self.options.format;
            egui::ComboBox::from_id_salt("convert-format")
                .width(cols[2].available_width())
                .selected_text(old.ext().to_uppercase())
                .show_ui(&mut cols[2], |ui| {
                    for f in Format::ALL {
                        ui.selectable_value(&mut self.options.format, f, f.ext().to_uppercase());
                    }
                });
            changed |= old != self.options.format;
        });
        if changed {
            self.plan();
        }
    }

    fn size_fields(&mut self, ui: &mut egui::Ui) {
        ui.horizontal_wrapped(|ui| {
            for axis in 0..2 {
                ui.label(tr(if axis == 0 {
                    "convert-width"
                } else {
                    "convert-height"
                }));
                if ui
                    .add(
                        egui::DragValue::new(&mut self.options.target[axis])
                            .range(1..=32768)
                            .suffix(" px"),
                    )
                    .changed()
                    && self.locked
                {
                    self.options.link_dimension(axis);
                }
            }
            if ui.checkbox(&mut self.locked, tr("convert-lock")).changed() {
                if self.locked {
                    self.options.link_dimension(0);
                } else {
                    self.options.linked_axis = None;
                }
            }
        });
        ui.scope(|ui| {
            ui.spacing_mut().item_spacing.y = 2.;
            ui.spacing_mut().interact_size.y = 24.;
            ui.checkbox(&mut self.options.same_scale, tr("convert-scale"));
            ui.checkbox(&mut self.options.no_enlarge, tr("convert-limit"));
        });
    }

    fn preview_rows(&mut self, ui: &mut egui::Ui, status: Option<&Status>, bottom: f32) {
        let done = status.map_or(0, |s| s.done);
        let mut title = format!(
            "{} ({done}/{})",
            tr("rename-preview-title"),
            self.entries.len()
        );
        if let Some(s) = status {
            for (key, count) in [
                ("convert-skipped", s.skipped.len()),
                ("convert-errors", s.errors.len()),
            ] {
                if count > 0 {
                    title.push_str(&format!(" / {} {count}", tr(key)));
                }
            }
        }
        ui.spacing_mut().item_spacing.y = 0.;
        ui.label(RichText::new(title).small().color(MUTED));
        forms::preview_frame().show(ui, |ui| {
            let row_height = forms::preview_row_height(ui);
            let number_width = ui
                .painter()
                .layout_no_wrap(
                    "0".repeat(self.entries.len().to_string().len()),
                    egui::TextStyle::Body.resolve(ui.style()),
                    INK,
                )
                .size()
                .x
                .ceil()
                .max(20.);
            preview_row(
                ui,
                row_height,
                number_width,
                ["#", tr("convert-before"), tr("convert-after")],
                None,
                MUTED,
                None,
            );
            let height = (bottom - ui.next_widget_position().y - 1.).max(1.);
            let mut scroll = egui::ScrollArea::vertical()
                .id_salt("convert-preview")
                .max_height(height)
                .min_scrolled_height(height)
                .auto_shrink([false, false]);
            if let Some(s) = status
                && self.last_progress != s.done
            {
                let bottom = (s.done + 1) as f32 * row_height;
                scroll = scroll.vertical_scroll_offset((bottom - height).max(0.));
                self.last_progress = s.done;
            }
            scroll.show_rows(ui, row_height, self.entries.len(), |ui, rows| {
                for index in rows {
                    let output = &self.names[index];
                    let error = status
                        .and_then(|s| s.errors.get(&index))
                        .map(String::as_str);
                    let skipped = status.is_some_and(|s| s.skipped.contains(&index));
                    let detail = if skipped || output.conflict {
                        Some("convert-name-conflict")
                    } else {
                        error
                    };
                    let (fill, color) =
                        if skipped || error.is_some() || (status.is_some() && output.conflict) {
                            (Some(PROBLEM_FILL), Color32::WHITE)
                        } else if status.is_some_and(|s| index < s.done) {
                            (Some(SUCCESS_FILL), Color32::WHITE)
                        } else if output.conflict {
                            (None, CONFLICT_TEXT)
                        } else {
                            (None, INK)
                        };
                    let progress;
                    let after = if let Some(s) = status
                        && index == s.done
                        && !s.finished
                        && s.frame > 0
                    {
                        progress =
                            format!("{}  ·  {} {}", output.name, tr("convert-frame"), s.frame);
                        &progress
                    } else if let Some(error) = error {
                        progress = format!("{}  ·  {}", output.name, tr(error));
                        &progress
                    } else {
                        &output.name
                    };
                    preview_row(
                        ui,
                        row_height,
                        number_width,
                        [&(index + 1).to_string(), &self.entries[index].label, after],
                        fill,
                        color,
                        detail.map(tr),
                    );
                }
            });
        });
    }

    fn start(&mut self, ctx: egui::Context) -> convert::Result<()> {
        let dest = self
            .destination
            .clone()
            .ok_or_else(|| tr("choose-move-folder"))?;
        #[cfg(not(any(target_os = "ios", target_os = "android")))]
        let needs_write = self.names.iter().any(|name| !name.conflict);
        #[cfg(all(target_os = "macos", not(test)))]
        let lease = if needs_write {
            let Destination::Local(dir) = &dest;
            let Some(access) = crate::platform::mac_access::write_scope(dir)? else {
                return Ok(());
            };
            Some(access)
        } else {
            None
        };
        #[cfg(not(any(target_os = "ios", target_os = "android")))]
        if needs_write {
            drop(dest.temporary()?);
        }
        #[cfg(all(target_os = "macos", not(test)))]
        if needs_write && crate::platform::mac_access::sandboxed() {
            let Destination::Local(dir) = &dest;
            if !crate::platform::mac_access::has_grant(dir)
                && let Err(warning) = crate::platform::mac_access::remember(dir)
            {
                self.error = warning;
            }
        }
        let entries = self.entries.clone();
        let names = self.names.clone();
        let options = self.options;
        let status = Arc::new(Mutex::new(Status::default()));
        let cancel = Arc::new(AtomicBool::new(false));
        let job = Job {
            status: status.clone(),
            cancel: cancel.clone(),
        };
        std::thread::Builder::new()
            .name("image-conversion".into())
            .spawn(move || {
                #[cfg(all(target_os = "macos", not(test)))]
                let _lease = lease;
                let live = || !cancel.load(Ordering::Relaxed);
                for (index, (entry, name)) in entries.iter().zip(names).enumerate() {
                    if !live() {
                        break;
                    }
                    let result = (|| -> convert::Result<bool> {
                        if name.conflict {
                            return Ok(false);
                        }
                        let mut temp = dest.temporary()?;
                        convert::write(&entry.source, temp.as_file_mut(), options, &live, |n| {
                            status.lock().unwrap().frame = n
                        })?;
                        if !live() {
                            return Err(io::Error::from(io::ErrorKind::Interrupted).into());
                        }
                        temp.as_file().sync_all()?;
                        match dest.save(
                            temp,
                            &name.name,
                            &format!(
                                "image/{}",
                                if options.format == Format::Jpeg {
                                    "jpeg"
                                } else {
                                    options.format.ext()
                                }
                            ),
                        ) {
                            Ok(()) => Ok(true),
                            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => Ok(false),
                            Err(error) => Err(error.into()),
                        }
                    })();
                    let mut s = status.lock().unwrap();
                    s.frame = 0;
                    match result {
                        Ok(true) => s.success += 1,
                        Ok(false) => {
                            s.skipped.insert(index);
                        }
                        Err(_) if !live() => break,
                        Err(e) => {
                            s.errors.insert(index, e.to_string());
                        }
                    }
                    s.done += 1;
                    ctx.request_repaint();
                }
                let mut s = status.lock().unwrap();

                s.finished = true;
                drop(s);
                ctx.request_repaint();
            })?;
        self.job = Some(job);
        Ok(())
    }
}
impl Viewer {
    pub(super) fn open_convert_dialog(&mut self, ctx: &egui::Context) {
        if self.listing.is_some() || self.file_job.is_some() {
            self.show_toast(ctx, tr("rename-wait-for-list"));
            return;
        }
        let Some(current) = self.files.get(self.focus_index) else {
            return;
        };
        let Some(&size) = self
            .page_sizes
            .get(current)
            .or_else(|| self.pictures.get(current).map(|pic| &pic.original))
        else {
            self.show_toast(ctx, tr("convert-wait"));
            return;
        };
        let entries: Vec<_> = self
            .files
            .iter()
            .map(|source| {
                let name = self.archives.sort_name(source);
                Entry {
                    source: source.clone(),
                    stem: name
                        .file_stem()
                        .unwrap_or_default()
                        .to_string_lossy()
                        .into_owned(),
                    label: name
                        .file_name()
                        .unwrap_or_default()
                        .to_string_lossy()
                        .into_owned(),
                }
            })
            .collect();
        let mut dialog = Dialog {
            current: entries[self.focus_index].label.clone(),
            entries,
            options: Options {
                reference: size,
                target: size,
                no_enlarge: true,
                same_scale: true,
                linked_axis: Some(0),
                format: Format::Jpeg,
            },
            locked: true,
            prefix: String::new(),
            suffix: String::new(),
            destination: None,
            occupied: HashSet::new(),
            names: Vec::new(),
            error: String::new(),
            listing: None,
            job: None,
            checking: false,
            confirm: false,
            completion_handled: false,
            last_progress: 0,
            #[cfg(not(any(target_os = "ios", target_os = "android")))]
            folder_input: String::new(),
            #[cfg(not(any(target_os = "ios", target_os = "android")))]
            source_folder: self
                .archive_source()
                .unwrap_or(current)
                .parent()
                .unwrap_or(Path::new(""))
                .to_owned(),
            #[cfg(any(target_os = "ios", target_os = "android"))]
            source_id: crate::core::documents::source_identity(&self.page_location(current))
                .map(|(_, id)| id)
                .unwrap_or_default(),
            #[cfg(any(target_os = "ios", target_os = "android"))]
            picker: None,
        };
        #[cfg(not(any(target_os = "ios", target_os = "android")))]
        if let Some(folder) = self.archive_source().unwrap_or(current).parent() {
            dialog.select_local(folder.to_owned());
        }
        #[cfg(any(target_os = "ios", target_os = "android"))]
        if !dialog.source_id.is_empty() {
            dialog.picker = Some(crate::platform::export_folder::pick(
                &dialog.source_id,
                false,
            ));
        }
        dialog.plan();
        self.convert_dialog = Some(dialog);
        self.menu_open = false;
        self.library.open = false;
        self.zoom_input = None;
        self.release_held_input();
        self.canvas_drag = None;
    }
    pub(super) fn convert_window(&mut self, ctx: &egui::Context) {
        let Some(mut d) = self.convert_dialog.take() else {
            return;
        };
        d.poll();
        let mut close = false;
        let mut open = false;
        let mut start = false;
        if d.checking && !d.pending() {
            d.checking = false;
            d.confirm = d.error.is_empty() && d.destination.is_some();
        }
        let dismiss = if d.confirm {
            let question = if d.same_folder() {
                "convert-same-folder"
            } else {
                "convert-confirm-start"
            };
            let detail = d
                .names
                .iter()
                .any(|name| name.conflict)
                .then_some("convert-skip-conflicts");
            if let Some(accept) =
                confirmation::show(ctx, "convert-confirm", question, detail, "convert-action")
            {
                start = accept;
                d.confirm = false;
            }
            false
        } else if d.offer_folder() {
            if let Some(accept) = confirmation::show(
                ctx,
                "convert-open-folder",
                "convert-open-folder",
                None,
                "open",
            ) {
                open = accept;
                d.completion_handled = true;
            }
            false
        } else {
            overlay::show(ctx, "convert-images-window", self.fullscreen, |ui| {
                crate::ui::direction::window_row(ui, |ui| {
                    ui.heading(tr("convert-images"));
                    ui.with_layout(crate::ui::direction::trailing(), |ui| {
                        if forms::icon(ui, "convert-close", "back-to-viewer").clicked() {
                            if let Some(job) = &d.job {
                                job.cancel.store(true, Ordering::Relaxed);
                            }
                            close = true;
                        }
                    });
                });
                let count = d.entries.len();
                let progress = d.job.as_ref().map(|job| job.status.clone());
                let status = progress.as_ref().map(|s| s.lock().unwrap());
                let footer_height = if status.is_some() {
                    ui.spacing().interact_size.y
                        + ui.text_style_height(&egui::TextStyle::Body)
                        + forms::GAP
                } else {
                    forms::height()
                };
                let body_height = (ui.available_height() - footer_height - forms::GAP).max(1.);
                let body_bottom = ui.next_widget_position().y + body_height;
                let preview_min = ui.text_style_height(&egui::TextStyle::Small)
                    + 2. * forms::preview_row_height(ui)
                    + forms::GAP
                    + 2.;
                egui::ScrollArea::vertical()
                    .max_height((body_height - preview_min).max(1.))
                    .min_scrolled_height(1.)
                    .id_salt("convert-form")
                    .auto_shrink([false, true])
                    .show(ui, |ui| {
                        ui.horizontal_wrapped(|ui| {
                            ui.label(format!(
                                "{}  ·  {} × {} px",
                                d.current, d.options.reference[0], d.options.reference[1]
                            ));
                            if count > 1 {
                                ui.weak(crate::i18n::format(
                                    "convert-others",
                                    &[("count", &(count - 1).to_string())],
                                ));
                            }
                        });
                        ui.add_enabled_ui(d.job.is_none() && !d.checking && !d.confirm, |ui| {
                            d.folder_field(ui);
                            d.name_fields(ui);
                            d.size_fields(ui);
                        });
                        if !d.error.is_empty() {
                            ui.colored_label(WARNING, &d.error);
                        }
                    });
                ui.scope(|ui| d.preview_rows(ui, status.as_deref(), body_bottom));
                if let Some(s) = status.as_ref() {
                    ui.add(
                        egui::ProgressBar::new(s.done as f32 / count as f32)
                            .text(format!("{} / {count}", s.done)),
                    );
                    if s.finished {
                        ui.label(format!("{} {}", tr("convert-success"), s.success));
                        if s.success > 0 && !d.completion_handled && !crate::app::is_mobile() {
                            d.completion_handled = true;
                            open = true;
                        }
                    }
                } else {
                    drop(status);
                    let ready =
                        !d.pending() && !d.confirm && d.destination.is_some() && d.error.is_empty();
                    if ui
                        .add_enabled(
                            ready,
                            egui::Button::new((
                                egui::Atom::grow(),
                                tr("convert-action"),
                                egui::Atom::grow(),
                            ))
                            .min_size(egui::vec2(ui.available_width(), forms::height())),
                        )
                        .clicked()
                    {
                        d.check_destination();
                    }
                }
            })
            .should_close()
        };
        if start && let Err(e) = d.start(ctx.clone()) {
            d.error = e.to_string();
        }
        if open {
            match &d.destination {
                #[cfg(not(any(target_os = "ios", target_os = "android")))]
                Some(Destination::Local(path)) => {
                    if self.new_window(Some(path)) {
                        close = crate::app::is_mobile();
                    } else {
                        d.error.clone_from(&self.last_error);
                    }
                }
                #[cfg(any(target_os = "ios", target_os = "android"))]
                Some(Destination::Provider(folder)) => {
                    match crate::platform::mobile::output_source(&folder.id, &folder.label) {
                        Ok(path) => close = self.open_from_user(path),
                        Err(e) => d.error = e,
                    }
                }
                None => {}
            }
        }
        if !close && (!dismiss || d.busy()) {
            if d.pending() || d.busy() || start {
                ctx.request_repaint_after(Duration::from_millis(60));
            }
            self.convert_dialog = Some(d);
        }
    }
}
