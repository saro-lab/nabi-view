use super::*;
use crate::core::library::{self, Entry, Kind};
use std::sync::mpsc;

const ROW_HEIGHT: f32 = 68.;
const THUMBNAIL_SIZE: f32 = 56.;
const MIN_COLUMN_WIDTH: f32 = 240.;
const TEXTURE_LIMIT: usize = 64;
const THUMBNAIL_RESERVATION: usize =
    library::THUMBNAIL_EDGE as usize * library::THUMBNAIL_EDGE as usize * 4;
const NAME_FIELD: &str = "bookmark-name";

#[path = "library_cover.rs"]
mod folder_cover;
#[path = "library_preview.rs"]
mod opening_preview;

#[cfg(test)]
#[path = "library_cache_tests.rs"]
mod memory_cache_tests;

#[cfg(test)]
#[path = "library_bookmark_tests.rs"]
mod pinned_bookmark_tests;

pub(super) struct Item {
    pub entry: Entry,
    can_remove: bool,
    can_rename: bool,
    cover: Option<Cover>,
    strip_cover: Option<(PathBuf, String)>,
    key: Option<String>,
}

#[derive(Clone)]
enum Cover {
    Image(PathBuf),
    Collection(String),
}

impl Cover {
    fn for_entry(folder: &Path, saved: Option<&Path>) -> Option<Self> {
        if crate::app::is_mobile() {
            if let Some(id) = collection_id(folder) {
                return Some(Self::Collection(id));
            }
            if let Some(first) = library::first_image(folder) {
                #[cfg(any(target_os = "ios", target_os = "android", test))]
                if crate::core::archive::is_archive(&first)
                    && let Some(archive) = crate::core::documents::source_local_path(&first)
                    && let Some(page) = crate::core::archive::first_page(&archive)
                {
                    return Some(Self::Image(first.join(page)));
                }
                return Some(Self::Image(first));
            }
        }
        saved.map(|image| Self::Image(image.to_owned()))
    }

    fn key(&self, generation: u64) -> Option<String> {
        match self {
            Self::Image(image) => library::thumbnail_key(image),
            Self::Collection(id) => Some(format!("collection/{generation}/{id}")),
        }
    }
}

fn collection_id(folder: &Path) -> Option<String> {
    #[cfg(any(target_os = "ios", target_os = "android", test))]
    {
        let (root, id) = crate::core::documents::source_identity(folder)?;
        (root == folder && crate::core::photo_library::label(&id).is_some()).then_some(id)
    }
    #[cfg(not(any(target_os = "ios", target_os = "android", test)))]
    {
        let _ = folder;
        None
    }
}

impl Item {
    #[cfg(test)]
    pub(super) fn for_test(entry: Entry) -> Self {
        Self::new(entry)
    }

    fn new(entry: Entry) -> Self {
        let cover = Cover::for_entry(&entry.folder, entry.image.as_deref());
        let key = cover.as_ref().and_then(|cover| cover.key(0));
        Self {
            can_remove: true,
            can_rename: entry.kind == Kind::Bookmark,
            entry,
            cover,
            strip_cover: None,
            key,
        }
    }

    fn shown(&self) -> Option<&str> {
        self.key.as_deref().or(self.fallback())
    }

    fn fallback(&self) -> Option<&str> {
        match self.cover {
            Some(Cover::Collection(_)) => None,
            _ => self.entry.thumbnail.as_deref(),
        }
    }

    fn job(&self) -> Option<Job> {
        Some(Job {
            shown: self.shown()?.to_owned(),
            source: self.cover.clone().zip(self.key.clone()),
            fallback: self
                .fallback()
                .filter(|key| Some(*key) != self.key.as_deref())
                .map(str::to_owned),
            owner: (self.entry.kind, self.entry.folder.clone()),
            folder_cover: crate::app::is_mobile(),
            strip_page: self.strip_cover.as_ref().map(|(page, _)| page.clone()),
        })
    }
}

#[derive(Default)]
pub(super) struct Library {
    pub open: bool,
    tab: Kind,
    pub items: Vec<Item>,
    pub remember: Option<PathBuf>,
    pub clear_prompt: bool,
    pub dialog: Option<BookmarkDialog>,
    thumbnails: Thumbnails,
    pub(super) waiting_for_thumbnail_budget: bool,
    cover_generation: u64,
    #[cfg(any(target_os = "ios", target_os = "android"))]
    cover_revision: u64,
    opening_preview: Option<opening_preview::OpeningPreview>,
    #[cfg(test)]
    preview_test_status: Option<crate::core::ios_access::PhotoStatus>,
}

impl Library {
    fn only_starter_bookmarks(&self) -> bool {
        self.items.iter().all(|item| {
            item.entry.kind == Kind::Bookmark
                && item.entry.name.is_none()
                && item.entry.image.is_none()
                && (!item.can_remove || matches!(item.cover, Some(Cover::Collection(_))))
        })
    }
    #[cfg(any(target_os = "ios", test))]
    fn pin_bookmark(&mut self, folder: PathBuf) {
        let first = self
            .items
            .iter()
            .position(|item| item.entry.kind == Kind::Bookmark)
            .unwrap_or(self.items.len());
        let stored = self.items[first..]
            .iter()
            .position(|item| item.entry.kind == Kind::Bookmark && item.entry.folder == folder);
        let mut item = if let Some(index) = stored {
            self.items.remove(first + index)
        } else {
            let mut shortcut = Item::new(Entry {
                kind: Kind::Bookmark,
                folder,
                image: None,
                name: None,
                thumbnail: None,
                available: true,
            });
            shortcut.can_rename = false;
            shortcut
        };
        item.can_remove = false;
        self.items.insert(first, item);
    }

    fn thumbnail(&self, item: &Item) -> Option<&egui::TextureHandle> {
        item.shown()
            .and_then(|key| self.thumbnails.textures.get(key))
            .or_else(|| {
                item.strip_cover
                    .as_ref()
                    .and_then(|(_, key)| self.thumbnails.textures.get(key))
            })
            .or_else(|| {
                item.fallback()
                    .and_then(|key| self.thumbnails.textures.get(key))
            })
            .map(|(texture, _)| texture)
    }

    pub(super) fn thumbnails_pending(&self) -> bool {
        self.thumbnails
            .worker
            .as_ref()
            .is_some_and(|worker| worker.pending > 0)
    }

    pub(super) fn thumbnail_textures(&self) -> impl Iterator<Item = &egui::TextureHandle> {
        self.thumbnails
            .textures
            .values()
            .map(|(texture, _)| texture)
            .chain(
                self.dialog
                    .iter()
                    .filter_map(|dialog| dialog.preview.as_ref()),
            )
            .chain(self.opening_preview.iter().map(|preview| &preview.texture))
    }

    pub(super) fn trim_thumbnails(&mut self, bytes_to_free: usize) -> usize {
        self.trim_thumbnails_except(bytes_to_free, None)
    }

    fn trim_thumbnails_except(
        &mut self,
        bytes_to_free: usize,
        visible: Option<&HashSet<String>>,
    ) -> usize {
        let previews = [
            self.dialog
                .as_ref()
                .and_then(|dialog| dialog.preview.as_ref())
                .map(egui::TextureHandle::id),
            self.opening_preview
                .as_ref()
                .map(|preview| preview.texture.id()),
        ];
        let textures = &mut self.thumbnails.textures;
        if bytes_to_free == 0 && textures.len() <= TEXTURE_LIMIT {
            return 0;
        }
        let mut used: Vec<_> = textures
            .iter()
            .filter(|(key, (texture, _))| {
                visible.is_none_or(|visible| {
                    !visible.contains(*key) && !previews.contains(&Some(texture.id()))
                })
            })
            .map(|(key, (_, frame))| (*frame, key.clone()))
            .collect();
        used.sort_unstable();
        let mut freed = 0usize;
        for (_, key) in used {
            if textures.len() <= TEXTURE_LIMIT && freed >= bytes_to_free {
                break;
            }
            if let Some((texture, _)) = textures.remove(&key) {
                if !previews.contains(&Some(texture.id())) {
                    freed = freed.saturating_add(texture.byte_size());
                }
            }
        }
        freed
    }

    pub(super) fn clear_thumbnails(&mut self) {
        if let Some(worker) = &self.thumbnails.worker {
            worker.limit.store(0, std::sync::atomic::Ordering::Relaxed);
        }
        self.thumbnails = Thumbnails::default();
    }

    fn retain_current_thumbnails(&mut self) {
        let current: HashSet<_> = self
            .items
            .iter()
            .flat_map(|item| {
                [
                    item.key.as_deref(),
                    item.fallback(),
                    item.strip_cover.as_ref().map(|(_, key)| key.as_str()),
                ]
            })
            .flatten()
            .collect();
        self.thumbnails
            .textures
            .retain(|key, _| current.contains(key.as_str()));
        self.thumbnails
            .failed
            .retain(|key| current.contains(key.as_str()));
        self.thumbnails
            .required_bytes
            .retain(|key, _| current.contains(key.as_str()));
    }

    pub(super) fn refresh_collection_covers(&mut self) {
        self.cover_generation = self.cover_generation.wrapping_add(1);
        for item in &mut self.items {
            if let Some(cover @ Cover::Collection(_)) = &item.cover {
                item.key = cover.key(self.cover_generation);
                if let Some(dialog) = &mut self.dialog
                    && dialog.rename
                    && dialog.folder == item.entry.folder
                {
                    dialog.preview = None;
                }
            }
        }
        self.retain_current_thumbnails();
    }

    fn share_saved_covers(&mut self) {
        let saved: HashMap<_, _> = self
            .items
            .iter()
            .filter_map(|item| Some((item.entry.folder.clone(), item.fallback()?.to_owned())))
            .collect();
        for item in &mut self.items {
            if item.entry.thumbnail.is_none() && !matches!(item.cover, Some(Cover::Collection(_))) {
                item.entry.thumbnail = saved.get(&item.entry.folder).cloned();
            }
        }
    }

    fn prefer_bookmarks_if_recent_empty(&mut self) {
        if self.tab == Kind::Recent
            && !self
                .items
                .iter()
                .any(|item| item.entry.kind == Kind::Recent)
        {
            self.tab = Kind::Bookmark;
        }
    }
    pub(super) fn modal(&self) -> bool {
        self.open || self.clear_prompt || self.dialog.is_some() || self.opening_preview_active()
    }
}

pub(super) struct BookmarkDialog {
    folder: PathBuf,
    image: PathBuf,
    name: String,
    preview: Option<egui::TextureHandle>,
    rename: bool,
    replaces: bool,
    focus: bool,
    error: String,
}

#[derive(Default)]
struct Thumbnails {
    worker: Option<Worker>,
    textures: HashMap<String, (egui::TextureHandle, u64)>,
    requested: HashSet<String>,
    failed: HashSet<String>,
    required_bytes: HashMap<String, usize>,
}

struct Job {
    shown: String,
    source: Option<(Cover, String)>,
    fallback: Option<String>,
    owner: (Kind, PathBuf),
    folder_cover: bool,
    strip_page: Option<PathBuf>,
}

struct Done {
    shown: String,
    collection: bool,
    owner: (Kind, PathBuf),
    result: Result<Thumbnail, String>,
}

struct Thumbnail {
    pixels: egui::ColorImage,
    written: Option<String>,
    fallback: Option<String>,
}

struct Worker {
    jobs: mpsc::Sender<Job>,
    done: mpsc::Receiver<Done>,
    pending: usize,
    limit: std::sync::Arc<std::sync::atomic::AtomicU64>,
}

impl Worker {
    fn start(dir: PathBuf, ctx: egui::Context, cache_limit: u64) -> Option<Self> {
        let limit = std::sync::Arc::new(std::sync::atomic::AtomicU64::new(cache_limit));
        let worker_limit = limit.clone();
        let (jobs, inbox) = mpsc::channel::<Job>();
        let (outbox, done) = mpsc::channel();
        std::thread::Builder::new()
            .name("thumbnails".into())
            .spawn(move || {
                crate::platform::worker_priority::background();
                for job in inbox {
                    let collection = matches!(job.source, Some((Cover::Collection(_), _)));
                    let result = make_thumbnail(&dir, &job, &worker_limit);
                    let done = Done {
                        shown: job.shown,
                        collection,
                        owner: job.owner,
                        result,
                    };
                    if outbox.send(done).is_err() {
                        break;
                    }
                    ctx.request_repaint();
                }
            })
            .ok()?;
        Some(Self {
            jobs,
            done,
            pending: 0,
            limit,
        })
    }
}

fn make_thumbnail(
    dir: &Path,
    job: &Job,
    limit: &std::sync::atomic::AtomicU64,
) -> Result<Thumbnail, String> {
    use std::sync::atomic::Ordering;
    let memory_only = |pixels| Thumbnail {
        pixels,
        written: None,
        fallback: None,
    };
    if let Some((Cover::Collection(id), _)) = &job.source {
        #[cfg(any(target_os = "ios", target_os = "android"))]
        let pixels = crate::platform::mobile::collection_cover(id, library::THUMBNAIL_EDGE);
        #[cfg(not(any(target_os = "ios", target_os = "android")))]
        let pixels = {
            let _ = id;
            None
        };
        return pixels.map(memory_only).ok_or_else(|| "No thumbnail".into());
    }
    if limit.load(Ordering::Relaxed) == 0 {
        return match &job.source {
            Some((Cover::Image(image), _)) => library::decode_thumbnail(image).map(memory_only),
            _ => Err("No thumbnail".into()),
        };
    }
    let mut error = String::from("No thumbnail");
    if let Some((Cover::Image(image), key)) = &job.source {
        match library::load_thumbnail(dir, key)
            .map(|pixels| {
                (
                    pixels,
                    limit.load(std::sync::atomic::Ordering::Relaxed) != 0,
                )
            })
            .or_else(|_| {
                library::create_thumbnail(image, dir, key, || {
                    limit.load(std::sync::atomic::Ordering::Relaxed)
                })
            }) {
            Ok((pixels, stored)) => {
                return Ok(Thumbnail {
                    pixels,
                    written: stored.then(|| key.clone()),
                    fallback: None,
                });
            }
            Err(e) => error = e,
        }
        if job.folder_cover
            && let Some(cached) = folder_cover::cached_alternative(dir, job, image, limit)
        {
            return Ok(cached);
        }
    }
    match &job.fallback {
        Some(key) => library::load_thumbnail(dir, key).map(|pixels| Thumbnail {
            pixels,
            written: None,
            fallback: Some(key.clone()),
        }),
        None => Err(error),
    }
}

fn kind_label(kind: Kind) -> &'static str {
    match kind {
        Kind::Recent => "recent",
        Kind::Bookmark => "bookmarks",
    }
}

#[cfg(test)]
mod cache_disabled_tests {
    use super::*;
    use image::ImageEncoder;
    use std::{io::Write, time::Duration};

    #[test]
    fn disabling_cache_reaches_queued_thumbnail_jobs_without_another_request() {
        for replace in [false, true] {
            let root = tempfile::tempdir().unwrap();
            let ctx = egui::Context::default();
            let store =
                Store::in_directories(root.path().join("config"), root.path().join("state"));
            let cache = store.cache_dir();
            let directory = store.thumbnail_dir();
            let mut app = Viewer::new(
                &eframe::CreationContext::_new_kittest(ctx.clone()),
                None,
                Ok(store),
            );
            let set_enabled = |app: &mut Viewer, enabled| {
                if replace {
                    let mut settings = app.settings.clone();
                    settings.disk_cache_enabled = enabled;
                    app.replace_settings(settings);
                } else {
                    app.settings.disk_cache_enabled = enabled;
                    app.save();
                }
            };
            set_enabled(&mut app, true);
            let source = root.path().join("page.png");
            image::RgbaImage::from_pixel(2, 1, image::Rgba([220, 80, 40, 128]))
                .save(&source)
                .unwrap();
            let key = library::thumbnail_key(&source).unwrap();
            let job = || Job {
                folder_cover: false,
                strip_page: None,
                shown: key.clone(),
                source: Some((Cover::Image(source.clone()), key.clone())),
                fallback: None,
                owner: (Kind::Recent, root.path().to_owned()),
            };

            std::fs::create_dir_all(&cache).unwrap();
            let lock = std::fs::File::options()
                .read(true)
                .write(true)
                .create(true)
                .truncate(false)
                .open(cache.join("cache.lock"))
                .unwrap();
            lock.lock().unwrap();
            let worker = Worker::start(directory.clone(), ctx, 1024 * 1024).unwrap();
            for _ in 0..2 {
                worker.jobs.send(job()).unwrap();
            }
            app.library.thumbnails.worker = Some(worker);
            set_enabled(&mut app, false);
            assert_eq!(
                app.library
                    .thumbnails
                    .worker
                    .as_ref()
                    .unwrap()
                    .limit
                    .load(std::sync::atomic::Ordering::Relaxed),
                0,
            );
            drop(lock);
            let worker = app.library.thumbnails.worker.as_ref().unwrap();
            for _ in 0..2 {
                let Thumbnail {
                    pixels,
                    written: stored,
                    ..
                } = worker
                    .done
                    .recv_timeout(Duration::from_secs(10))
                    .unwrap()
                    .result
                    .unwrap();
                assert_eq!(pixels.resolution(), [2, 1]);
                assert!(stored.is_none());
            }
            assert!(!directory.exists(), "queued work wrote disabled thumbnails");

            set_enabled(&mut app, true);
            let worker = app.library.thumbnails.worker.as_ref().unwrap();
            assert_eq!(
                worker.limit.load(std::sync::atomic::Ordering::Relaxed),
                u64::from(app.settings.disk_cache_mb) * 1_048_576,
            );
            worker.jobs.send(job()).unwrap();
            let Thumbnail {
                written: stored, ..
            } = worker
                .done
                .recv_timeout(Duration::from_secs(10))
                .unwrap()
                .result
                .unwrap();
            assert_eq!(stored.as_deref(), Some(key.as_str()));
            assert!(library::thumbnail_file(&directory, &key).is_file());
        }
    }

    #[test]
    fn uncached_thumbnails_resolve_mobile_images_and_archive_pages() {
        let root = tempfile::tempdir().unwrap();
        let mut png = Vec::new();
        image::codecs::png::PngEncoder::new(&mut png)
            .write_image(&[220, 80, 40, 128], 1, 1, image::ExtendedColorType::Rgba8)
            .unwrap();
        let mut zip = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
        zip.start_file("chapter/page.png", zip::write::SimpleFileOptions::default())
            .unwrap();
        zip.write_all(&png).unwrap();
        let archive = zip.finish().unwrap().into_inner();
        let mut selection = crate::core::documents::ImportBatch::new(root.path()).unwrap();
        selection.add("page.png", png.as_slice()).unwrap();
        selection.add("book.zip", archive.as_slice()).unwrap();
        selection
            .set_source(
                &root.path().join("document-sources"),
                "12345678-thumbnails",
                "Photos",
            )
            .unwrap();
        selection.commit_source().unwrap();
        let source = selection.source().unwrap().root.clone();
        let cache = root.path().join("cache/v1/thumbnails");
        let worker = Worker::start(cache.clone(), egui::Context::default(), 0).unwrap();
        for relative in ["page.png", "book.zip/chapter/page.png"] {
            let logical = source.join(relative);
            let key = library::thumbnail_key(&logical).unwrap();
            worker
                .jobs
                .send(Job {
                    folder_cover: false,
                    strip_page: None,
                    shown: key.clone(),
                    owner: (Kind::Recent, source.clone()),
                    source: Some((Cover::Image(logical), key)),
                    fallback: None,
                })
                .unwrap();
            let done = worker.done.recv_timeout(Duration::from_secs(10)).unwrap();
            let Thumbnail {
                pixels,
                written: stored,
                ..
            } = done.result.unwrap();
            assert_eq!(pixels.resolution(), [1, 1]);
            assert_eq!(pixels.pixels()[0].a(), 128);
            assert!(stored.is_none());
        }
        assert!(!cache.exists(), "disabled cache wrote a thumbnail");
    }
}

impl Viewer {
    pub(super) fn sync_library_cache_policy(&self) {
        if let Some(worker) = &self.library.thumbnails.worker {
            worker.limit.store(
                if self.settings.disk_cache_enabled {
                    u64::from(self.settings.disk_cache_mb) * 1_048_576
                } else {
                    0
                },
                std::sync::atomic::Ordering::Relaxed,
            );
        }
    }

    pub(super) fn reload_library(&mut self) {
        let Some(store) = &self.store else {
            return;
        };
        match store.library() {
            Ok(entries) => {
                self.library.items = entries.into_iter().map(Item::new).collect();
                #[cfg(target_os = "ios")]
                if let Some(folder) = crate::platform::mobile::pinned_bookmark() {
                    self.library.pin_bookmark(folder);
                }
                if crate::app::is_mobile() {
                    self.library.share_saved_covers();
                    self.reuse_strip_cover();
                }
            }
            Err(error) => self.last_error = error,
        }
        self.library.refresh_collection_covers();
        self.library.prefer_bookmarks_if_recent_empty();
        self.prefill.dirty = true;
    }

    pub(super) fn remember_page(&mut self) {
        if !self.settings.remember_recent || self.library.remember.is_some() {
            return;
        }
        #[cfg(any(target_os = "ios", target_os = "android"))]
        if self
            .mobile_selection
            .as_ref()
            .and_then(|selection| selection.source())
            .is_none()
        {
            return;
        }
        if let (Some(store), Some(image)) = (&self.store, self.files.get(self.focus_index))
            && let Err(error) = store.remember_page(&self.page_location(image))
        {
            self.last_error = error;
        }
    }

    pub(super) fn library_window(&mut self, ctx: &egui::Context) {
        self.library.waiting_for_thumbnail_budget = false;
        if self.library_opening_preview_window(ctx) {
            return;
        }
        if !self.library.open {
            return;
        }
        if ctx.input(|input| input.events.contains(&egui::Event::WindowFocused(true))) {
            let tab = self.library.tab;
            self.reload_library();
            self.library.tab = tab;
        }
        let mut close = false;
        let mut action = None;
        let mut opened = None;
        let mut removed = None;
        let mut renamed = None;
        let mut visible = Vec::new();
        let mut tab = self.library.tab;
        let compact = overlay::compact(ctx);
        let library = &self.library;
        let modal = overlay::show(ctx, "library", self.fullscreen, |ui| {
            let side_by_side = ui.available_width() >= 2. * MIN_COLUMN_WIDTH + forms::GAP;
            crate::ui::direction::window_row(ui, |ui| {
                ui.heading(tr("open"));
                if compact {
                    ui.with_layout(crate::ui::direction::trailing(), |ui| {
                        close = forms::icon(ui, "library-close", "back-to-viewer").clicked();
                    });
                }
            });
            crate::ui::direction::horizontal(ui, |ui| {
                let width = ((ui.available_width() - forms::GAP) / 2.).max(1.);
                let first_open = library.only_starter_bookmarks();
                for (id, icon, label) in [
                    ("open-image", "library-open", "open-image"),
                    ("folder", "library-folder", "open-folder"),
                ] {
                    if picker_button(
                        ui,
                        width,
                        icon,
                        label,
                        &self.shortcut_text(id),
                        first_open && id == "open-image",
                    )
                    .clicked()
                    {
                        action = Some(id);
                    }
                }
            });
            if !side_by_side {
                crate::ui::direction::horizontal(ui, |ui| {
                    let width = (ui.available_width() - forms::GAP) / 2.;
                    for kind in Kind::ALL {
                        let response = ui.push_id(("library-tab", kind.code()), |ui| {
                            ui.visuals_mut().selection.bg_fill = SURFACE;
                            ui.visuals_mut().widgets.inactive.weak_bg_fill = SURFACE;
                            let selected = tab == kind;
                            ui.add_sized(
                                [width, forms::height()],
                                egui::Button::new(
                                    RichText::new(tr(kind_label(kind))).color(if selected {
                                        INK
                                    } else {
                                        MUTED
                                    }),
                                )
                                .selected(selected)
                                .truncate(),
                            )
                        });
                        let rect = response.inner.rect;
                        if tab == kind {
                            let center = rect.center().x;
                            let half = (rect.width() * 0.2).min(22.);
                            ui.painter().hline(
                                center - half..=center + half,
                                rect.bottom() - 4.,
                                egui::Stroke::new(2., ACCENT),
                            );
                        }
                        if response.inner.has_focus() {
                            focus_ring(ui.painter(), rect);
                        }
                        if response.inner.clicked() {
                            tab = kind;
                        }
                    }
                });
            }
            ui.add_space(4.);
            if !self.last_error.is_empty() {
                ui.add(
                    egui::Label::new(RichText::new(&self.last_error).small().color(WARNING))
                        .truncate(),
                )
                .hover_text(&self.last_error);
            }
            let mut list = |ui: &mut egui::Ui, kind: Kind| {
                let rows = entry_list(ui, library, kind);
                visible.extend(rows.visible);
                opened = opened.or(rows.opened);
                removed = removed.or(rows.removed);
                renamed = renamed.or(rows.renamed);
            };
            let height = ui.available_height().max(1.);
            if side_by_side {
                let width = (ui.available_width() - forms::GAP) / 2.;
                let layout = if crate::i18n::is_rtl() {
                    egui::Layout::right_to_left(egui::Align::Min)
                } else {
                    egui::Layout::left_to_right(egui::Align::Min)
                };
                ui.allocate_ui_with_layout(
                    egui::vec2(ui.available_width(), height),
                    layout,
                    |ui| {
                        for kind in Kind::ALL {
                            ui.allocate_ui_with_layout(
                                egui::vec2(width, height),
                                crate::ui::direction::vertical(),
                                |ui| {
                                    ui.set_min_size(egui::vec2(width, height));
                                    ui.set_max_width(width);
                                    ui.add(
                                        egui::Label::new(
                                            RichText::new(tr(kind_label(kind))).strong().color(INK),
                                        )
                                        .truncate(),
                                    );
                                    list(ui, kind);
                                },
                            );
                        }
                    },
                );
            } else {
                list(ui, tab);
            }
        });
        self.library.tab = tab;
        if close || modal.should_close() {
            self.library.open = false;
        }
        self.request_thumbnails(ctx, &visible);
        if let Some(index) = renamed {
            self.open_rename_dialog(index);
        }
        if let Some(index) = opened {
            let entry = &self.library.items[index].entry;
            if self
                .store
                .as_ref()
                .is_some_and(|store| store.library_source_missing(&entry.folder))
                && entry
                    .image
                    .as_deref()
                    .is_none_or(|path| !library::page_exists(path))
            {
                self.reload_library();
                self.release_held_input();
                return;
            }
            #[cfg(all(target_os = "macos", not(test)))]
            let target = Some(entry.image.clone().unwrap_or_else(|| entry.folder.clone()));
            #[cfg(not(all(target_os = "macos", not(test))))]
            let target = entry
                .image
                .clone()
                .filter(|image| library::page_exists(image))
                .or_else(|| library::first_image(&entry.folder));
            #[cfg(any(target_os = "ios", target_os = "android", test))]
            let target = target.or_else(|| {
                crate::core::photo_library::title(&entry.folder).map(|_| entry.folder.clone())
            });
            #[cfg(target_os = "ios")]
            let target = target.or_else(|| {
                crate::core::documents::source_identity(&entry.folder)
                    .map(|_| entry.image.clone().unwrap_or_else(|| entry.folder.clone()))
            });
            if let Some(target) = target {
                #[cfg(any(target_os = "ios", test))]
                let preview = {
                    #[cfg(target_os = "ios")]
                    let status = Some(crate::platform::mobile::photo_status());
                    #[cfg(all(test, not(target_os = "ios")))]
                    let status = self.library.preview_test_status;
                    status.and_then(|status| self.library_preview_for_open(index, &target, status))
                };
                let accepted = self.open_from_user(target);
                #[cfg(any(target_os = "ios", test))]
                if accepted && self.library.open && self.ios_access.dialog.is_none() {
                    self.start_library_preview(preview, ctx);
                }
                if accepted && !crate::app::is_mobile() {
                    self.library.open = false;
                }
            } else {
                self.library.items[index].entry.available = false;
                self.last_error = tr("folder-unavailable").into();
            }
        }
        if let Some(index) = removed {
            self.remove_library_entry(index);
            self.library.prefer_bookmarks_if_recent_empty();
        }
        if let Some(action) = action {
            self.run(action, ctx);
        }
        self.release_held_input();
    }

    pub(super) fn clear_recent_window(&mut self, ctx: &egui::Context) {
        if !self.library.clear_prompt {
            return;
        }
        if let Some(accept) = confirmation::show(
            ctx,
            "clear-recent-confirmation",
            "clear-recent-items-confirm",
            Some("remove-the-recent-list-on-this-device-confirm"),
            "clear-list",
        ) {
            self.library.clear_prompt = false;
            if accept {
                self.clear_recent();
            }
        }
    }

    fn clear_recent(&mut self) {
        let Some(store) = &self.store else {
            return;
        };
        match store.clear_recent() {
            Ok(()) => {
                self.library
                    .items
                    .retain(|item| item.entry.kind != Kind::Recent);
                self.library.remember = None;
                self.library.prefer_bookmarks_if_recent_empty();
            }
            Err(error) => self.last_error = error,
        }
    }

    fn remove_library_entry(&mut self, index: usize) {
        let (kind, folder) = {
            let entry = &self.library.items[index].entry;
            (entry.kind, entry.folder.clone())
        };
        let Some(store) = &self.store else {
            self.library.items.remove(index);
            return;
        };
        match store.remove_entry(kind, &folder) {
            Ok(()) => {
                self.library.items.remove(index);
                if kind == Kind::Recent && self.library.remember.as_ref() == Some(&folder) {
                    self.library.remember = None;
                }
            }
            Err(error) => self.last_error = error,
        }
    }

    fn request_thumbnails(&mut self, ctx: &egui::Context, visible: &[usize]) {
        if self.cache_budget() == 0 {
            return;
        }
        let mut jobs = Vec::new();
        let thumbnails = &mut self.library.thumbnails;
        let mut visible_keys = HashSet::new();
        for &index in visible {
            let item = &self.library.items[index];
            let Some(shown) = item.shown() else {
                continue;
            };
            if !visible_keys.insert(shown.to_owned()) {
                continue;
            }
            if let Some((_, key)) = &item.strip_cover
                && let Some((_, used)) = thumbnails.textures.get_mut(key)
            {
                *used = self.frame;
                visible_keys.insert(key.clone());
            }
            if let Some((_, used)) = thumbnails.textures.get_mut(shown) {
                *used = self.frame;
                continue;
            }
            if let Some(fallback) = item.fallback()
                && let Some((_, used)) = thumbnails.textures.get_mut(fallback)
            {
                *used = self.frame;
                visible_keys.insert(fallback.to_owned());
            }
            if thumbnails.requested.contains(shown) || thumbnails.failed.contains(shown) {
                continue;
            }
            if let Some(job) = item.job() {
                jobs.push(job);
            }
        }
        if jobs.is_empty() {
            return;
        }
        let mut reserved = thumbnails
            .requested
            .iter()
            .map(|key| {
                thumbnails
                    .required_bytes
                    .get(key)
                    .copied()
                    .unwrap_or(THUMBNAIL_RESERVATION)
            })
            .fold(0usize, usize::saturating_add);
        for mut job in jobs {
            let needed = self
                .library
                .thumbnails
                .required_bytes
                .get(&job.shown)
                .copied()
                .unwrap_or(THUMBNAIL_RESERVATION);
            let total = reserved.saturating_add(needed);
            let excess = self
                .cache_bytes()
                .saturating_add(total)
                .saturating_sub(self.cache_budget());
            if excess > 0 {
                self.library
                    .trim_thumbnails_except(excess, Some(&visible_keys));
            }
            if self.cache_bytes().saturating_add(total) > self.cache_budget() {
                self.trim_cache_for_library(total);
            }
            if self.cache_bytes().saturating_add(total) > self.cache_budget() {
                self.library.waiting_for_thumbnail_budget = true;
                continue;
            }
            reserved = total;
            self.use_extracted_page(&mut job);
            self.queue_thumbnail(ctx, job);
        }
        self.library.trim_thumbnails(0);
    }

    fn use_extracted_page(&self, job: &mut Job) {
        if let Some((Cover::Image(image), _)) = &mut job.source
            && let Some(file) = self.extracted_page(image)
        {
            *image = file;
        }
    }

    fn queue_thumbnail(&mut self, ctx: &egui::Context, job: Job) {
        let thumbnails = &mut self.library.thumbnails;
        if thumbnails.worker.is_none() {
            let Some(store) = &self.store else {
                return;
            };
            thumbnails.worker = Worker::start(
                store.thumbnail_dir(),
                ctx.clone(),
                u64::from(self.settings.disk_cache_mb) * 1_048_576,
            );
        }
        let Some(worker) = &mut thumbnails.worker else {
            return;
        };
        worker.limit.store(
            if self.settings.disk_cache_enabled {
                u64::from(self.settings.disk_cache_mb) * 1_048_576
            } else {
                0
            },
            std::sync::atomic::Ordering::Relaxed,
        );
        let shown = job.shown.clone();
        if worker.jobs.send(job).is_ok() {
            worker.pending += 1;
            thumbnails.requested.insert(shown);
        }
    }

    pub(super) fn poll_library_thumbnails(&mut self, ctx: &egui::Context) {
        #[cfg(any(target_os = "ios", target_os = "android"))]
        {
            #[cfg(target_os = "ios")]
            let revision = crate::platform::mobile::access_revision();
            #[cfg(target_os = "android")]
            let revision = crate::platform::android_media::collection_revision();
            if self.library.cover_revision != revision {
                self.library.cover_revision = revision;
                self.library.refresh_collection_covers();
            }
        }
        if self.cache_budget() == 0 {
            self.library.clear_thumbnails();
            return;
        }
        let Some(worker) = &mut self.library.thumbnails.worker else {
            return;
        };
        let mut finished = Vec::new();
        while let Ok(done) = worker.done.try_recv() {
            worker.pending = worker.pending.saturating_sub(1);
            finished.push(done);
        }
        let idle = worker.pending == 0;
        let received = !finished.is_empty();
        for done in finished {
            let available = self.cache_budget().saturating_sub(self.cache_bytes());
            let thumbnails = &mut self.library.thumbnails;
            thumbnails.requested.remove(&done.shown);
            if done.collection
                && !self
                    .library
                    .items
                    .iter()
                    .any(|item| item.shown() == Some(&done.shown))
            {
                continue;
            }
            let Thumbnail {
                pixels,
                written,
                fallback,
            } = match done.result {
                Ok(result) => result,
                Err(_) => {
                    thumbnails.failed.insert(done.shown);
                    continue;
                }
            };
            let shown = fallback.as_ref().unwrap_or(&done.shown).clone();
            let needed = pixels.pixels().len().saturating_mul(4);
            let displayed = if thumbnails.textures.contains_key(&shown) {
                thumbnails.required_bytes.remove(&done.shown);
                true
            } else if needed <= available {
                let texture = ctx.load_texture(
                    format!("library-thumbnail-{shown}"),
                    pixels,
                    egui::TextureOptions::LINEAR,
                );
                thumbnails.required_bytes.remove(&done.shown);
                thumbnails.textures.insert(shown, (texture, self.frame));
                true
            } else {
                thumbnails.required_bytes.insert(done.shown.clone(), needed);
                false
            };
            if fallback.is_some() && displayed {
                thumbnails.failed.insert(done.shown);
            } else if fallback.is_none() {
                thumbnails.failed.remove(&done.shown);
            }
            let Some(key) = written else {
                continue;
            };
            let (kind, folder) = done.owner;
            for &owner in if crate::app::is_mobile() {
                &Kind::ALL[..]
            } else {
                std::slice::from_ref(&kind)
            } {
                let item = self
                    .library
                    .items
                    .iter_mut()
                    .find(|item| item.entry.kind == owner && item.entry.folder == folder);
                if let Some(item) = item {
                    if fallback.is_some() && displayed {
                        item.strip_cover = None;
                    }
                    if item.entry.thumbnail.as_deref() == Some(key.as_str()) {
                        continue;
                    }
                    item.entry.thumbnail = Some(key.clone());
                }
                if let Some(store) = &self.store
                    && let Err(error) = store.set_thumbnail(owner, &folder, &key)
                {
                    self.last_error = error;
                }
            }
        }
        if idle && !self.library.open && self.library.dialog.is_none() {
            self.library.thumbnails.worker = None;
            self.library.thumbnails.requested.clear();
            self.library.thumbnails.failed.clear();
        }
        if received {
            self.library.trim_thumbnails(0);
            self.trim_cache(0);
        }
    }

    pub(super) fn open_bookmark_dialog(&mut self) {
        #[cfg(any(target_os = "ios", target_os = "android"))]
        if self
            .mobile_selection
            .as_ref()
            .and_then(|selection| selection.source())
            .is_none()
        {
            self.last_error = "This provider did not grant lasting access. Select the source again to bookmark it.".into();
            return;
        }
        let Some(file) = self.files.get(self.focus_index).cloned() else {
            return;
        };
        let image = self.page_location(&file);
        let Some((folder, _)) = library::container(&image) else {
            return;
        };
        let Some(store) = &self.store else {
            self.last_error = "App state is unavailable; cannot save bookmarks.".into();
            return;
        };
        let existing = match store.bookmark_title(&folder) {
            Ok(title) => title,
            Err(error) => {
                self.last_error = error;
                return;
            }
        };
        self.library.dialog = Some(BookmarkDialog {
            name: existing
                .clone()
                .unwrap_or_else(|| library::folder_name(&folder)),
            preview: self.pictures.get(&file).map(|p| p.handle.clone()),
            folder,
            image,
            rename: false,
            replaces: existing.is_some(),
            focus: true,
            error: String::new(),
        });
        self.menu_open = false;
        self.zoom_input = None;
        self.release_held_input();
        self.canvas_drag = None;
    }

    fn open_rename_dialog(&mut self, index: usize) {
        let item = &self.library.items[index];
        self.library.dialog = Some(BookmarkDialog {
            folder: item.entry.folder.clone(),
            image: item.entry.image.clone().unwrap_or_default(),
            name: item.entry.title(),
            preview: self.library.thumbnail(item).cloned(),
            rename: true,
            replaces: false,
            focus: true,
            error: String::new(),
        });
    }

    pub(super) fn bookmark_window(&mut self, ctx: &egui::Context) {
        let Some(mut dialog) = self.library.dialog.take() else {
            return;
        };
        if dialog.preview.is_none() && !dialog.rename {
            let file = self.extracted_page(&dialog.image);
            dialog.preview = self
                .pictures
                .get(file.as_ref().unwrap_or(&dialog.image))
                .map(|p| p.handle.clone());
        }
        let mut submit = ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, Key::Enter));
        let mut cancel = false;
        let screen = ctx.viewport_rect();
        let width = (screen.width() - 48.).clamp(200., 360.);
        let preview_height = (screen.height() * 0.35).clamp(80., 200.);
        let modal = egui::Modal::new(egui::Id::unique("bookmark-dialog"))
            .frame(
                egui::Frame::NONE
                    .fill(overlay::background())
                    .corner_radius(12)
                    .inner_margin(20),
            )
            .backdrop_color(Color32::from_black_alpha(96))
            .show(ctx, |ui| {
                forms::style(ui);
                ui.set_width(width - 40.);
                ui.with_layout(crate::ui::direction::vertical(), |ui| {
                    ui.heading(tr(if dialog.rename {
                        "rename-bookmark"
                    } else {
                        "add-bookmark"
                    }));
                    let (_, rect) =
                        ui.allocate_space(egui::vec2(ui.available_width(), preview_height));
                    paint_thumbnail(ui, rect, dialog.preview.as_ref(), true);
                    let path = dialog.folder.display().to_string();
                    ui.add(egui::Label::new(RichText::new(&path).small().color(MUTED)).truncate())
                        .hover_text(&path);
                    if dialog.replaces {
                        ui.label(
                            RichText::new(tr("this-folder-is-already-bookmarked"))
                                .small()
                                .color(WARNING),
                        );
                    }
                    let response = ui.add_sized(
                        [ui.available_width(), forms::height()],
                        forms::text_edit(&mut dialog.name)
                            .id(egui::Id::unique(NAME_FIELD))
                            .hint_text(library::folder_name(&dialog.folder))
                            .char_limit(120),
                    );
                    if dialog.focus {
                        response.request_focus();
                        if let Some(mut state) = egui::TextEdit::load_state(ui.ctx(), response.id) {
                            state
                                .cursor
                                .set_char_range(Some(egui::text::CCursorRange::two(
                                    egui::text::CCursor::new(0),
                                    egui::text::CCursor::new(dialog.name.chars().count()),
                                )));
                            state.store(ui.ctx(), response.id);
                        }
                        dialog.focus = false;
                    }
                    if !dialog.error.is_empty() {
                        ui.label(
                            RichText::new(&dialog.error)
                                .small()
                                .color(Color32::LIGHT_RED),
                        );
                    }
                    crate::ui::direction::horizontal(ui, |ui| {
                        ui.with_layout(crate::ui::direction::trailing(), |ui| {
                            submit |= ui
                                .push_id("bookmark-ok", |ui| forms::button(ui, tr("ok")))
                                .inner
                                .clicked();
                            cancel = ui
                                .push_id("bookmark-cancel", |ui| forms::button(ui, tr("cancel")))
                                .inner
                                .clicked();
                        });
                    });
                });
            });
        self.release_held_input();
        if cancel || modal.should_close() {
            ctx.memory_mut(|memory| memory.surrender_focus(egui::Id::unique(NAME_FIELD)));
            return;
        }
        if submit {
            self.save_bookmark(ctx, dialog);
        } else {
            self.library.dialog = Some(dialog);
        }
    }

    fn save_bookmark(&mut self, ctx: &egui::Context, mut dialog: BookmarkDialog) {
        let Some(store) = &self.store else {
            return;
        };
        let saved = if dialog.rename {
            store
                .rename_bookmark(&dialog.folder, &dialog.name)
                .map(|()| None)
        } else {
            store.add_bookmark(&dialog.image, &dialog.name).map(Some)
        };
        let image = match saved {
            Ok(image) => image,
            Err(error) => {
                dialog.error = error;
                self.library.dialog = Some(dialog);
                return;
            }
        };
        ctx.memory_mut(|memory| memory.surrender_focus(egui::Id::unique(NAME_FIELD)));
        if let Some(image) = image {
            if let Some((folder, _)) = library::container(&image)
                && let Some(cover @ Cover::Image(_)) = Cover::for_entry(&folder, Some(&image))
                && let Some(key) = cover.key(0)
            {
                let mut job = Job {
                    folder_cover: crate::app::is_mobile(),
                    strip_page: None,
                    shown: key.clone(),
                    source: Some((cover, key)),
                    fallback: None,
                    owner: (Kind::Bookmark, folder),
                };
                self.use_extracted_page(&mut job);
                self.queue_thumbnail(ctx, job);
            }
            let title = library::clean_name(&dialog.name)
                .unwrap_or_else(|| library::folder_name(&dialog.folder));
            self.show_toast(ctx, crate::i18n::value_label("bookmark-added", &title));
        }
        if self.library.open {
            self.reload_library();
        }
    }
}

#[derive(Default)]
struct ListResponse {
    visible: Vec<usize>,
    opened: Option<usize>,
    removed: Option<usize>,
    renamed: Option<usize>,
}

fn entry_list(ui: &mut egui::Ui, library: &Library, kind: Kind) -> ListResponse {
    let mut response = ListResponse::default();
    egui::ScrollArea::vertical()
        .id_salt(("library-scroll", kind.code()))
        .max_height(ui.available_height().max(1.))
        .auto_shrink([false, false])
        .scroll_source(scroll_source(crate::app::is_mobile()))
        .show(ui, |ui| {
            let mut empty = true;
            for (index, item) in library.items.iter().enumerate() {
                if item.entry.kind != kind {
                    continue;
                }
                empty = false;
                let texture = library.thumbnail(item);
                let row = entry_row(ui, item, texture);
                if row.visible {
                    response.visible.push(index);
                }
                if row.open {
                    response.opened = Some(index);
                }
                if row.remove {
                    response.removed = Some(index);
                }
                if row.rename {
                    response.renamed = Some(index);
                }
            }
            if empty {
                ui.add_space(12.);
                ui.add(
                    egui::Label::new(
                        RichText::new(tr(match kind {
                            Kind::Recent => "recently-opened-items-will-appear-here",
                            Kind::Bookmark => "bookmarked-folders-will-appear-here",
                        }))
                        .color(MUTED),
                    )
                    .wrap(),
                );
            }
        });
    response
}

fn picker_button(
    ui: &mut egui::Ui,
    width: f32,
    icon: &str,
    label: &str,
    keys: &str,
    primary: bool,
) -> egui::Response {
    let height = (ui.text_style_height(&egui::TextStyle::Button) * 2. + 16.).max(52.);
    let (_, rect) = ui.allocate_space(egui::vec2(width, height));
    let response = ui.interact(
        rect,
        egui::Id::unique(("titlebar", icon)),
        egui::Sense::click(),
    );
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, tr(label)));
    let visuals = ui.style().interact(&response);
    let ink = if primary { ON_ACCENT } else { INK };
    let painter = ui.painter().with_clip_rect(ui.clip_rect().intersect(rect));
    painter.rect(
        rect,
        6.,
        if primary && response.hovered() {
            ACCENT.lerp_to_gamma(INK, 0.15)
        } else if primary {
            ACCENT
        } else {
            visuals.weak_bg_fill
        },
        visuals.bg_stroke,
        egui::StrokeKind::Inside,
    );
    if response.has_focus() {
        focus_ring(&painter, rect);
    }
    let mut job = egui::text::LayoutJob::simple(
        tr(label).to_owned(),
        egui::TextStyle::Button.resolve(ui.style()),
        ink,
        (width - 44.).max(1.),
    );
    job.wrap.max_rows = 2;
    let text = painter.layout_job(job);
    let group_left = rect.center().x - (text.size().x + 28.) / 2.;
    let icon_rect = Rect::from_center_size(
        egui::pos2(group_left + 10., rect.center().y),
        Vec2::splat(20.),
    );
    let text_rect = Rect::from_min_size(
        egui::pos2(group_left + 28., rect.center().y - text.size().y / 2.),
        text.size(),
    );
    let mirror = |inner| crate::ui::direction::mirror(inner, rect);
    chrome_icons::paint(&painter, mirror(icon_rect).center(), icon, ink, false);
    painter.galley(mirror(text_rect).min, text, ink);
    chrome_icons::tooltip(response, label, keys)
}

struct RowResponse {
    visible: bool,
    open: bool,
    remove: bool,
    rename: bool,
}

fn entry_row(ui: &mut egui::Ui, item: &Item, texture: Option<&egui::TextureHandle>) -> RowResponse {
    let (_, rect) = ui.allocate_space(egui::vec2(ui.available_width(), ROW_HEIGHT));
    let entry = &item.entry;
    let bookmark = entry.kind == Kind::Bookmark;
    let prefix = if bookmark { "bookmark" } else { "recent" };
    let remove_rect = Rect::from_center_size(
        egui::pos2(rect.right() - 22., rect.center().y),
        Vec2::splat(TOUCH_TARGET),
    );
    let rename_rect = if item.can_remove {
        remove_rect.translate(egui::vec2(-TOUCH_TARGET, 0.))
    } else {
        remove_rect
    };
    let mut open_rect = rect;
    if item.can_rename {
        open_rect.max.x = rename_rect.left() - 4.;
    } else if item.can_remove {
        open_rect.max.x = remove_rect.left() - 4.;
    }
    let thumbnail_rect = Rect::from_min_size(
        open_rect.min + egui::vec2(6., (ROW_HEIGHT - THUMBNAIL_SIZE) / 2.),
        Vec2::splat(THUMBNAIL_SIZE),
    );
    let mirror = |inner| crate::ui::direction::mirror(inner, rect);
    let (remove_rect, rename_rect, open_rect, thumbnail_rect) = (
        mirror(remove_rect),
        mirror(rename_rect),
        mirror(open_rect),
        mirror(thumbnail_rect),
    );
    let path = entry.folder.display().to_string();
    #[cfg(any(target_os = "ios", target_os = "android", test))]
    let path = crate::core::photo_library::title(&entry.folder).unwrap_or(path);
    let title = entry.title();
    let open = ui.interact(
        open_rect,
        egui::Id::unique((format!("{prefix}-folder"), &entry.folder)),
        egui::Sense::click(),
    );
    open.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, &title));
    let remove_label = tr(if bookmark {
        "remove-from-bookmarks"
    } else {
        "remove-from-recent"
    });
    let remove = item.can_remove.then(|| {
        let remove = ui.interact(
            remove_rect,
            egui::Id::unique((format!("{prefix}-remove"), &entry.folder)),
            egui::Sense::click(),
        );
        remove.widget_info(|| {
            egui::WidgetInfo::labeled(egui::Role::Button, true, format!("{remove_label}: {title}"))
        });
        remove
    });
    let rename = item.can_rename.then(|| {
        let rename = ui.interact(
            rename_rect,
            egui::Id::unique(("bookmark-rename", &entry.folder)),
            egui::Sense::click(),
        );
        rename.widget_info(|| {
            egui::WidgetInfo::labeled(
                egui::Role::Button,
                true,
                format!("{}: {title}", tr("rename-bookmark")),
            )
        });
        rename
    });
    let visible = ui.is_rect_visible(rect);
    if visible {
        highlight(ui, open_rect, &open);
        if let Some(remove) = &remove {
            highlight(ui, remove_rect, remove);
            chrome_icons::paint(ui.painter(), remove_rect.center(), "trash", MUTED, false);
        }
        if let Some(rename) = &rename {
            highlight(ui, rename_rect, rename);
            chrome_icons::paint(ui.painter(), rename_rect.center(), "rename", MUTED, false);
        }
        paint_thumbnail(ui, thumbnail_rect, texture, entry.available);
        let text_left = if crate::i18n::is_rtl() {
            open_rect.left() + 10.
        } else {
            thumbnail_rect.right() + 10.
        };
        let width = (open_rect.width() - THUMBNAIL_SIZE - 26.).max(1.);
        single_line(
            ui,
            &title,
            egui::pos2(text_left, open_rect.top() + 12.),
            width,
            16.,
            if entry.available { INK } else { MUTED },
        );
        let detail = if entry.available {
            path.clone()
        } else {
            format!("{} · {path}", tr("folder-unavailable"))
        };
        single_line(
            ui,
            &detail,
            egui::pos2(text_left, open_rect.top() + 38.),
            width,
            12.,
            if entry.available { MUTED } else { WARNING },
        );
        ui.painter().hline(
            rect.x_range(),
            rect.bottom(),
            egui::Stroke::new(1_f32, Color32::from_white_alpha(18)),
        );
    }
    RowResponse {
        visible,
        open: open.hover_text(path).clicked(),
        remove: remove.is_some_and(|remove| remove.hover_text(remove_label).clicked()),
        rename: rename.is_some_and(|rename| rename.hover_text(tr("rename-bookmark")).clicked()),
    }
}

fn paint_thumbnail(
    ui: &egui::Ui,
    rect: Rect,
    texture: Option<&egui::TextureHandle>,
    available: bool,
) {
    let painter = ui.painter();
    let Some(texture) = texture else {
        chrome_icons::paint(painter, rect.center(), "folder", MUTED, false);
        return;
    };
    let size = texture.resolution_vec2();
    if size.x <= 0. || size.y <= 0. {
        return;
    }
    let scale = (rect.width() / size.x).min(rect.height() / size.y);
    let tint = if available {
        Color32::WHITE
    } else {
        Color32::from_white_alpha(90)
    };
    painter.image(
        texture.id(),
        Rect::from_center_size(rect.center(), size * scale),
        uv(),
        tint,
    );
}

fn single_line(
    ui: &egui::Ui,
    text: &str,
    position: egui::Pos2,
    width: f32,
    size: f32,
    color: Color32,
) {
    let mut job = egui::text::LayoutJob::simple(
        text.to_owned(),
        FontId::proportional(size),
        color,
        width.max(1.),
    );
    job.wrap.max_rows = 1;
    let galley = ui.painter().layout_job(job);
    let x = if crate::i18n::is_rtl() {
        position.x + width - galley.size().x
    } else {
        position.x
    };
    ui.painter()
        .galley(egui::pos2(x, position.y), galley, color);
}

fn highlight(ui: &egui::Ui, rect: Rect, response: &egui::Response) {
    if response.hovered() || response.has_focus() {
        ui.painter()
            .rect_filled(rect, 6., Color32::from_white_alpha(22));
    }
    if response.has_focus() {
        focus_ring(ui.painter(), rect);
    }
}
