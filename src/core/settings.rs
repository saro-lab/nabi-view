use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::ops::RangeInclusive;

const VERSION: u32 = 1;
pub(crate) const MAX_RECENT: usize = 500;
pub(crate) const RECENT_LIMIT: RangeInclusive<usize> = 1..=MAX_RECENT;
pub(crate) const TIME_MS: RangeInclusive<u32> = 100..=100_000;
pub(crate) const TIME_STEP_MS: u32 = 100;
pub(crate) const SMALL_IMAGE_PERCENT: RangeInclusive<u32> = 50..=2000;
pub(crate) const CACHE_IMAGE_LIMIT: RangeInclusive<usize> = 2..=10_000;
pub(crate) const CACHE_MEMORY_MB: RangeInclusive<u32> = 32..=4096;
pub(crate) const DISK_CACHE_MB: RangeInclusive<u32> = 32..=16_384;
pub(crate) const METADATA_FONT_SIZE: RangeInclusive<u32> = 10..=32;
pub(crate) const SORT_BY: &[&str] = &["natural", "name", "modified", "size"];
pub(crate) const VIEW_MODES: &[&str] = &["fit", "fill", "actual", "width", "height"];
pub(crate) const MAX_SHORTCUTS: usize = 256;
const MAX_SHORTCUT_TEXT: usize = 128;

fn default_sort_by() -> String {
    "natural".into()
}
fn default_checker() -> bool {
    true
}
fn default_controls_pinned() -> bool {
    true
}
fn default_open_tall_images_from_top() -> bool {
    true
}
fn default_metadata_font_size() -> u32 {
    12
}
fn default_disk_cache_enabled() -> bool {
    true
}
fn default_disk_cache_mb() -> u32 {
    if cfg!(any(target_os = "ios", target_os = "android")) {
        1024
    } else {
        2048
    }
}
fn default_recent_moves() -> usize {
    10
}
fn default_prefill_library() -> bool {
    true
}
fn default_slide() -> u32 {
    1000
}
fn default_delay() -> u32 {
    300
}
fn default_small_image() -> u32 {
    400
}
fn default_cache_image_limit() -> usize {
    1000
}
fn default_cache_memory_mb() -> u32 {
    2048
}
fn default_toast() -> u32 {
    1000
}
fn default_repeat() -> u32 {
    100
}
fn default_prevent_display_sleep() -> bool {
    true
}
fn default_cursor_hide() -> u32 {
    2000
}
fn default_orientation() -> String {
    "auto".into()
}
pub(crate) const ORIENTATIONS: &[&str] = &["auto", "portrait", "landscape"];
pub const MIN_WINDOW_SIZE: [f32; 2] = [560., 420.];
#[cfg(any(not(any(target_os = "ios", target_os = "android")), test))]
pub const DEFAULT_WINDOW_SIZE: [f32; 2] = [1080., 760.];

pub fn valid_window_size(size: [f32; 2]) -> bool {
    size.into_iter()
        .zip(MIN_WINDOW_SIZE)
        .all(|(value, min)| value.is_finite() && (min..=16_384.).contains(&value))
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct KeyboardShortcut {
    pub action: String,
    pub key: String,
}

pub(crate) const WHEEL_ACTIONS: &[&str] = &["page", "select-page", "zoom", "none"];
pub(crate) const DRAG_ACTIONS: &[&str] = &["window", "pan", "none"];
pub(crate) const CLICK_MENU: &str = "menu";
pub(crate) const MOUSE_NONE: &str = "none";

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct MouseSettings {
    pub wheel: String,
    pub primary_wheel: String,
    #[serde(default)]
    pub shift_wheel: String,
    pub reverse_wheel: bool,
    pub right_click: String,
    pub middle_click: String,
    pub double_click: String,
    pub back_button: String,
    pub forward_button: String,
    pub drag: String,
    pub primary_drag: String,
}

impl Default for MouseSettings {
    fn default() -> Self {
        Self {
            wheel: "page".into(),
            primary_wheel: "zoom".into(),
            shift_wheel: "select-page".into(),
            reverse_wheel: false,
            right_click: "open".into(),
            middle_click: CLICK_MENU.into(),
            double_click: "fullscreen".into(),
            back_button: "prev".into(),
            forward_button: "next".into(),
            drag: "pan".into(),
            primary_drag: MOUSE_NONE.into(),
        }
    }
}

pub(crate) fn valid_click_action(action: &str) -> bool {
    matches!(action, CLICK_MENU | MOUSE_NONE)
        || crate::core::commands::COMMANDS
            .iter()
            .any(|command| command.0 == action)
}

impl MouseSettings {
    pub(crate) fn normalize(&mut self) {
        let defaults = Self::default();
        if self.shift_wheel.is_empty() && self.primary_wheel == MOUSE_NONE {
            self.primary_wheel = "page".into();
        }
        for (value, default, allowed) in [
            (&mut self.wheel, defaults.wheel, WHEEL_ACTIONS),
            (
                &mut self.primary_wheel,
                defaults.primary_wheel,
                WHEEL_ACTIONS,
            ),
            (&mut self.shift_wheel, defaults.shift_wheel, WHEEL_ACTIONS),
            (&mut self.drag, defaults.drag, DRAG_ACTIONS),
            (&mut self.primary_drag, defaults.primary_drag, DRAG_ACTIONS),
        ] {
            if !allowed.contains(&value.as_str()) {
                *value = default;
            }
        }
        for (value, default) in [
            (&mut self.right_click, defaults.right_click),
            (&mut self.middle_click, defaults.middle_click),
            (&mut self.double_click, defaults.double_click),
            (&mut self.back_button, defaults.back_button),
            (&mut self.forward_button, defaults.forward_button),
        ] {
            if value == "recent" {
                *value = "open".into();
            } else if !valid_click_action(value) {
                *value = default;
            }
        }
    }

    pub(crate) fn is_valid(&self) -> bool {
        let mut normalized = self.clone();
        normalized.normalize();
        normalized == *self
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct TouchSettings {
    pub swipe_navigation: bool,
    pub pinch_zoom: bool,
    pub one_finger_pan: bool,
    pub two_finger_pan: bool,
    pub double_tap: String,
    pub long_press: String,
}

impl Default for TouchSettings {
    fn default() -> Self {
        Self {
            swipe_navigation: true,
            pinch_zoom: true,
            one_finger_pan: true,
            two_finger_pan: true,
            double_tap: "fullscreen".into(),
            long_press: CLICK_MENU.into(),
        }
    }
}

pub(crate) fn valid_touch_action(action: &str) -> bool {
    valid_click_action(action) && crate::core::commands::mobile_supported(action)
}

impl TouchSettings {
    pub(crate) fn normalize(&mut self) {
        let defaults = Self::default();
        for (value, default) in [
            (&mut self.double_tap, defaults.double_tap),
            (&mut self.long_press, defaults.long_press),
        ] {
            if value == "recent" {
                *value = "open".into();
            } else if !valid_touch_action(value) {
                *value = default;
            }
        }
    }

    pub(crate) fn is_valid(&self) -> bool {
        valid_touch_action(&self.double_tap) && valid_touch_action(&self.long_press)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Settings {
    pub schema_version: u32,
    #[serde(default)]
    pub language: crate::i18n::Language,
    #[serde(default = "default_prevent_display_sleep")]
    pub prevent_display_sleep: bool,
    #[serde(default = "default_cursor_hide")]
    pub cursor_hide_ms: u32,
    pub spread: bool,
    pub rtl: bool,
    pub cover: bool,
    #[serde(default)]
    pub blackout_other_monitors: bool,
    #[serde(default)]
    pub flip_horizontal: bool,
    #[serde(default)]
    pub flip_vertical: bool,
    #[serde(default)]
    pub rotation_quarter_turns: u8,
    #[serde(default = "default_controls_pinned")]
    pub controls_pinned: bool,
    #[serde(default)]
    pub show_thumbnails: bool,
    #[serde(default)]
    pub show_videos: bool,
    pub view_mode: String,
    #[serde(default = "default_open_tall_images_from_top")]
    pub open_tall_images_from_top: bool,
    #[serde(default = "default_sort_by")]
    pub sort_by: String,
    #[serde(default)]
    pub sort_descending: bool,
    #[serde(default)]
    pub background_rgb: [u8; 3],
    #[serde(default = "default_checker")]
    pub transparency_checker: bool,
    #[serde(default = "default_metadata_font_size")]
    pub metadata_font_size: u32,
    #[serde(default)]
    pub reduce_motion: bool,
    #[serde(default = "default_disk_cache_enabled")]
    pub disk_cache_enabled: bool,
    #[serde(default = "default_disk_cache_mb")]
    pub disk_cache_mb: u32,
    #[serde(default = "default_orientation")]
    pub orientation: String,
    #[serde(default = "default_slide")]
    pub slide_ms: u32,
    #[serde(default = "default_delay")]
    pub key_delay_ms: u32,
    #[serde(default = "default_repeat")]
    pub key_repeat_ms: u32,
    #[serde(default = "default_toast")]
    pub toast_ms: u32,
    #[serde(default = "default_small_image")]
    pub small_image_percent: u32,
    #[serde(default = "default_cache_image_limit")]
    pub cache_image_limit: usize,
    #[serde(default = "default_cache_memory_mb")]
    pub cache_memory_mb: u32,
    pub remember_recent: bool,
    pub recent_limit: usize,
    #[serde(default = "default_prefill_library")]
    pub prefill_library: bool,
    #[serde(default = "default_recent_moves")]
    pub recent_move_limit: usize,
    #[serde(default)]
    pub mouse: MouseSettings,
    #[serde(default)]
    pub touch: TouchSettings,
    pub shortcuts: BTreeMap<String, String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub keyboard_shortcuts: Option<Vec<KeyboardShortcut>>,
    #[serde(default)]
    pub close_all_shortcut_migrated: bool,
    #[serde(default)]
    pub help_shortcut_migrated: bool,
    #[serde(default)]
    pub slideshow_shortcuts_migrated: bool,
    #[serde(default)]
    pub trash_shortcut_migrated: bool,
    #[serde(default)]
    pub move_shortcut_migrated: bool,
    #[serde(default)]
    pub settings_shortcut_migrated: bool,
    #[serde(default)]
    pub bookmark_shortcut_migrated: bool,
    #[serde(default)]
    pub select_all_migrated: bool,
    #[serde(default)]
    pub single_step_shortcuts_migrated: bool,
    #[serde(default)]
    pub transform_shortcuts_migrated: bool,
    #[serde(default)]
    pub transform_rty_shortcuts_migrated: bool,
    #[serde(default)]
    pub vertical_scroll_shortcuts_migrated: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            schema_version: VERSION,
            language: Default::default(),
            prevent_display_sleep: default_prevent_display_sleep(),
            cursor_hide_ms: default_cursor_hide(),
            spread: false,
            rtl: false,
            cover: false,
            blackout_other_monitors: false,
            flip_horizontal: false,
            flip_vertical: false,
            rotation_quarter_turns: 0,
            controls_pinned: default_controls_pinned(),
            show_thumbnails: false,
            show_videos: false,
            view_mode: "fit".into(),
            open_tall_images_from_top: default_open_tall_images_from_top(),
            sort_by: default_sort_by(),
            sort_descending: false,
            background_rgb: [0, 0, 0],
            transparency_checker: default_checker(),
            metadata_font_size: default_metadata_font_size(),
            reduce_motion: false,
            disk_cache_enabled: default_disk_cache_enabled(),
            disk_cache_mb: default_disk_cache_mb(),
            orientation: default_orientation(),
            slide_ms: default_slide(),
            key_delay_ms: default_delay(),
            key_repeat_ms: default_repeat(),
            toast_ms: default_toast(),
            small_image_percent: default_small_image(),
            cache_image_limit: default_cache_image_limit(),
            cache_memory_mb: default_cache_memory_mb(),
            remember_recent: true,
            recent_limit: 50,
            prefill_library: default_prefill_library(),
            recent_move_limit: default_recent_moves(),
            mouse: MouseSettings::default(),
            touch: TouchSettings::default(),
            shortcuts: BTreeMap::new(),
            keyboard_shortcuts: Some(crate::core::commands::default_shortcut_rows()),
            close_all_shortcut_migrated: true,
            help_shortcut_migrated: true,
            slideshow_shortcuts_migrated: true,
            trash_shortcut_migrated: true,
            move_shortcut_migrated: true,
            settings_shortcut_migrated: true,
            bookmark_shortcut_migrated: true,
            select_all_migrated: true,
            single_step_shortcuts_migrated: true,
            transform_shortcuts_migrated: true,
            transform_rty_shortcuts_migrated: true,
            vertical_scroll_shortcuts_migrated: true,
        }
    }
}

const SETTINGS_CTRL_S: &str = "Ctrl+S";

fn is_settings_ctrl_s(row: &KeyboardShortcut) -> bool {
    row.action == "settings" && row.key == SETTINGS_CTRL_S
}

impl Settings {
    pub(crate) fn normalize(&mut self) {
        self.mouse.normalize();
        self.touch.normalize();
        if self.keyboard_shortcuts.is_none() {
            self.keyboard_shortcuts = Some(
                self.shortcuts
                    .iter()
                    .filter(|(action, key)| {
                        !key.is_empty() && !matches!(action.as_str(), "sample" | "strip")
                    })
                    .map(|(action, key)| KeyboardShortcut {
                        action: action.clone(),
                        key: key.clone(),
                    })
                    .collect(),
            );
        }
        if let Some(rows) = &mut self.keyboard_shortcuts {
            if let Some(index) = rows
                .iter()
                .position(|row| row.action == "close-window" && row.key == "Escape")
            {
                let mut escape = rows.remove(index);
                escape.action = "clear-selection".into();
                // Keep older default lists recognizable by the migrations below.
                let at = rows
                    .iter()
                    .rposition(|row| matches!(row.action.as_str(), "check" | "select-all"))
                    .map_or(index, |i| i + 1);
                rows.insert(at, escape);
            }
            if let Some(at) = rows.windows(3).position(|r| {
                r[0].action == "open"
                    && r[0].key == "Primary+O"
                    && r[1].action == "folder"
                    && r[1].key == "Primary+Shift+O"
                    && r[2].action == "recent"
                    && r[2].key == "Primary+Alt+Shift+O"
            }) {
                rows.swap(at + 1, at + 2);
            }
            for row in rows {
                if row.action == "help" {
                    row.action = "about".into();
                } else if row.action == "recent" {
                    row.action = "open".into();
                }
            }
        }
        self.shortcuts.clear();
        let mut current_defaults = crate::core::commands::default_shortcut_rows_for(
            self.vertical_scroll_shortcuts_migrated,
        );
        if !self.select_all_migrated {
            current_defaults.retain(|row| row.action != "select-all");
        }
        if !self.transform_shortcuts_migrated {
            current_defaults.retain(|row| row.action != "rotate-right");
            for row in &mut current_defaults {
                match row.action.as_str() {
                    "flip-horizontal" => row.key = "R".into(),
                    "flip-vertical" => row.key = "T".into(),
                    _ => {}
                }
            }
        } else if !self.transform_rty_shortcuts_migrated {
            for row in &mut current_defaults {
                match row.action.as_str() {
                    "rotate-right" => row.key = "T".into(),
                    "flip-horizontal" => row.key = "Y".into(),
                    "flip-vertical" => row.key = "U".into(),
                    _ => {}
                }
            }
        }
        if !self.single_step_shortcuts_migrated {
            current_defaults
                .retain(|row| !matches!(row.action.as_str(), "page-prev" | "page-next"));
        }
        if !self.move_shortcut_migrated {
            current_defaults.retain(|row| row.action != "move");
        }
        if !self.settings_shortcut_migrated {
            current_defaults.retain(|row| !is_settings_ctrl_s(row));
        }
        if !self.bookmark_shortcut_migrated {
            current_defaults.retain(|row| row.action != "bookmark");
        }
        let mut defaults = current_defaults.clone();
        if !self.trash_shortcut_migrated {
            for row in &mut defaults {
                if row.action == "trash" && row.key == "Primary+E" {
                    row.key = "Primary+S".into();
                }
            }
        }
        let previous_defaults: Vec<_> = defaults
            .iter()
            .filter(|r| {
                self.slideshow_shortcuts_migrated
                    || !matches!(
                        r.action.as_str(),
                        "slideshow-decrease" | "slideshow-increase"
                    )
            })
            .cloned()
            .collect();
        if !self.help_shortcut_migrated {
            for without_close_all in [false, true] {
                if without_close_all && self.close_all_shortcut_migrated {
                    continue;
                }
                let upgraded: Vec<_> = previous_defaults
                    .iter()
                    .filter(|r| !without_close_all || r.action != "close-all")
                    .cloned()
                    .collect();
                let previous: Vec<_> = upgraded
                    .iter()
                    .filter(|r| r.action != "about")
                    .cloned()
                    .collect();
                if self.keyboard_shortcuts.as_ref() == Some(&previous) {
                    self.keyboard_shortcuts = Some(upgraded);
                    break;
                }
            }
            self.help_shortcut_migrated = true;
        }
        if !self.close_all_shortcut_migrated {
            let previous: Vec<_> = previous_defaults
                .iter()
                .filter(|r| r.action != "close-all")
                .cloned()
                .collect();
            if self.keyboard_shortcuts.as_ref() == Some(&previous) {
                self.keyboard_shortcuts = Some(previous_defaults.clone());
            }
            self.close_all_shortcut_migrated = true;
        }
        if !self.slideshow_shortcuts_migrated {
            if self.keyboard_shortcuts.as_ref() == Some(&previous_defaults) {
                self.keyboard_shortcuts = Some(defaults.clone());
            }
            self.slideshow_shortcuts_migrated = true;
        }
        if !self.trash_shortcut_migrated {
            if self.keyboard_shortcuts.as_ref() == Some(&defaults) {
                self.keyboard_shortcuts = Some(current_defaults);
            }
            self.trash_shortcut_migrated = true;
        }
        if !self.move_shortcut_migrated {
            if !crate::core::NATIVE_MOBILE
                && let Some(rows) = &mut self.keyboard_shortcuts
                && !rows.is_empty()
                && !rows
                    .iter()
                    .any(|row| row.action == "move" || row.key == "M")
            {
                rows.push(KeyboardShortcut {
                    action: "move".into(),
                    key: "M".into(),
                });
            }
            self.move_shortcut_migrated = true;
        }
        if !self.settings_shortcut_migrated {
            let chord = crate::core::commands::canonical_chord(SETTINGS_CTRL_S);
            if let Some(rows) = &mut self.keyboard_shortcuts
                && !rows.is_empty()
                && !rows
                    .iter()
                    .any(|row| crate::core::commands::canonical_chord(&row.key) == chord)
            {
                let at = rows
                    .iter()
                    .rposition(|row| row.action == "settings")
                    .map_or(rows.len(), |index| index + 1);
                rows.insert(
                    at,
                    KeyboardShortcut {
                        action: "settings".into(),
                        key: SETTINGS_CTRL_S.into(),
                    },
                );
            }
            self.settings_shortcut_migrated = true;
        }
        if !self.bookmark_shortcut_migrated {
            if !crate::core::NATIVE_MOBILE
                && let Some(rows) = &mut self.keyboard_shortcuts
                && !rows.is_empty()
                && !rows
                    .iter()
                    .any(|row| row.action == "bookmark" || row.key == "B")
            {
                let at = rows
                    .iter()
                    .rposition(|row| matches!(row.action.as_str(), "open" | "folder"))
                    .map_or(rows.len(), |index| index + 1);
                rows.insert(
                    at,
                    KeyboardShortcut {
                        action: "bookmark".into(),
                        key: "B".into(),
                    },
                );
            }
            self.bookmark_shortcut_migrated = true;
        }
        if !self.single_step_shortcuts_migrated {
            if let Some(rows) = &mut self.keyboard_shortcuts
                && !rows.is_empty()
            {
                for action in ["page-prev", "page-next"] {
                    if rows.iter().any(|row| row.action == action) {
                        continue;
                    }
                    for row in crate::core::commands::default_shortcut_rows()
                        .into_iter()
                        .filter(|row| row.action == action)
                    {
                        let chord = crate::core::commands::canonical_chord(&row.key);
                        if rows.len() < MAX_SHORTCUTS
                            && !rows.iter().any(|existing| {
                                crate::core::commands::canonical_chord(&existing.key) == chord
                            })
                        {
                            let at = rows
                                .iter()
                                .rposition(|row| {
                                    matches!(
                                        row.action.as_str(),
                                        "next" | "page-prev" | "page-next"
                                    )
                                })
                                .map_or(rows.len(), |index| index + 1);
                            rows.insert(at, row);
                        }
                    }
                }
            }
            self.single_step_shortcuts_migrated = true;
        }
        if !self.transform_shortcuts_migrated || !self.transform_rty_shortcuts_migrated {
            let mut complete = true;
            if let Some(rows) = &mut self.keyboard_shortcuts
                && !rows.is_empty()
            {
                let defaults = crate::core::commands::default_shortcut_rows_for(
                    self.vertical_scroll_shortcuts_migrated,
                );
                let mut previous = defaults.clone();
                if !self.transform_shortcuts_migrated {
                    previous.retain(|row| row.action != "rotate-right");
                    for row in &mut previous {
                        match row.action.as_str() {
                            "flip-horizontal" => row.key = "R".into(),
                            "flip-vertical" => row.key = "T".into(),
                            _ => {}
                        }
                    }
                } else {
                    for row in &mut previous {
                        match row.action.as_str() {
                            "rotate-right" => row.key = "T".into(),
                            "flip-horizontal" => row.key = "Y".into(),
                            "flip-vertical" => row.key = "U".into(),
                            _ => {}
                        }
                    }
                }
                if *rows == previous {
                    *rows = defaults;
                } else {
                    let mut upgraded = rows.clone();
                    upgraded.retain(|row| {
                        !matches!(row.key.as_str(), "R" | "T" | "Y")
                            && !(row.action == "flip-vertical" && row.key == "U")
                    });
                    upgraded.extend(defaults.into_iter().filter(|row| {
                        matches!(
                            row.action.as_str(),
                            "rotate-right" | "flip-horizontal" | "flip-vertical"
                        )
                    }));
                    if upgraded.len() <= MAX_SHORTCUTS {
                        *rows = upgraded;
                    } else {
                        complete = false;
                    }
                }
            }
            if complete {
                self.transform_shortcuts_migrated = true;
                self.transform_rty_shortcuts_migrated = true;
            }
        }
        if !self.select_all_migrated {
            if let Some(rows) = &mut self.keyboard_shortcuts
                && !rows.is_empty()
                && rows.len() < MAX_SHORTCUTS
                && !rows.iter().any(|row| {
                    row.action == "select-all"
                        || crate::core::commands::canonical_chord(&row.key) == "Primary+A"
                })
            {
                let at = rows
                    .iter()
                    .position(|row| row.action == "check")
                    .map_or(rows.len(), |i| i + 1);
                rows.insert(
                    at,
                    KeyboardShortcut {
                        action: "select-all".into(),
                        key: "Primary+A".into(),
                    },
                );
            }
            self.select_all_migrated = true;
        }
        if !self.vertical_scroll_shortcuts_migrated {
            if let Some(rows) = &mut self.keyboard_shortcuts
                && !rows.is_empty()
            {
                let defaults = crate::core::commands::default_shortcut_rows();
                if *rows == crate::core::commands::default_shortcut_rows_for(false) {
                    *rows = defaults;
                } else {
                    for row in defaults
                        .into_iter()
                        .filter(|row| row.action.starts_with("scroll-image-"))
                    {
                        if rows.iter().any(|existing| existing.action == row.action) {
                            continue;
                        }
                        match rows.iter().position(|existing| existing.key == row.key) {
                            Some(index)
                                if matches!(
                                    (rows[index].action.as_str(), row.key.as_str()),
                                    ("first", "Home") | ("last", "End")
                                ) =>
                            {
                                rows[index] = row;
                            }
                            None if rows.len() < MAX_SHORTCUTS => rows.push(row),
                            _ => {}
                        }
                    }
                }
            }
            self.vertical_scroll_shortcuts_migrated = true;
        }
    }

    pub(crate) fn validate(&self) -> Result<(), String> {
        if self.rotation_quarter_turns > 3 {
            return Err("Image rotation must be 0, 90, 180 or 270 degrees.".into());
        }
        if !SMALL_IMAGE_PERCENT.contains(&self.small_image_percent) {
            return Err("Small image maximum size must be 50–2000%.".into());
        }
        if !CACHE_IMAGE_LIMIT.contains(&self.cache_image_limit) {
            return Err("Cache image limit must be 2–10000.".into());
        }
        if !CACHE_MEMORY_MB.contains(&self.cache_memory_mb) {
            return Err("Cache memory limit must be 32–4096 MiB.".into());
        }
        if self.schema_version != VERSION {
            return Err(format!(
                "Unsupported settings version ({}).",
                self.schema_version
            ));
        }
        if !SORT_BY.contains(&self.sort_by.as_str()) {
            return Err("Invalid image sort order.".into());
        }
        if !METADATA_FONT_SIZE.contains(&self.metadata_font_size) {
            return Err("Metadata font size must be 10–32 points.".into());
        }
        if !DISK_CACHE_MB.contains(&self.disk_cache_mb) {
            return Err("Disk cache limit must be 32–16384 MiB.".into());
        }
        if !VIEW_MODES.contains(&self.view_mode.as_str()) {
            return Err("Invalid image fit mode.".into());
        }
        if !ORIENTATIONS.contains(&self.orientation.as_str()) {
            return Err("Invalid screen orientation.".into());
        }
        if [
            self.slide_ms,
            self.key_delay_ms,
            self.key_repeat_ms,
            self.toast_ms,
            self.cursor_hide_ms,
        ]
        .iter()
        .any(|ms| !TIME_MS.contains(ms))
        {
            return Err("Time settings must be 0.1–100.0 seconds.".into());
        }
        if !RECENT_LIMIT.contains(&self.recent_move_limit) {
            return Err(format!("Recent move limit must be 1–{MAX_RECENT}."));
        }
        if !RECENT_LIMIT.contains(&self.recent_limit) {
            return Err(format!("Recent item limit must be 1–{MAX_RECENT}."));
        }
        if !self.mouse.is_valid() {
            return Err("Invalid mouse settings.".into());
        }
        if !self.touch.is_valid() {
            return Err("Invalid touch settings.".into());
        }
        let text_ok =
            |text: &str| text.len() <= MAX_SHORTCUT_TEXT && !text.chars().any(char::is_control);
        let legacy_ok = self.shortcuts.len() <= MAX_SHORTCUTS
            && self
                .shortcuts
                .iter()
                .all(|(id, chord)| !id.is_empty() && text_ok(id) && text_ok(chord));
        let rows_ok = self.keyboard_shortcuts.as_ref().is_none_or(|rows| {
            rows.len() <= MAX_SHORTCUTS
                && rows.iter().all(|row| {
                    !row.action.is_empty()
                        && !row.key.is_empty()
                        && text_ok(&row.action)
                        && text_ok(&row.key)
                })
        });
        if !legacy_ok || !rows_ok {
            return Err("Invalid shortcut settings format.".into());
        }
        crate::core::commands::validate_keys(self)
    }

    pub(crate) fn merge_changes(&mut self, before: &Self, after: &Self) {
        macro_rules! merge {
            ($($field:ident),+) => {
                $(if before.$field != after.$field {
                    self.$field.clone_from(&after.$field);
                })+
            };
        }
        merge!(
            language,
            prevent_display_sleep,
            cursor_hide_ms,
            spread,
            rtl,
            cover,
            blackout_other_monitors,
            flip_horizontal,
            flip_vertical,
            rotation_quarter_turns,
            controls_pinned,
            show_thumbnails,
            show_videos,
            view_mode,
            open_tall_images_from_top,
            sort_by,
            sort_descending,
            background_rgb,
            transparency_checker,
            metadata_font_size,
            reduce_motion,
            disk_cache_enabled,
            disk_cache_mb,
            orientation,
            slide_ms,
            key_delay_ms,
            key_repeat_ms,
            toast_ms,
            small_image_percent,
            cache_image_limit,
            cache_memory_mb,
            remember_recent,
            recent_limit,
            prefill_library,
            recent_move_limit,
            mouse,
            touch,
            keyboard_shortcuts
        );
        for (command, chord) in &after.shortcuts {
            if before.shortcuts.get(command) != Some(chord) {
                self.shortcuts.insert(command.clone(), chord.clone());
            }
        }
        for command in before.shortcuts.keys() {
            if !after.shortcuts.contains_key(command) {
                self.shortcuts.remove(command);
            }
        }
    }
}
