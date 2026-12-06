use super::{output_folder::Destination, *};
use crate::core::metadata::workflow::{Extraction, Workflow};
use std::{
    io::{self, Write},
    sync::mpsc,
    time::Duration,
};

struct ImageWorkflow {
    image_name: String,
    extraction: Extraction,
}

pub(super) struct Dialog {
    images: Vec<ImageWorkflow>,
    selected: usize,
    destination: Option<Destination>,
    folder_input: String,
    saving: Option<mpsc::Receiver<bool>>,
    #[cfg(any(target_os = "ios", target_os = "android"))]
    picker: Option<mpsc::Receiver<Option<crate::platform::export_folder::Folder>>>,
}

impl Dialog {
    #[cfg(any(target_os = "ios", target_os = "android", test))]
    pub(super) fn saving(&self) -> bool {
        self.saving.is_some()
    }

    fn restore_folder(saved: Option<Vec<u8>>) -> (Option<Destination>, String) {
        #[cfg(not(any(target_os = "ios", target_os = "android")))]
        {
            let path = saved
                .and_then(|bytes| crate::storage::decode_path(bytes).ok())
                .filter(|p| p.is_absolute())
                .or_else(downloads_dir);
            let dest = path.map(Destination::Local);
            let label = dest.as_ref().map(Destination::label).unwrap_or_default();
            (dest, label)
        }
        #[cfg(any(target_os = "ios", target_os = "android"))]
        {
            let dest = saved
                .and_then(|s| serde_json::from_slice(&s).ok())
                .map(Destination::Provider);
            let label = dest
                .as_ref()
                .map(Self::provider_path)
                .unwrap_or_else(|| tr("downloads-folder").to_owned());
            (dest, label)
        }
    }

    #[cfg(any(target_os = "ios", target_os = "android"))]
    fn provider_path(dest: &Destination) -> String {
        let Destination::Provider(folder) = dest;
        if folder.display_path.is_empty() {
            folder.label.clone()
        } else {
            folder.display_path.clone()
        }
    }

    fn remember(&self, store: Option<&Store>) -> Result<(), ()> {
        let (Some(store), Some(dest)) = (store, &self.destination) else {
            return Ok(());
        };
        let value = match dest {
            #[cfg(not(any(target_os = "ios", target_os = "android")))]
            Destination::Local(path) => crate::storage::encode_path(path),
            #[cfg(any(target_os = "ios", target_os = "android"))]
            Destination::Provider(folder) => serde_json::to_vec(folder).map_err(|_| ())?,
        };
        store.remember_workflow_folder(&value).map_err(|_| ())
    }

    fn choose_folder(&mut self, _store: Option<&Store>) -> Result<(), ()> {
        #[cfg(not(any(target_os = "ios", target_os = "android")))]
        {
            let mut picker = rfd::FileDialog::new();
            if let Some(Destination::Local(dir)) = &self.destination {
                picker = picker.set_directory(dir);
            }
            if let Some(dir) = picker.pick_folder() {
                self.folder_input = dir.display().to_string();
                self.destination = Some(Destination::Local(dir));
                self.remember(_store)?;
            }
        }
        #[cfg(any(target_os = "ios", target_os = "android"))]
        if self.picker.is_none() {
            let id = match &self.destination {
                Some(Destination::Provider(folder)) => &folder.id,
                None => "",
            };
            self.picker = Some(crate::platform::export_folder::choose_workflow_folder(id));
        }
        Ok(())
    }

    fn folder_row(
        &mut self,
        ui: &mut egui::Ui,
        ctx: &egui::Context,
        store: Option<&Store>,
    ) -> Result<(), &'static str> {
        crate::ui::direction::horizontal(ui, |ui| {
            let edge = forms::height();
            let width = (ui.available_width() - 2. * (edge + ui.spacing().item_spacing.x)).max(1.);
            let edit =
                forms::text_edit(&mut self.folder_input).id(egui::Id::unique("workflow-path"));
            #[cfg(any(target_os = "ios", target_os = "android"))]
            let edit = edit.interactive(false);
            let response = ui
                .add_sized([width, edge], edit)
                .hover_text(tr("workflow-folder"));
            #[cfg(not(any(target_os = "ios", target_os = "android")))]
            if response.changed() {
                let path = PathBuf::from(&self.folder_input);
                self.destination = path.is_absolute().then_some(Destination::Local(path));
            }
            #[cfg(any(target_os = "ios", target_os = "android"))]
            let _ = response;
            if forms::icon(ui, "workflow-browse", "workflow-folder").clicked() {
                self.choose_folder(store)
                    .map_err(|()| "the-file-operation-could-not-be-completed")?;
            }
            #[cfg(not(any(target_os = "ios", target_os = "android")))]
            let ready = self.destination.is_some();
            #[cfg(any(target_os = "ios", target_os = "android"))]
            let ready = self.picker.is_none();
            if ui
                .add_enabled_ui(ready, |ui| {
                    forms::icon(ui, "workflow-save", "workflow-download")
                })
                .inner
                .clicked()
            {
                self.start_save(ctx).map_err(|()| "workflow-save-failed")?;
            }
            Ok(())
        })
        .inner
    }

    fn start_save(&mut self, ctx: &egui::Context) -> Result<(), ()> {
        let item = &self.images[self.selected];
        let workflow = item.extraction.clone()?;
        let dest = self.destination.clone();
        #[cfg(all(target_os = "macos", not(test)))]
        let scope = if crate::platform::mac_access::sandboxed() {
            let Some(Destination::Local(dir)) = &dest else {
                return Err(());
            };
            let Some(scope) = crate::platform::mac_access::write_scope(dir).map_err(|_| ())? else {
                return Ok(());
            };
            Some(scope)
        } else {
            None
        };
        let name = output_name(&item.image_name);
        let (sender, receiver) = mpsc::channel();
        let ctx = ctx.clone();
        std::thread::Builder::new()
            .name("workflow-export".into())
            .spawn(move || {
                #[cfg(all(target_os = "macos", not(test)))]
                let _scope = scope;
                let result = save(dest.as_ref(), &name, &workflow);
                let _ = sender.send(result.is_ok());
                ctx.request_repaint();
            })
            .map_err(|_| ())?;
        self.saving = Some(receiver);
        Ok(())
    }
}

#[cfg(not(any(target_os = "ios", target_os = "android")))]
fn downloads_dir() -> Option<PathBuf> {
    dirs::download_dir().or_else(|| dirs::home_dir().map(|home| home.join("Downloads")))
}

fn output_name(image: &str) -> String {
    let stem = Path::new(image)
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("image");
    let mut name = String::new();
    for c in stem.chars() {
        if name.len() + c.len_utf8() > 220 {
            break;
        }
        name.push(if c.is_control() || r#"<>:"/\|?*"#.contains(c) {
            '_'
        } else {
            c
        });
    }
    format!("{}.workflow.json", name.trim_matches(['.', ' ']))
}

fn save(dest: Option<&Destination>, name: &str, workflow: &Workflow) -> io::Result<()> {
    #[cfg(not(any(target_os = "ios", target_os = "android")))]
    let mut temp = {
        let dest = dest.ok_or(io::ErrorKind::InvalidInput)?;
        let Destination::Local(path) = dest;
        if downloads_dir().as_ref() == Some(path) {
            std::fs::create_dir_all(path)?;
        }
        dest.temporary()?
    };
    #[cfg(any(target_os = "ios", target_os = "android"))]
    let mut temp = crate::platform::mobile::conversion_temp()?;
    temp.write_all(workflow.json.as_bytes())?;
    temp.as_file().sync_all()?;
    match dest {
        Some(dest) => dest.save(temp, name, "application/json"),
        #[cfg(any(target_os = "ios", target_os = "android"))]
        None => crate::platform::export_folder::store(
            "downloads",
            temp.path(),
            name,
            "application/json",
        ),
        #[cfg(not(any(target_os = "ios", target_os = "android")))]
        None => Err(io::ErrorKind::InvalidInput.into()),
    }
}

impl Viewer {
    fn workflow_pages(&self) -> impl Iterator<Item = (&Path, &Extraction)> {
        let (first, last) = self.focus_span();
        self.files
            .get(first..=last)
            .unwrap_or_default()
            .iter()
            .filter_map(|path| {
                self.inspector
                    .workflow(path)
                    .map(|workflow| (path.as_path(), workflow))
            })
    }

    pub(super) fn has_workflow(&self) -> bool {
        !self.files.is_empty() && !self.transition_waiting && self.workflow_pages().next().is_some()
    }

    pub(super) fn open_workflow(&mut self, ctx: &egui::Context) {
        if !self.has_workflow() {
            return;
        }
        let mut selected = 0;
        let images = self
            .workflow_pages()
            .enumerate()
            .map(|(i, (path, extraction))| {
                if self.files.get(self.focus_index).is_some_and(|p| p == path) {
                    selected = i;
                }
                ImageWorkflow {
                    image_name: self
                        .archives
                        .sort_name(path)
                        .file_name()
                        .unwrap_or_default()
                        .to_string_lossy()
                        .into_owned(),
                    extraction: extraction.clone(),
                }
            })
            .collect::<Vec<_>>();
        if images.iter().all(|image| image.extraction.is_err()) {
            self.show_toast(ctx, tr("workflow-failed"));
            return;
        }
        if images[selected].extraction.is_err() {
            selected = images
                .iter()
                .position(|image| image.extraction.is_ok())
                .unwrap_or_default();
        }
        let saved = self
            .store
            .as_ref()
            .and_then(|store| store.workflow_folder().ok().flatten());
        let (destination, folder_input) = Dialog::restore_folder(saved);
        self.workflow_dialog = Some(Dialog {
            images,
            selected,
            destination,
            folder_input,
            saving: None,
            #[cfg(any(target_os = "ios", target_os = "android"))]
            picker: None,
        });
        self.release_held_input();
        self.canvas_drag = None;
    }

    pub(super) fn workflow_window(&mut self, ctx: &egui::Context) {
        let Some(mut d) = self.workflow_dialog.take() else {
            return;
        };
        if let Some(rx) = &d.saving {
            match rx.try_recv() {
                Ok(true) => {
                    let _ = d.remember(self.store.as_ref());
                    self.show_toast(ctx, tr("convert-success"));
                    return;
                }
                Ok(false) | Err(mpsc::TryRecvError::Disconnected) => {
                    self.show_toast(ctx, tr("workflow-save-failed"));
                    return;
                }
                Err(mpsc::TryRecvError::Empty) => {}
            }
        }
        #[cfg(any(target_os = "ios", target_os = "android"))]
        if let Some(rx) = &d.picker {
            match rx.try_recv() {
                Ok(selection) => {
                    if let Some(folder) = selection {
                        let dest = Destination::Provider(folder);
                        d.folder_input = Dialog::provider_path(&dest);
                        d.destination = Some(dest);
                        if d.remember(self.store.as_ref()).is_err() {
                            self.show_toast(ctx, tr("the-file-operation-could-not-be-completed"));
                            return;
                        }
                    }
                    d.picker = None;
                }
                Err(mpsc::TryRecvError::Disconnected) => {
                    self.show_toast(ctx, tr("access-action-failed"));
                    return;
                }
                Err(mpsc::TryRecvError::Empty) => {
                    ctx.request_repaint_after(Duration::from_millis(80))
                }
            }
        }
        let mut close = false;
        let mut error = None;
        let modal = overlay::content_height(ctx, "workflow-window", self.fullscreen, |ui| {
            ui.add_enabled_ui(d.saving.is_none(), |ui| {
                close = overlay::title_row(ui, "ai-info", "workflow-close");
                egui::ScrollArea::vertical().show(ui, |ui| {
                    if d.images.len() > 1 {
                        for (index, image) in d.images.iter().enumerate() {
                            ui.selectable_value(&mut d.selected, index, &image.image_name);
                        }
                    } else {
                        ui.label(&d.images[d.selected].image_name);
                    }
                    let item = &d.images[d.selected];
                    let Ok(graph) = &item.extraction else {
                        error = Some("workflow-failed");
                        return;
                    };
                    ui.label(format!(
                        "ComfyUI  ·  {}",
                        crate::i18n::format(
                            "workflow-nodes",
                            &[("count", &graph.nodes.to_string())]
                        )
                    ));
                    if let Some(model) = &graph.model {
                        ui.label(model);
                    }
                    ui.weak(output_name(&item.image_name));
                    error = d.folder_row(ui, ctx, self.store.as_ref()).err();
                });
            });
        });
        if let Some(key) = error {
            self.show_toast(ctx, tr(key));
        } else if d.saving.is_some() || (!close && !modal.should_close()) {
            if d.saving.is_some() {
                ctx.request_repaint_after(Duration::from_millis(100));
            }
            self.workflow_dialog = Some(d);
        }
    }
}

#[cfg(all(test, not(any(target_os = "ios", target_os = "android"))))]
mod tests {
    use super::*;
    #[test]
    fn save_exports_exact_json_without_overwriting_existing_files() {
        let dir = tempfile::tempdir().unwrap();
        let dest = Destination::Local(dir.path().to_owned());
        let graph = Workflow {
            json: r#"{"text":"한글","seed":18446744073709551617}"#.into(),
            nodes: 1,
            model: None,
        };
        let name = output_name("테스트.png");
        assert_eq!(name, "테스트.workflow.json");
        save(Some(&dest), &name, &graph).unwrap();
        assert_eq!(
            std::fs::read_to_string(dir.path().join(&name)).unwrap(),
            graph.json
        );
        assert_eq!(
            save(Some(&dest), &name, &graph).unwrap_err().kind(),
            io::ErrorKind::AlreadyExists
        );
        assert_eq!(dir.path().read_dir().unwrap().count(), 1);
    }
}
