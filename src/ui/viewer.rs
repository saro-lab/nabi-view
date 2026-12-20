mod actions;
mod ai_workflow;
#[cfg(any(target_os = "android", test))]
mod android_sources;
mod animation;
mod archive;
#[cfg(test)]
mod cache_memory_tests;
mod canvas;
mod checked_files;
mod chrome;
mod chrome_icons;
mod chrome_layout;
mod confirmation;
mod convert_images;
mod details;
#[cfg(test)]
mod fit_limit_tests;
mod forms;
mod image_pipeline;
mod image_transform;
mod input;
#[cfg(any(target_os = "ios", test))]
mod ios_access;
mod library;
mod menu;
mod metadata;
mod mobile_chrome;
mod mobile_home;
#[cfg(any(target_os = "ios", target_os = "android", test))]
mod mobile_sources;
mod mobile_swipe;
mod move_files;
mod navigation;
mod output_folder;
mod overlay;
mod prefill;
mod prewarm;
#[cfg(test)]
mod prewarm_tests;
mod rename_files;
mod settings;
mod sorting;
mod toasts;
mod window_frame;

use crate::core::commands::*;
use crate::core::library::Kind;
use crate::core::media::{self, Media, MediaEvent};
use crate::core::settings::{self as limits, KeyboardShortcut, Settings};
use crate::i18n::{Language, tr};
use crate::storage::Store;
use chrome_icons::HoverText;
use chrome_layout::ThumbnailViewport;
use eframe::egui::{self, Color32, FontId, Key, Rect, RichText, Vec2};
use image_transform::ImageTransform;
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

const BAR: Color32 = Color32::from_rgb(23, 25, 28);
const SURFACE: Color32 = Color32::from_rgb(36, 40, 44);
const CONTROL_FILL: Color32 = Color32::from_rgb(48, 53, 58);
const HOVER: Color32 = Color32::from_rgb(60, 66, 72);
const INK: Color32 = Color32::from_rgb(231, 234, 236);
const MUTED: Color32 = Color32::from_rgb(166, 175, 180);
const ACCENT: Color32 = Color32::from_rgb(120, 185, 222);
const SELECTION_FILL: Color32 = Color32::from_rgb(46, 65, 77);
const CHECKED: Color32 = Color32::from_rgb(131, 188, 152);
const ON_ACCENT: Color32 = Color32::from_rgb(16, 32, 42);

fn focus_ring(painter: &egui::Painter, rect: Rect) {
    let ring = rect.shrink(1.);
    painter.rect_stroke(
        ring,
        5.,
        egui::Stroke::new(3., ON_ACCENT),
        egui::StrokeKind::Inside,
    );
    painter.rect_stroke(
        ring,
        5.,
        egui::Stroke::new(1.5, INK),
        egui::StrokeKind::Inside,
    );
}

fn selection_mark(painter: &egui::Painter, rect: Rect) {
    let x = if crate::i18n::is_rtl() {
        rect.right() - 5.
    } else {
        rect.left() + 5.
    };
    painter.vline(
        x,
        rect.center().y - 7. ..=rect.center().y + 7.,
        egui::Stroke::new(3., ACCENT),
    );
}
const WARNING: Color32 = Color32::from_rgb(244, 198, 145);
const NARROW_WIDTH: f32 = 700.;
const TOUCH_TARGET: f32 = 44.;
const ZOOM_PERCENT: std::ops::RangeInclusive<f32> = 20. ..=3000.;
const ZOOM_STEP: f32 = 1.25;
const MAX_DECODE_SIDE: u32 = 4096;
const LARGE_UPLOAD_PIXELS: usize = 4_000_000;
const HELD_PREFETCH: usize = 2;
const THUMBNAIL_DECODE_SIDE: u32 = crate::core::library::THUMBNAIL_EDGE;
const MAX_PENDING_STEPS: usize = i16::MAX as usize;
const MOBILE_TOP_BAR_HEIGHT: f32 = 47.;
const TITLE_BUTTON_WIDTH: f32 = 32.;
#[cfg(any(windows, test))]
const COMPACT_TOP_BAR_HEIGHT: f32 = 28.;
const STATUS_BAR_HEIGHT: f32 = 45.;
const THUMBNAIL_BAR_HEIGHT: f32 = 78.;
const THUMBNAIL_WIDTH: f32 = 65.;
const THUMBNAIL_HEIGHT: f32 = 57.;
const THUMBNAIL_MARGIN: f32 = 12.;
const BOTTOM_CHROME_HEIGHT: f32 = STATUS_BAR_HEIGHT + THUMBNAIL_BAR_HEIGHT;

pub(super) fn top_bar_height(ctx: &egui::Context) -> f32 {
    if crate::app::is_mobile() {
        return MOBILE_TOP_BAR_HEIGHT;
    }
    #[cfg(target_os = "macos")]
    return crate::platform::mac_open::traffic_light_layout(ctx).1;
    #[cfg(windows)]
    return COMPACT_TOP_BAR_HEIGHT / ctx.zoom_factor();
    #[cfg(not(any(windows, target_os = "macos")))]
    {
        let _ = ctx;
        TITLE_BUTTON_WIDTH + 8.
    }
}

fn command_supported(id: &str) -> bool {
    if mobile_only(id) {
        return crate::app::is_mobile();
    }
    (!crate::app::is_mobile() || crate::ui::mobile::supported(id))
        && (id != "reveal" || crate::platform::reveal_file::supported())
}

const REMOVES_FROM_LIST: bool = cfg!(target_os = "android");

fn command_label(id: &str) -> &'static str {
    match id {
        "trash" if REMOVES_FROM_LIST => "remove-from-list",
        _ => COMMANDS
            .iter()
            .find(|command| command.0 == id)
            .map_or("", |command| command.1),
    }
}

fn orientation_command(mode: &str) -> &'static str {
    match mode {
        "portrait" => "orientation-portrait",
        "landscape" => "orientation-landscape",
        _ => "orientation-auto",
    }
}

struct Picture {
    hdr: Option<std::sync::Arc<crate::ui::hdr::Texture>>,
    animation: Option<media::animation::Animation>,
    handle: egui::TextureHandle,
    original: [u32; 2],
    requested: u32,
    last_used: u64,
}
type Ticket = (u64, PathBuf, u32);

struct PresentedImage {
    hdr: Option<std::sync::Arc<crate::ui::hdr::Texture>>,
    handle: egui::TextureHandle,
    rect: Rect,
    clip: Rect,
    backdrop: Rect,
}

#[derive(Default)]
struct Presentation {
    images: Vec<PresentedImage>,
    canvas: Option<Rect>,
    pan: Vec2,
    image_transform: ImageTransform,
}

impl Presentation {
    fn paint(
        &mut self,
        ui: &egui::Ui,
        canvas: Rect,
        image_transform: ImageTransform,
        background: Color32,
        checker: bool,
    ) {
        self.paint_clipped(ui.painter(), canvas, image_transform, background, checker);
    }

    fn paint_clipped(
        &mut self,
        painter: &egui::Painter,
        canvas: Rect,
        image_transform: ImageTransform,
        background: Color32,
        checker: bool,
    ) {
        let Some(previous) = self.canvas else { return };
        self.reorient(image_transform);
        let transform = egui::emath::RectTransform::from_to(previous, canvas);
        let scale = (canvas.width() / previous.width()).min(canvas.height() / previous.height());
        if self.pan != Vec2::ZERO
            && self.images.iter().all(|image| {
                let slot = transform.transform_rect(image.clip).size();
                let shown = image.backdrop.size() * scale;
                shown.x <= slot.x + 0.001 && shown.y <= slot.y + 0.001
            })
        {
            for image in &mut self.images {
                image.rect = image.rect.translate(-self.pan);
                image.backdrop = image.backdrop.translate(-self.pan);
            }
            self.pan = Vec2::ZERO;
        }
        for image in &self.images {
            let clip = if previous == canvas {
                image.clip
            } else {
                transform.transform_rect(image.clip)
            };
            let rect = if previous == canvas {
                image.rect
            } else {
                Rect::from_center_size(
                    canvas.center() + (image.rect.center() - previous.center()) * scale,
                    image.rect.size() * scale,
                )
            };
            let painter = painter.with_clip_rect(clip);
            painter.rect_filled(rect, 0., background);
            let backdrop = if previous == canvas {
                image.backdrop
            } else {
                Rect::from_center_size(
                    canvas.center() + (image.backdrop.center() - previous.center()) * scale,
                    image.backdrop.size() * scale,
                )
            };
            if checker {
                crate::ui::transparency::paint(
                    &painter.with_clip_rect(clip.intersect(rect)),
                    backdrop,
                    12.,
                );
            }
            image_transform.paint(
                &painter,
                image
                    .hdr
                    .as_ref()
                    .filter(|hdr| hdr.active())
                    .map_or_else(|| image.handle.id(), |hdr| hdr.id()),
                rect,
            );
        }
    }

    fn reorient(&mut self, next: ImageTransform) {
        if self.image_transform == next {
            return;
        }
        let Some(canvas) = self.canvas else { return };
        let rotation_changed = self.image_transform.quarter_turns != next.quarter_turns;
        let pan = if rotation_changed {
            Vec2::ZERO
        } else {
            self.pan
        };
        for image in &mut self.images {
            let normalized = Rect::from_min_max(
                ((image.rect.min - image.backdrop.min) / image.backdrop.size()).to_pos2(),
                ((image.rect.max - image.backdrop.min) / image.backdrop.size()).to_pos2(),
            );
            let source = self.image_transform.display_rect_to_source(normalized);
            let display = next.source_rect_to_display(source);
            let size = next.size(self.image_transform.size(image.backdrop.size()));
            let backdrop = if rotation_changed {
                let x = if (image.clip.width() - canvas.width()).abs() < 0.001 {
                    image.clip.center().x
                } else if image.clip.center().x < canvas.center().x {
                    image.clip.right() - size.x / 2.
                } else {
                    image.clip.left() + size.x / 2.
                };
                Rect::from_center_size(egui::pos2(x, image.clip.center().y) + pan, size)
            } else {
                image.backdrop
            };
            image.rect = Rect::from_min_max(
                backdrop.min + display.min.to_vec2() * backdrop.size(),
                backdrop.min + display.max.to_vec2() * backdrop.size(),
            );
            image.backdrop = backdrop;
        }
        self.pan = pan;
        self.image_transform = next;
    }
}

struct Toast {
    message: String,
    deadline: std::time::Instant,
    image: Option<PathBuf>,
    keep_on_slideshow: bool,
}

struct FolderIssue {
    error: media::FolderError,
    dismissed: bool,
    notice_top: Option<f32>,
}

#[derive(Clone, Copy)]
enum CanvasDrag {
    Window,
    Image {
        pointer_origin: egui::Pos2,
        pan_origin: Vec2,
    },
}

pub struct Viewer {
    reserved_regions: Vec<Rect>,
    mobile_viewport: Option<Rect>,
    window_title: &'static str,
    cursor_idle: crate::ui::cursor_idle::CursorIdle,
    display_sleep: crate::platform::display_sleep::DisplaySleep,
    toast: Option<Toast>,
    media: Media,
    details: details::Details,
    render_state: Option<crate::ui::hdr::Display>,
    inspector: metadata::Inspector,
    store: Option<Store>,
    settings: Settings,
    disk_cache_config: Option<(PathBuf, u32, bool)>,
    files: Vec<PathBuf>,
    sorting: sorting::Sorting,
    #[cfg(all(target_os = "macos", not(test)))]
    mac_access: Option<crate::platform::mac_access::Access>,
    focus_index: usize,
    spread_shifted: bool,
    checked: HashSet<PathBuf>,
    check_navigation: Option<checked_files::CheckNavigation>,
    random_prompt: bool,
    undo_history: Vec<checked_files::UndoEntry>,
    file_job: Option<checked_files::FileJob>,
    close_after_file_job: bool,
    closing_all: bool,
    close_request_accepted: bool,
    close_signal: Option<crate::platform::close_signal::CloseSignal>,
    folder: Option<PathBuf>,
    listing: Option<u64>,
    folder_watch: Option<u64>,
    folder_issue: Option<FolderIssue>,
    tickets: [Option<Ticket>; 2],
    prefetch_ticket: Option<Ticket>,
    prefetch_blocked: HashSet<PathBuf>,
    prefetch_settings: (usize, u32, u32),
    prefetch_urgency: media::Urgency,
    disk_warmed: HashSet<PathBuf>,
    prefill: prefill::Prefill,
    held_prefetch: std::collections::VecDeque<(u64, PathBuf, media::Frame, u32)>,
    large_uploads: usize,
    backward: bool,
    memory_monitor: crate::core::cache::Monitor,
    memory_policy: crate::core::cache::Policy,
    pictures: HashMap<PathBuf, Picture>,
    page_sizes: HashMap<PathBuf, [u32; 2]>,
    layout_monitor: Vec2,
    landscape: bool,
    mobile_windowed: Option<bool>,
    native_toolbar: bool,
    #[cfg(target_os = "ios")]
    native_toolbar_items: Vec<chrome::ToolbarCommand>,
    span_cache: std::cell::RefCell<Option<SpanCache>>,
    presentation: Presentation,
    transition_waiting: bool,
    pending_steps: Vec<(bool, NavigationStep)>,
    thumb_ticket: Option<(u64, PathBuf)>,
    thumb_urgency: media::Urgency,
    thumbnail_viewport: ThumbnailViewport,
    thumbs: HashMap<PathBuf, egui::TextureHandle>,
    app_icon: egui::TextureHandle,
    thumb_errors: HashSet<PathBuf>,
    failures: HashMap<PathBuf, String>,
    last_error: String,
    toasted_error: String,
    frame: u64,
    library: library::Library,
    archives: archive::Archives,
    recent_moves: Vec<PathBuf>,
    move_dialog: Option<move_files::MoveDialog>,
    workflow_dialog: Option<ai_workflow::Dialog>,
    convert_dialog: Option<convert_images::Dialog>,
    rename_dialog: Option<rename_files::RenameDialog>,
    zoom: f32,
    zoom_override: Option<f32>,
    zoom_input: Option<String>,
    zoom_input_focus: bool,
    pan: Vec2,
    fit_limit: u32,
    settings_open: bool,
    menu_open: bool,
    settings_section: usize,
    associations: crate::platform::associations::Associations,
    tab_down: bool,
    tab_presses: Vec<(usize, egui::Event)>,
    popup_open_at_input: bool,
    shortcut_editor: Option<settings::ShortcutEditor>,
    shortcut_search: Option<String>,
    shortcut_filter: String,
    shortcut_filter_focused: bool,
    shortcut_reset_prompt: bool,
    reset_prompt: Option<settings::ResetScope>,
    reveal_job: Option<std::sync::mpsc::Receiver<Result<(), String>>>,
    notices: Option<Vec<String>>,
    show_full_notices: bool,
    controls_pinned: bool,
    controls_visible: bool,
    controls_hide_at: Option<f64>,
    held_key: Option<(Key, &'static str, f64)>,
    canvas_drag: Option<CanvasDrag>,
    touch_gesture: crate::ui::mobile::TouchGesture,
    last_tap_exited_fullscreen: bool,
    mobile_swipe: Option<mobile_swipe::Swipe>,
    #[cfg(any(target_os = "ios", target_os = "android", test))]
    mobile_selection: Option<crate::core::documents::ImportBatch>,
    #[cfg(test)]
    deferred_mobile_open_requests: Option<Vec<PathBuf>>,
    #[cfg(test)]
    pub(crate) launched_folders: Option<Vec<PathBuf>>,
    #[cfg(any(target_os = "ios", test))]
    ios_access: ios_access::AccessUi,
    window_size_state: window_frame::WindowSizeState,
    fullscreen: bool,
    #[cfg(target_os = "macos")]
    native_fullscreen: bool,
    random: bool,
    slideshow: bool,
    slide_deadline: Option<f64>,
}

impl Viewer {
    fn orientation_available(&self) -> bool {
        crate::app::is_mobile() && self.mobile_windowed == Some(false)
    }

    fn command_available(&self, id: &str) -> bool {
        !self.library.opening_preview_active()
            && !(self.source_list_pending()
                && matches!(
                    id,
                    "prev"
                        | "next"
                        | "page-prev"
                        | "page-next"
                        | "first"
                        | "last"
                        | "random"
                        | "slideshow"
                        | "check"
                        | "select-all"
                        | "clear-selection"
                        | "check-prev"
                        | "check-next"
                        | "move"
                        | "trash"
                        | "undo-trash"
                        | "convert-images"
                        | "normalize-names"
                        | "bookmark"
                ))
            && command_supported(id)
            && (!matches!(
                id,
                "orientation"
                    | "orientation-auto"
                    | "orientation-portrait"
                    | "orientation-landscape"
            ) || self.orientation_available())
    }

    #[cfg(test)]
    pub(crate) fn set_mobile_windowed_for_test(&mut self, windowed: Option<bool>) {
        self.mobile_windowed = windowed;
    }

    pub fn new(
        cc: &eframe::CreationContext<'_>,
        initial: Option<PathBuf>,
        store: Result<Store, String>,
    ) -> Self {
        let ctx = &cc.egui_ctx;
        ctx.options_mut(|options| options.quit_shortcuts.clear());
        let mut style = (*ctx.global_style()).clone();
        style.visuals = egui::Visuals::dark();
        style.visuals.panel_fill = BAR;
        style.visuals.window_fill = SURFACE;
        style.visuals.widgets.noninteractive.fg_stroke.color = INK;
        style.visuals.widgets.inactive.fg_stroke.color = INK;
        style.visuals.widgets.inactive.weak_bg_fill = CONTROL_FILL;
        style.visuals.widgets.hovered.weak_bg_fill = HOVER;
        style.visuals.selection.bg_fill = SELECTION_FILL;
        style.visuals.selection.stroke.color = ACCENT;
        style.visuals.widgets.active.fg_stroke.color = ACCENT;
        style.spacing.item_spacing = egui::vec2(8.0, 7.0);
        style.spacing.button_padding = egui::vec2(9.0, 5.0);
        style.spacing.scroll.floating_width = 4.0;
        style.spacing.scroll.dormant_handle_opacity = style.spacing.scroll.active_handle_opacity;
        style.spacing.scroll.dormant_background_opacity =
            style.spacing.scroll.active_background_opacity;
        if crate::app::is_mobile() {
            style.spacing.interact_size = Vec2::splat(TOUCH_TARGET);
        }
        ctx.set_global_style(style);
        let icon =
            eframe::icon_data::from_png_bytes(crate::app::APP_ICON_PNG).expect("bundled Nabi icon");
        let app_icon = ctx.load_texture(
            "nabi-app-icon",
            egui::ColorImage::from_rgba_unmultiplied(
                [icon.width as usize, icon.height as usize],
                &icon.rgba,
            ),
            egui::TextureOptions::LINEAR,
        );
        let mut app = Self {
            reserved_regions: Vec::new(),
            mobile_viewport: None,
            window_title: "",
            cursor_idle: Default::default(),
            display_sleep: Default::default(),
            app_icon,
            toast: None,
            media: Media::new(ctx.clone()),
            details: details::Details::new(ctx.clone()),
            render_state: cc
                .wgpu_render_state
                .clone()
                .map(|state| crate::ui::hdr::Display::new(state, ctx)),
            inspector: metadata::Inspector::default(),
            store: None,
            settings: Settings::default(),
            disk_cache_config: None,
            files: Vec::new(),
            sorting: sorting::Sorting::default(),
            #[cfg(all(target_os = "macos", not(test)))]
            mac_access: None,
            focus_index: 0,
            spread_shifted: false,
            checked: HashSet::new(),
            check_navigation: None,
            random_prompt: false,
            undo_history: Vec::new(),
            file_job: None,
            close_after_file_job: false,
            closing_all: false,
            close_request_accepted: false,
            close_signal: store
                .as_ref()
                .ok()
                .filter(|_| !crate::app::is_mobile())
                .map(|store| {
                    crate::platform::close_signal::CloseSignal::new(
                        store.close_signal_path(),
                        ctx.clone(),
                    )
                }),
            folder: None,
            listing: None,
            folder_watch: None,
            folder_issue: None,
            tickets: [None, None],
            prefetch_ticket: None,
            prefetch_blocked: HashSet::new(),
            prefetch_settings: (0, 0, 0),
            prefetch_urgency: media::Urgency::default(),
            disk_warmed: HashSet::new(),
            prefill: Default::default(),
            held_prefetch: Default::default(),
            large_uploads: 0,
            backward: false,
            memory_monitor: crate::core::cache::Monitor::new(ctx.clone()),
            memory_policy: crate::core::cache::Policy::default(),
            pictures: HashMap::new(),
            page_sizes: HashMap::new(),
            layout_monitor: Vec2::ZERO,
            landscape: true,
            mobile_windowed: (!crate::core::NATIVE_MOBILE).then_some(false),
            native_toolbar: false,
            #[cfg(target_os = "ios")]
            native_toolbar_items: Vec::new(),
            span_cache: Default::default(),
            presentation: Presentation::default(),
            transition_waiting: false,
            pending_steps: Vec::new(),
            thumb_ticket: None,
            thumb_urgency: media::Urgency::default(),
            thumbnail_viewport: ThumbnailViewport::default(),
            thumbs: HashMap::new(),
            thumb_errors: HashSet::new(),
            failures: HashMap::new(),
            last_error: String::new(),
            toasted_error: String::new(),
            frame: 0,
            library: Default::default(),
            archives: archive::Archives::new(ctx.clone()),
            recent_moves: Vec::new(),
            move_dialog: None,
            rename_dialog: None,
            workflow_dialog: None,
            convert_dialog: None,
            zoom: 1.0,
            zoom_override: None,
            zoom_input: None,
            zoom_input_focus: false,
            pan: Vec2::ZERO,
            fit_limit: 2048,
            settings_open: false,
            menu_open: false,
            settings_section: 0,
            associations: Default::default(),
            tab_down: false,
            tab_presses: Vec::new(),
            popup_open_at_input: false,
            shortcut_editor: None,
            shortcut_search: None,
            shortcut_filter: String::new(),
            shortcut_filter_focused: false,
            shortcut_reset_prompt: false,
            reset_prompt: None,
            reveal_job: None,
            notices: None,
            show_full_notices: false,
            controls_pinned: true,
            controls_visible: false,
            controls_hide_at: Some(0.),
            held_key: None,
            canvas_drag: None,
            touch_gesture: Default::default(),
            last_tap_exited_fullscreen: false,
            mobile_swipe: None,
            #[cfg(any(target_os = "ios", target_os = "android", test))]
            mobile_selection: None,
            #[cfg(test)]
            deferred_mobile_open_requests: None,
            #[cfg(test)]
            launched_folders: None,
            #[cfg(any(target_os = "ios", test))]
            ios_access: Default::default(),
            window_size_state: window_frame::WindowSizeState::default(),
            fullscreen: false,
            #[cfg(target_os = "macos")]
            native_fullscreen: false,
            random: false,
            slideshow: false,
            slide_deadline: None,
        };
        match store {
            Ok(store) => {
                match store.load().and_then(|s| {
                    validate_keys(&s)?;
                    Ok(s)
                }) {
                    Ok(s) => app.settings = s,
                    Err(e) => app.last_error = e,
                }
                app.store = Some(store);
            }
            Err(e) => app.last_error = e,
        }
        #[cfg(target_os = "android")]
        {
            let language = crate::platform::locale::restore_preference(&app.settings.language);
            if language != app.settings.language {
                app.settings.language = language;
                app.save();
            }
        }
        app.sync_disk_cache();
        if let Some(screen) = ctx.input(|input| input.viewport().inner_rect) {
            app.update_fit_limit(app.image_canvas(screen, ctx), ctx.pixels_per_point());
        }
        #[cfg(all(target_os = "macos", not(test)))]
        if let Some(store) = &app.store {
            if let Err(error) = crate::platform::mac_access::configure(store.state_directory()) {
                app.last_error = error;
            }
        }
        if let Some(path) = initial {
            let error = std::mem::take(&mut app.last_error);
            app.open(path);
            if app.last_error.is_empty() {
                app.last_error = error;
            }
        }
        crate::i18n::set_language(app.settings.language.clone());
        if app.files.is_empty() && app.listing.is_none() {
            app.library.open = true;
            app.reload_library();
        }
        app
    }

    fn sync_disk_cache(&mut self) {
        let cache_config = self.store.as_ref().map(|store| {
            (
                store.cache_dir().to_owned(),
                self.settings.disk_cache_mb,
                self.settings.disk_cache_enabled,
            )
        });
        if cache_config != self.disk_cache_config {
            self.sync_library_cache_policy();
            self.media.configure_cache(
                cache_config
                    .as_ref()
                    .filter(|(_, _, enabled)| *enabled)
                    .map(|(root, limit, _)| {
                        crate::core::disk_cache::Cache::new(
                            root.clone(),
                            u64::from(*limit) * 1024 * 1024,
                        )
                    }),
            );
            self.disk_cache_config = cache_config;
        }
    }

    fn save(&mut self) {
        self.sync_disk_cache();
        if let Some(store) = &self.store
            && let Err(e) = store.save(&self.settings)
        {
            self.last_error = e;
        }
    }

    fn windows(&mut self, ctx: &egui::Context) {
        self.menu_window(ctx);
        self.random_confirmation(ctx);
        self.settings_window(ctx);
        self.poll_library_thumbnails(ctx);
        self.library_window(ctx);
        self.move_window(ctx);
        self.rename_window(ctx);
        self.convert_window(ctx);
        self.workflow_window(ctx);
        self.bookmark_window(ctx);
        self.archive_window(ctx);
        self.clear_recent_window(ctx);
        #[cfg(any(target_os = "ios", test))]
        self.ios_access_window(ctx);
    }

    fn unobstructed_rect(&self, rect: Rect) -> Rect {
        crate::ui::mobile::unobstructed_rect(rect, &self.reserved_regions)
    }

    fn release_held_input(&mut self) {
        self.held_key = None;
    }

    fn close_shortcut_editing(&mut self) {
        self.shortcut_editor = None;
        self.shortcut_search = None;
        self.shortcut_filter.clear();
        self.shortcut_filter_focused = false;
        self.shortcut_reset_prompt = false;
    }

    fn overlay_open(&self) -> bool {
        self.menu_visible() || self.library.modal() || self.dialog_open() || self.random_prompt
    }

    #[cfg(any(target_os = "ios", target_os = "android", test))]
    fn handle_back(&mut self, ctx: &egui::Context) -> bool {
        if self.mobile_import_loading() || self.library.opening_preview_active() {
            self.open_mobile_home(ctx);
            return true;
        }
        #[cfg(any(target_os = "ios", test))]
        if self.ios_access.dialog.is_some() {
            self.ios_access = Default::default();
            #[cfg(target_os = "ios")]
            crate::platform::mobile::cancel_access_import();
            self.release_held_input();
            return true;
        }
        if ctx.any_popup_open() {
            egui::Popup::close_all(ctx);
        } else if self.shortcut_reset_prompt || self.reset_prompt.is_some() {
            self.shortcut_reset_prompt = false;
            self.reset_prompt = None;
        } else if self.shortcut_editor.take().is_some() || self.zoom_input.take().is_some() {
        } else if self.random_prompt {
            self.random_prompt = false;
        } else if self.library.clear_prompt {
            self.library.clear_prompt = false;
        } else if self.library.dialog.is_some() {
            self.library.dialog = None;
        } else if self.archives.password_prompt_open() {
            self.leave_archive();
        } else if self.workflow_dialog.is_some() {
            self.workflow_dialog.take_if(|d| !d.saving());
        } else if let Some(dialog) = &mut self.convert_dialog {
            if !dialog.dismiss_prompt() && !dialog.busy() {
                self.convert_dialog = None;
            }
        } else if self.rename_dialog.is_some() {
            if self.file_job.is_none() {
                self.rename_dialog = None;
            }
        } else if self.move_dialog.is_some() {
            if self.file_job.is_none() {
                self.move_dialog = None;
            }
        } else if self.menu_open {
            self.menu_open = false;
        } else if self.settings_open {
            self.settings_open = false;
            self.close_shortcut_editing();
        } else if self.library.open {
            return false;
        } else {
            self.open_mobile_home(ctx);
        }
        ctx.memory_mut(|m| {
            if let Some(id) = m.focused() {
                m.surrender_focus(id);
            }
        });
        self.release_held_input();
        true
    }
}

impl eframe::App for Viewer {
    fn logic(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        #[cfg(target_os = "android")]
        if crate::platform::mobile::take_locale_changed() {
            crate::platform::locale::invalidate_cache();
            let language = crate::platform::locale::restore_preference(&self.settings.language);
            if language != self.settings.language {
                self.settings.language = language;
                self.save();
            }
            crate::i18n::set_language(self.settings.language.clone());
            ctx.request_repaint();
        }
        self.close_request_accepted = false;
        #[cfg(target_os = "macos")]
        if crate::platform::mac_open::take_close_all() && !self.shortcut_input_active() {
            self.run("close-all", ctx);
        }
        if self
            .close_signal
            .as_mut()
            .is_some_and(|signal| signal.poll())
        {
            self.request_graceful_close(ctx);
        }
        if ctx.input(|i| i.viewport().close_requested()) {
            if self.shortcut_input_active() && !self.closing_all {
                ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            } else if self.file_job.is_some() {
                ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
                self.close_after_file_job = true;
                self.show_toast(
                    ctx,
                    tr("the-window-will-close-when-the-file-operation-finishes"),
                );
            } else {
                if let Err(error) = self.window_size_state.flush(self.store.as_ref()) {
                    self.last_error = error;
                }
                self.close_request_accepted = true;
            }
        }
        self.poll_file_job(ctx);
    }

    fn on_exit(&mut self) {
        #[cfg(all(target_os = "macos", not(test)))]
        if self.fullscreen && !self.native_fullscreen {
            crate::platform::mac_open::fullscreen(false, false);
        }
        self.remember_page();
        self.archives.close();
        if let Err(error) = self.window_size_state.flush(self.store.as_ref()) {
            eprintln!("Could not save window size: {error}");
        }
    }

    fn clear_color(&self, _visuals: &egui::Visuals) -> [f32; 4] {
        [0., 0., 0., 1.]
    }

    fn raw_input_hook(&mut self, ctx: &egui::Context, input: &mut egui::RawInput) {
        self.prepare_pointer_input(ctx, input);
        #[cfg(any(target_os = "ios", target_os = "android"))]
        {
            let window = input.screen_rect;
            let scale = mobile_input_scale(ctx, input);
            prepare_mobile_safe_area(ctx, input, crate::platform::mobile::safe_area());
            #[cfg(target_os = "ios")]
            {
                self.native_toolbar = crate::platform::mobile::vertical_toolbar_available();
            }
            if let (Some(window), Some(safe)) = (window, input.screen_rect) {
                let mut reserved = crate::platform::mobile::reserved_regions();
                for rect in &mut reserved {
                    *rect = Rect::from_min_max(
                        window.min + rect.min.to_vec2() / scale,
                        window.min + rect.max.to_vec2() / scale,
                    );
                }
                if self.mobile_viewport.is_some()
                    && (self.mobile_viewport != Some(safe) || self.reserved_regions != reserved)
                {
                    self.touch_gesture.cancel();
                    self.mobile_swipe = None;
                }
                self.mobile_viewport = Some(safe);
                self.reserved_regions = reserved;
                if self.settings_open
                    || self.library.modal()
                    || self.menu_visible()
                    || self.dialog_open()
                    || self.random_prompt
                {
                    input.screen_rect = Some(self.unobstructed_rect(safe));
                }
            }
        }
        self.sync_native_shortcut_capture();
        #[cfg(target_os = "macos")]
        if let Some(viewport) = input.viewports.get_mut(&input.viewport_id) {
            let native = viewport.fullscreen.unwrap_or(self.native_fullscreen);
            // winit can clear its flag before AppKit restores the window.
            #[cfg(not(test))]
            let native = native || crate::platform::mac_open::native_fullscreen();
            if native != self.native_fullscreen {
                self.native_fullscreen = native;
                self.fullscreen = native;
            }
            viewport.fullscreen = Some(self.fullscreen);
        }
        self.popup_open_at_input = self.menu_open || ctx.any_popup_open();
        let capturing = self.shortcut_editor.as_ref().is_some_and(|e| e.listening)
            || self
                .shortcut_search
                .as_ref()
                .is_some_and(|search| search.is_empty());
        if self.zoom_input.is_some()
            || (!capturing
                && (self.settings_open
                    || self.library.modal()
                    || self.dialog_open()
                    || self.random_prompt
                    || self.popup_open_at_input))
        {
            self.tab_down = false;
            self.tab_presses.clear();
            return;
        }
        let mut index = 0;
        input.events.retain(|event| {
            match event {
                egui::Event::Key {
                    key: Key::Tab,
                    pressed,
                    repeat,
                    ..
                } => {
                    if *pressed && !self.tab_down && !repeat {
                        self.tab_presses.push((index, event.clone()));
                        index += 1;
                    }
                    self.tab_down = *pressed;
                    return false;
                }
                egui::Event::WindowFocused(false) => self.tab_down = false,
                _ => {}
            }
            index += 1;
            true
        });
        if !input.focused {
            self.tab_down = false;
        }
    }

    fn ui(&mut self, root: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = &root.ctx().clone();
        if self.close_request_accepted {
            return;
        }
        self.update_fit_limit(
            self.image_canvas(root.available_rect_before_wrap(), ctx),
            ctx.pixels_per_point(),
        );
        if let Some(display) = &mut self.render_state {
            display.configure();
        }
        self.sync_sort_settings();
        if !crate::app::is_mobile() {
            self.cursor_idle.observe(ctx, self.fullscreen);
        }
        ctx.set_cursor_icon(egui::CursorIcon::Default);
        self.sync_disk_cache();
        let animation_time = if self.settings.reduce_motion {
            0.0
        } else {
            egui::Style::default().animation_time
        };
        if ctx.global_style().animation_time != animation_time {
            ctx.global_style_mut(|style| style.animation_time = animation_time);
        }
        crate::i18n::set_language(self.settings.language.clone());
        let title = crate::i18n::tr("app-name");
        if self.window_title != title {
            ctx.send_viewport_cmd(egui::ViewportCommand::Title(title.to_owned()));
            self.window_title = title;
        }
        crate::platform::fonts::sync_language(ctx);
        #[cfg(all(target_os = "macos", not(test)))]
        crate::platform::mac_open::localize_menu();
        #[cfg(all(target_os = "macos", not(test)))]
        if self.fullscreen && !self.native_fullscreen {
            self.fullscreen =
                crate::platform::mac_open::fullscreen(true, self.settings.blackout_other_monitors);
        }
        self.frame += 1;
        #[cfg(target_os = "ios")]
        self.poll_ios_access();
        #[cfg(target_os = "android")]
        self.poll_android_reuse();
        #[cfg(target_os = "ios")]
        if let Some(error) = crate::platform::mobile::take_share_error() {
            self.last_error = crate::i18n::tr(&error).into();
        }
        #[cfg(any(target_os = "ios", target_os = "android"))]
        if crate::platform::mobile::take_back() && !self.handle_back(ctx) {
            #[cfg(target_os = "android")]
            crate::platform::mobile::exit();
        }
        #[cfg(target_os = "ios")]
        self.poll_mobile_seed();
        #[cfg(any(target_os = "ios", target_os = "android"))]
        if let Some(result) = crate::platform::mobile::take_result() {
            #[cfg(target_os = "ios")]
            let completion = crate::platform::mobile::take_access_completion();
            match result {
                Ok(selection) => {
                    #[cfg(target_os = "ios")]
                    {
                        self.ios_access.dialog = None;
                    }
                    #[cfg(target_os = "ios")]
                    self.accept_ios_selection(
                        selection,
                        completion,
                        crate::platform::mobile::photo_status(),
                        crate::platform::mobile::access_revision(),
                    );
                    #[cfg(not(target_os = "ios"))]
                    self.accept_mobile_selection(selection);
                }
                Err(error) => {
                    #[cfg(target_os = "ios")]
                    {
                        let (source, issue, _) = completion.unwrap_or_default();
                        self.ios_import_error(source, issue, &error);
                    }
                    #[cfg(not(target_os = "ios"))]
                    {
                        self.last_error = crate::i18n::tr(&error).into();
                        if self.files.is_empty() && self.listing.is_none() {
                            self.library.open = true;
                        }
                    }
                }
            }
        }
        #[cfg(any(target_os = "ios", target_os = "android"))]
        {
            match crate::platform::mobile::take_settings_import() {
                Some(Ok(path)) => self.import_settings_from(&path),
                Some(Err(error)) => self.last_error = error,
                None => {}
            }
            if crate::platform::mobile::take_export_failed() {
                self.last_error = "Could not save the settings file.".into();
            }
            self.mobile_windowed = crate::platform::mobile::windowed();
            crate::platform::mobile::sync_display(&self.settings.orientation, self.fullscreen);
        }
        #[cfg(target_os = "macos")]
        if crate::platform::mac_open::take_about() {
            self.run("about", ctx);
        }
        if !crate::app::is_mobile()
            && let Err(error) = self.window_size_state.observe(ctx, self.store.as_ref())
        {
            self.last_error = error;
        }
        #[cfg(target_os = "macos")]
        if let Some(request) = crate::platform::mac_open::take() {
            match request {
                crate::app::OpenRequest::Here(path) => self.open(path),
                crate::app::OpenRequest::New(path) if self.can_reconnect_folder(&path) => {
                    self.open_from_user(path);
                }
                crate::app::OpenRequest::New(path) => {
                    #[cfg(not(test))]
                    if crate::platform::mac_access::temporary(&path) {
                        self.open(path);
                    } else {
                        self.new_window(Some(&path));
                    }
                    #[cfg(test)]
                    self.new_window(Some(&path));
                }
            }
        }
        let dropped = ctx.input(|i| {
            i.raw
                .dropped_files
                .iter()
                .map(|f| f.path().to_path_buf())
                .collect::<Vec<_>>()
        });
        for path in dropped {
            #[cfg(all(target_os = "macos", not(test)))]
            let permission_error = crate::platform::mac_access::remember(&path).err();
            #[cfg(all(target_os = "macos", not(test)))]
            if permission_error.is_some() && !self.can_reconnect_folder(&path) {
                self.open(path);
            } else {
                self.open_from_user(path);
            }
            #[cfg(not(all(target_os = "macos", not(test))))]
            self.open_from_user(path);
            #[cfg(all(target_os = "macos", not(test)))]
            if let Some(error) = permission_error {
                self.last_error = error;
            }
        }
        if !self.pictures.is_empty()
            && let Some(dir) = self.library.remember.take()
            && self.settings.remember_recent
            && let Some(s) = &self.store
        {
            if let Err(e) = s.record_folder(&dir, self.settings.recent_limit) {
                self.last_error = e;
            } else {
                self.remember_page();
            }
        }
        if let Some(sample) = self.memory_monitor.take() {
            self.apply_memory_sample(sample);
        }
        let viewport = self.mobile_viewport.unwrap_or_else(|| ctx.viewport_rect());
        if crate::app::is_mobile() {
            self.layout_monitor = self.unobstructed_rect(viewport).size();
        } else if let Some(size) = ctx
            .input(|i| i.viewport().monitor_size)
            .filter(|size| size.is_finite() && size.x > 0. && size.y > 0.)
        {
            self.layout_monitor = size;
        }
        let display = if self.layout_monitor == Vec2::ZERO {
            viewport.size()
        } else {
            self.layout_monitor
        };
        self.landscape = display.x > display.y;
        self.poll_archive(ctx);
        self.collect(ctx);
        self.poll_reveal();
        #[cfg(any(target_os = "ios", target_os = "android"))]
        if self.mobile_import_loading() {
            self.release_held_input();
            #[cfg(target_os = "ios")]
            self.sync_native_toolbar(ctx, false);
            self.draw_mobile_import_loading(root);
            return;
        }
        self.keyboard(ctx);
        self.library_mouse(ctx);
        self.advance_slideshow(ctx);
        self.update_controls(ctx);
        self.inspector.poll();
        self.animate(ctx);
        let chrome = self.controls_visible && !self.settings_open;
        #[cfg(all(target_os = "macos", not(test)))]
        if !crate::app::is_mobile() {
            crate::platform::mac_open::update_traffic_lights(
                ctx,
                chrome || self.settings_open || self.overlay_open(),
            );
        }
        if self.settings_open {
            self.toast.take_if(|toast| !toast.keep_on_slideshow);
        }
        self.folder_notice(ctx);
        self.canvas(root);
        if chrome {
            self.top(ctx);
            if !self.native_toolbar {
                self.bottom(ctx);
            }
            self.thumbnail_bar(ctx);
            self.notice_overlay(ctx);
        }
        self.windows(ctx);
        #[cfg(target_os = "ios")]
        self.sync_native_toolbar(
            ctx,
            chrome
                && !self.fullscreen
                && !self.settings_open
                && !self.overlay_open()
                && !ctx.any_popup_open(),
        );
        self.sync_native_shortcut_capture();
        if self.toasted_error != self.last_error {
            self.toasted_error.clone_from(&self.last_error);
            if !self.last_error.is_empty() {
                self.show_setting_toast(
                    ctx,
                    self.last_error
                        .lines()
                        .next()
                        .unwrap_or_default()
                        .to_owned(),
                );
            }
        }
        self.toast_overlay(ctx, chrome);
        if !cfg!(target_os = "macos") && !crate::app::is_mobile() {
            window_frame::resize(ctx);
        }
        self.queue_images();
        if !chrome {
            self.media.clear_thumbnail();
            self.thumb_ticket = None;
        }
        self.queue_prefetch();
        self.run_prefill(ctx);
        self.memory_monitor.set_interest(
            !self.files.is_empty() || self.library.waiting_for_thumbnail_budget,
            &self.memory_policy,
        );
        if self.library.remember.is_some() && !self.pictures.is_empty() {
            ctx.request_repaint();
        }
        if !crate::app::is_mobile() {
            self.cursor_idle
                .apply(ctx, self.settings.cursor_hide_ms, self.fullscreen);
        }
        #[cfg(any(target_os = "ios", target_os = "android"))]
        crate::platform::mobile::clipboard(ctx);
        self.display_sleep
            .update(self.wants_display_awake(ctx), ctx);
    }
}

impl Viewer {
    fn wants_display_awake(&self, ctx: &egui::Context) -> bool {
        self.settings.prevent_display_sleep
            && if crate::app::is_mobile() {
                ctx.input(|i| i.focused)
            } else {
                self.fullscreen || self.slideshow
            }
    }
}

#[cfg(any(target_os = "ios", target_os = "android", test))]
fn mobile_input_scale(ctx: &egui::Context, input: &egui::RawInput) -> f32 {
    input
        .viewports
        .get(&input.viewport_id)
        .and_then(|v| v.native_pixels_per_point)
        .map_or_else(
            || ctx.pixels_per_point(),
            |native| native * ctx.zoom_factor(),
        )
        .max(0.1)
}

#[cfg(any(target_os = "ios", target_os = "android", test))]
fn prepare_mobile_safe_area(
    ctx: &egui::Context,
    input: &mut egui::RawInput,
    physical_insets: [f32; 4],
) {
    input.safe_area_insets = Some(Default::default());
    if let Some(screen) = input.screen_rect {
        let ppp = mobile_input_scale(ctx, input);
        input.screen_rect = Some(crate::ui::mobile::safe_rect(screen, physical_insets, ppp));
    }
}

fn format_zoom_percent(percent: f32) -> String {
    format!("{percent:.2}")
        .trim_end_matches('0')
        .trim_end_matches('.')
        .to_owned()
}

fn parse_zoom_percent(text: &str) -> Option<f32> {
    let text = text.trim().strip_suffix('%').unwrap_or(text.trim()).trim();
    let (whole, fraction) = text.split_once('.').unwrap_or((text, ""));
    if whole.is_empty()
        || !whole.bytes().all(|c| c.is_ascii_digit())
        || fraction.len() > 2
        || !fraction.bytes().all(|c| c.is_ascii_digit())
    {
        return None;
    }
    let percent: f32 = text.parse().ok()?;
    ZOOM_PERCENT.contains(&percent).then_some(percent)
}

fn clamp_zoom_percent(percent: f32) -> f32 {
    percent.clamp(*ZOOM_PERCENT.start(), *ZOOM_PERCENT.end())
}

fn chrome_drag(ui: &mut egui::Ui, rect: Rect) {
    if let Some(response) = chrome_drag_target(ui, rect) {
        window_frame::drag(ui.ctx(), &response);
    }
}

fn chrome_drag_target(ui: &mut egui::Ui, rect: Rect) -> Option<egui::Response> {
    let response = ui.interact(
        rect,
        ui.scope_id().with("window-drag"),
        egui::Sense::click_and_drag(),
    );
    let blocked_id = response.id.with("pressed-on-control");
    if ui.input(|i| i.pointer.primary_pressed()) {
        let hovered = ui
            .ctx()
            .interaction_snapshot(|snapshot| snapshot.hovered.clone());
        let blocked = hovered.iter().any(|&id| {
            id != response.id
                && ui
                    .ctx()
                    .read_response(id)
                    .is_some_and(|r| r.sense.is_focusable() && r.sense.senses_click())
        });
        ui.ctx()
            .data_mut(|data| data.insert_temp(blocked_id, blocked));
    }
    let blocked = ui
        .ctx()
        .data(|data| data.get_temp::<bool>(blocked_id).unwrap_or(false));
    (!blocked).then_some(response)
}

fn uv() -> Rect {
    Rect::from_min_max(egui::pos2(0., 0.), egui::pos2(1., 1.))
}

fn key_chord(key: Key, m: egui::Modifiers) -> String {
    let mut parts = Vec::new();
    if m.command {
        parts.push("Primary");
    }
    if cfg!(target_os = "macos") && m.ctrl {
        parts.push("Ctrl");
    }
    if m.alt {
        parts.push("Alt");
    }
    if m.shift {
        parts.push("Shift");
    }
    parts.push(key.name());
    parts.join("+")
}

fn thumbnail_range(len: usize, focus: usize, width: f32, spacing: f32) -> std::ops::Range<usize> {
    let count = (((width.max(0.) + spacing) / (THUMBNAIL_WIDTH + spacing)).floor() as usize)
        .max(1)
        .min(len);
    let first = focus.saturating_sub(count / 2).min(len - count);
    first..first + count
}

struct SpanCache {
    key: (usize, usize, bool, bool, bool, Vec2),
    span: (usize, usize),
}

enum NavigationStep {
    Spread,
    Page,
    Check,
}

fn is_layout_command(id: &str) -> bool {
    matches!(id, "single" | "spread" | "spread-left" | "spread-right")
}

fn width_limited(size: [u32; 2], monitor: Vec2) -> bool {
    if size.contains(&0) || monitor.x <= 0. || monitor.y <= 0. {
        return false;
    }
    let pair_width = size[0] as f64 * 2. * monitor.y as f64;
    let available_width = size[1] as f64 * monitor.x as f64;
    if crate::app::is_mobile() {
        pair_width > available_width
    } else {
        pair_width >= available_width
    }
}

fn adaptive_focus_span(
    focus: usize,
    len: usize,
    spread: bool,
    cover: bool,
    shifted: bool,
    single: impl Fn(usize) -> bool,
) -> (usize, usize) {
    if len == 0 || !spread || (cover && focus == 0) || single(focus) {
        return (focus, focus);
    }
    let mut offset = (0..focus)
        .rev()
        .find(|&i| (cover && i == 0) || single(i))
        .map_or(0, |i| i + 1);
    if shifted {
        if focus == offset {
            return (focus, focus);
        }
        offset += 1;
    }
    let first = offset + (focus - offset) / 2 * 2;
    let last = (first + 1).min(len - 1);
    (first, if single(last) { first } else { last })
}

#[cfg(test)]
fn next_page(focus_index: usize, len: usize, spread: bool, cover: bool, forward: bool) -> usize {
    if len == 0 {
        return 0;
    }
    let (left, right) = page_focus_span(focus_index, len, spread, cover);
    if forward {
        (right + 1) % len
    } else if left == 0 {
        len - 1
    } else {
        left - 1
    }
}

fn normalize_open_path(path: PathBuf) -> PathBuf {
    let path = crate::core::paths::simplified(std::path::absolute(&path).unwrap_or(path));
    if std::fs::symlink_metadata(&path).is_ok_and(|m| m.file_type().is_symlink()) {
        return path;
    }
    path.canonicalize()
        .ok()
        .and_then(|resolved| resolved.file_name().map(|name| path.with_file_name(name)))
        .unwrap_or(path)
}

fn refreshed_focus_index(old: &[PathBuf], focus_index: usize, new: &[PathBuf]) -> usize {
    if new.is_empty() {
        return 0;
    }
    let Some(focused_path) = old.get(focus_index) else {
        return 0;
    };
    new.iter()
        .position(|p| p == focused_path)
        .or_else(|| {
            new.iter()
                .position(|p| media::compare_file_names(p, focused_path).is_gt())
        })
        .unwrap_or(0)
}

fn shuffle_paths(files: &mut [PathBuf]) {
    use std::hash::BuildHasher;
    let previous = files.to_vec();
    let seed = std::collections::hash_map::RandomState::new();
    files.sort_by_cached_key(|path| seed.hash_one(path));
    if files.len() > 1 && files == previous {
        files.rotate_left(1);
    }
}

fn reconcile_random(previous: &[PathBuf], live: &[PathBuf]) -> Vec<PathBuf> {
    let live_set: HashSet<_> = live.iter().collect();
    let old_set: HashSet<_> = previous.iter().collect();
    let mut result: Vec<_> = previous
        .iter()
        .filter(|p| live_set.contains(p))
        .cloned()
        .collect();
    let mut added: Vec<_> = live
        .iter()
        .filter(|p| !old_set.contains(p))
        .cloned()
        .collect();
    shuffle_paths(&mut added);
    result.extend(added);
    result
}

#[cfg(test)]
fn page_focus_span(focus_index: usize, len: usize, spread: bool, cover: bool) -> (usize, usize) {
    if len == 0 || !spread || (cover && focus_index == 0) {
        return (focus_index, focus_index);
    }
    let offset = usize::from(cover);
    let first = offset + (focus_index - offset) / 2 * 2;
    (first, (first + 1).min(len - 1))
}

fn effective_keys(s: &Settings, id: &str) -> Vec<String> {
    if !command_supported(id) {
        return Vec::new();
    }
    let rows = s.keyboard_shortcuts.as_deref().unwrap_or_default();
    let mut keys: Vec<_> = rows
        .iter()
        .filter(|row| row.action == id)
        .map(|row| canonical_chord(&row.key))
        .collect();
    if cfg!(target_os = "macos")
        && id == "undo-trash"
        && keys.iter().any(|key| key == "Primary+Z")
        && !rows.iter().any(|row| row.key == "Ctrl+Z")
    {
        keys.push("Ctrl+Z".into());
    }
    keys
}

#[cfg(test)]
mod tests;

#[cfg(test)]
mod half_step_tests;

fn scroll_source(drag: bool) -> egui::scroll_area::ScrollSource {
    egui::scroll_area::ScrollSource {
        drag: if drag {
            egui::scroll_area::DragScroll::Always
        } else {
            egui::scroll_area::DragScroll::Never
        },
        ..Default::default()
    }
}
