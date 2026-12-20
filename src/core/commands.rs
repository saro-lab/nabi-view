use crate::{
    core::settings::{KeyboardShortcut, Settings},
    i18n::tr,
};
use std::collections::HashMap;
pub(crate) const COMMANDS: &[(&str, &str, &str)] = &[
    ("metadata", "image-metadata", "Tab"),
    ("ai-workflow", "ai-info", ""),
    ("new-window", "new-window", ""),
    ("close-window", "close-window", "Primary+W"),
    ("close-all", "close-all-windows", "Primary+Q"),
    ("minimize", "minimize", ""),
    ("maximize", "maximize-restore", ""),
    ("open", "open", "Primary+O"),
    ("open-image", "open-image", ""),
    ("folder", "open-folder", "Primary+Shift+O"),
    ("bookmark", "add-bookmark", "B"),
    ("reveal", "reveal-in-file-manager", "L"),
    ("prev", "previous-page-or-spread", "Left"),
    ("next", "next-page-or-spread", "Right"),
    ("page-prev", "move-back-one-page", "Alt+Left"),
    ("page-next", "move-forward-one-page", "Alt+Right"),
    ("check", "toggle-checks", "Space"),
    ("select-all", "select-all", "Primary+A"),
    ("clear-selection", "clear-selection", "Escape"),
    ("check-prev", "check-and-go-to-previous", "Shift+Left"),
    ("check-next", "check-and-go-to-next", "Shift+Right"),
    ("move", "move-images", "M"),
    ("convert-images", "convert-images", ""),
    ("normalize-names", "normalize-names", ""),
    ("trash", "move-to-trash", "Delete"),
    ("undo-trash", "undo", "Primary+Z"),
    ("first", "first-page", "W"),
    ("last", "last-page", "S"),
    ("scroll-image-up", "scroll-image-up", "Up"),
    ("scroll-image-down", "scroll-image-down", "Down"),
    ("scroll-image-page-up", "scroll-image-page-up", "PageUp"),
    (
        "scroll-image-page-down",
        "scroll-image-page-down",
        "PageDown",
    ),
    ("scroll-image-top", "scroll-image-top", "Home"),
    ("scroll-image-bottom", "scroll-image-bottom", "End"),
    ("spread", "toggle-two-page-view", ""),
    ("single", "single-page-view", "P"),
    ("spread-left", "spread-left", "OpenBracket"),
    ("spread-right", "spread-right", "CloseBracket"),
    ("rotate-right", "rotate-right", "R"),
    ("rotate-left", "rotate-left", ""),
    ("flip-horizontal", "flip-horizontally", "T"),
    ("flip-vertical", "flip-vertically", "Y"),
    ("slideshow", "slideshow", "Q"),
    (
        "slideshow-decrease",
        "decrease-slideshow-interval-by-0-1-s",
        "Comma",
    ),
    (
        "slideshow-increase",
        "increase-slideshow-interval-by-0-1-s",
        "Period",
    ),
    ("random", "random-order", ""),
    ("width", "fit-width", ""),
    ("height", "fit-height", ""),
    ("rtl", "reverse-reading-direction", ""),
    ("cover", "show-first-page-alone", ""),
    ("fit", "fit-entire-image", "0"),
    ("fill", "fill-viewer", ""),
    ("actual", "actual-size-100", "1"),
    ("in", "zoom-in", "Equals"),
    ("out", "zoom-out", "Minus"),
    ("fullscreen", "toggle-full-screen", "Primary+Enter"),
    ("chrome", "pin-controls", "H"),
    ("settings", "settings", "Primary+Comma"),
    ("about", "about", "F1"),
    ("remember", "remember-recent-items", ""),
    ("clear", "clear-recent-items", ""),
    ("export", "export-settings", ""),
    ("import", "import-settings", ""),
    ("licenses", "open-source-licenses", ""),
    ("share", "share", ""),
    ("orientation", "screen-orientation", ""),
    ("orientation-auto", "orientation-auto", ""),
    ("orientation-portrait", "orientation-portrait", ""),
    ("orientation-landscape", "orientation-landscape", ""),
];

pub(crate) const DEFAULT_ALTERNATE_SHORTCUTS: &[(&str, &str)] = &[
    ("open", "Primary+Alt+Shift+O"),
    ("prev", "A"),
    ("next", "D"),
    ("page-prev", "Alt+A"),
    ("page-next", "Alt+D"),
    ("check-prev", "Shift+A"),
    ("check-next", "Shift+D"),
    ("trash", "Backspace"),
    ("trash", "Primary+E"),
    ("fullscreen", "F"),
    ("metadata", "I"),
    ("settings", "Ctrl+S"),
];

pub(crate) fn default_shortcut_rows() -> Vec<KeyboardShortcut> {
    default_shortcut_rows_for(true)
}

pub(crate) fn default_shortcut_rows_for(vertical_scroll: bool) -> Vec<KeyboardShortcut> {
    let mut rows = Vec::new();
    for &(action, _, primary) in COMMANDS {
        if crate::core::NATIVE_MOBILE && !mobile_supported(action) {
            continue;
        }
        if !vertical_scroll {
            if action.starts_with("scroll-image-") {
                continue;
            }
            let key = match action {
                "first" => Some("Home"),
                "last" => Some("End"),
                _ => None,
            };
            if let Some(key) = key {
                rows.push(KeyboardShortcut {
                    action: action.into(),
                    key: key.into(),
                });
            }
        }
        if !primary.is_empty() {
            rows.push(KeyboardShortcut {
                action: action.into(),
                key: primary.into(),
            });
        }
        for &(id, key) in DEFAULT_ALTERNATE_SHORTCUTS {
            if id == action {
                rows.push(KeyboardShortcut {
                    action: action.into(),
                    key: key.into(),
                });
            }
        }
    }
    rows
}
pub(crate) fn canonical_chord(chord: &str) -> String {
    canonical_chord_for_platform(chord, cfg!(target_os = "macos"))
}
pub(crate) fn canonical_chord_for_platform(chord: &str, macos: bool) -> String {
    if !macos {
        let rest = chord.strip_prefix("Primary+").unwrap_or(chord);
        if let Some(rest) = rest.strip_prefix("Ctrl+") {
            return format!("Primary+{rest}");
        }
    }
    chord.to_owned()
}
pub(crate) fn shortcut_label(chord: &str) -> String {
    shortcut_label_for_platform(chord, cfg!(target_os = "macos"))
}
pub(crate) fn shortcut_label_for_platform(chord: &str, macos: bool) -> String {
    let canonical = canonical_chord_for_platform(chord, macos);
    let parts: Vec<_> = canonical.split('+').collect();
    let key_label: fn(&str) -> &str = |part| match part {
        "Primary" => "Ctrl",
        "OpenBracket" => "[",
        "CloseBracket" => "]",
        "Comma" => ",",
        "Period" => ".",
        "Minus" => "−",
        "Plus" => "+",
        "Equals" => "=",
        "Left" => "←",
        "Right" => "→",
        "Up" => "↑",
        "Down" => "↓",
        "Escape" => "Esc",
        _ => part,
    };
    if macos {
        let modifiers: String = [
            ("Ctrl", "⌃"),
            ("Alt", "⌥"),
            ("Shift", "⇧"),
            ("Primary", "⌘"),
        ]
        .into_iter()
        .filter(|(name, _)| parts.contains(name))
        .map(|(_, symbol)| symbol)
        .collect();
        let key = parts
            .into_iter()
            .filter(|part| !matches!(*part, "Primary" | "Ctrl" | "Alt" | "Shift"))
            .map(key_label)
            .collect::<Vec<_>>()
            .join("+");
        if modifiers.is_empty() {
            key
        } else if key.is_empty() {
            modifiers
        } else {
            format!("{modifiers}{key}")
        }
    } else {
        parts
            .into_iter()
            .map(key_label)
            .collect::<Vec<_>>()
            .join("+")
    }
}
pub(crate) fn validate_keys(s: &Settings) -> Result<(), String> {
    validate_keys_for_platform(s, cfg!(target_os = "macos"))
}
pub(crate) fn validate_keys_for_platform(s: &Settings, macos: bool) -> Result<(), String> {
    // Validate editor rows as entered. Only legacy maps need conversion here.
    let mut legacy;
    let rows = if let Some(rows) = &s.keyboard_shortcuts {
        rows.as_slice()
    } else {
        legacy = s.clone();
        legacy.normalize();
        legacy.keyboard_shortcuts.as_deref().unwrap_or_default()
    };
    if rows.len() > crate::core::settings::MAX_SHORTCUTS {
        return Err(tr("a-maximum-of-256-shortcuts-can-be-registered").into());
    }
    let mut assigned = HashMap::new();
    for row in rows {
        let Some(&(_, label, _)) = COMMANDS.iter().find(|c| c.0 == row.action) else {
            return Err(format!("Unknown shortcut command: {}", row.action));
        };
        validate_chord(&row.action, &row.key)?;
        if let Some(other) = assigned.insert(canonical_chord_for_platform(&row.key, macos), label) {
            return Err(format!(
                "{} conflicts: {} / {}.",
                shortcut_label_for_platform(&row.key, macos),
                tr(other),
                tr(label)
            ));
        }
    }
    Ok(())
}
pub(crate) fn validate_chord(id: &str, chord: &str) -> Result<(), String> {
    let mut rest = chord;
    for modifier in ["Primary+", "Ctrl+", "Alt+", "Shift+"] {
        rest = rest.strip_prefix(modifier).unwrap_or(rest);
    }
    if !KEY_NAMES.contains(&rest)
        || (rest == "Escape" && (id != "clear-selection" || chord != "Escape"))
    {
        return Err(format!(
            "Invalid or reserved shortcut: {}",
            shortcut_label(chord)
        ));
    }
    Ok(())
}
pub(crate) fn modifier_key_name(name: &str) -> bool {
    matches!(
        name,
        "AltLeft"
            | "AltRight"
            | "ControlLeft"
            | "ControlRight"
            | "ShiftLeft"
            | "ShiftRight"
            | "SuperLeft"
            | "SuperRight"
            | "Fn"
    )
}
const KEY_NAMES: &[&str] = &[
    "AudioVolumeDown",
    "AudioVolumeMute",
    "AudioVolumeUp",
    "BrowserBack",
    "BrowserFavorites",
    "BrowserForward",
    "BrowserHome",
    "BrowserRefresh",
    "BrowserSearch",
    "BrowserStop",
    "CapsLock",
    "Clear",
    "Eject",
    "Help",
    "IntlBackslash",
    "LaunchApp1",
    "LaunchApp2",
    "LaunchMail",
    "MediaPlayPause",
    "MediaStop",
    "MediaTrackNext",
    "MediaTrackPrevious",
    "Menu",
    "NumLock",
    "Pause",
    "Power",
    "PrintScreen",
    "ScrollLock",
    "Sleep",
    "Down",
    "Left",
    "Right",
    "Up",
    "Escape",
    "Tab",
    "Backspace",
    "Enter",
    "Insert",
    "Delete",
    "Home",
    "End",
    "PageUp",
    "PageDown",
    "Copy",
    "Cut",
    "Paste",
    "Space",
    "Colon",
    "Comma",
    "Minus",
    "Period",
    "Plus",
    "Equals",
    "Semicolon",
    "Backslash",
    "Slash",
    "Pipe",
    "Questionmark",
    "Exclamationmark",
    "OpenBracket",
    "CloseBracket",
    "OpenCurlyBracket",
    "CloseCurlyBracket",
    "Backtick",
    "Quote",
    "0",
    "1",
    "2",
    "3",
    "4",
    "5",
    "6",
    "7",
    "8",
    "9",
    "A",
    "B",
    "C",
    "D",
    "E",
    "F",
    "G",
    "H",
    "I",
    "J",
    "K",
    "L",
    "M",
    "N",
    "O",
    "P",
    "Q",
    "R",
    "S",
    "T",
    "U",
    "V",
    "W",
    "X",
    "Y",
    "Z",
    "F1",
    "F2",
    "F3",
    "F4",
    "F5",
    "F6",
    "F7",
    "F8",
    "F9",
    "F10",
    "F11",
    "F12",
    "F13",
    "F14",
    "F15",
    "F16",
    "F17",
    "F18",
    "F19",
    "F20",
    "F21",
    "F22",
    "F23",
    "F24",
    "F25",
    "F26",
    "F27",
    "F28",
    "F29",
    "F30",
    "F31",
    "F32",
    "F33",
    "F34",
    "F35",
];

pub(crate) fn mobile_supported(command: &str) -> bool {
    !matches!(
        command,
        "new-window"
            | "reveal"
            | "move"
            | "normalize-names"
            | "close-window"
            | "close-all"
            | "minimize"
            | "maximize"
            | "chrome"
    )
}

pub(crate) fn mobile_only(command: &str) -> bool {
    matches!(
        command,
        "share"
            | "orientation"
            | "orientation-auto"
            | "orientation-portrait"
            | "orientation-landscape"
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn vertical_scroll_shortcuts_upgrade_defaults_and_keep_custom_bindings() {
        let mut settings = Settings {
            keyboard_shortcuts: Some(default_shortcut_rows_for(false)),
            vertical_scroll_shortcuts_migrated: false,
            ..Default::default()
        };
        settings.normalize();
        assert_eq!(settings.keyboard_shortcuts, Some(default_shortcut_rows()));
        assert!(settings.vertical_scroll_shortcuts_migrated);

        let mut rows = default_shortcut_rows_for(false);
        rows.retain(|row| row.key != "Home");
        rows.extend([
            KeyboardShortcut {
                action: "next".into(),
                key: "Home".into(),
            },
            KeyboardShortcut {
                action: "prev".into(),
                key: "Up".into(),
            },
        ]);
        settings.keyboard_shortcuts = Some(rows);
        settings.vertical_scroll_shortcuts_migrated = false;
        settings.normalize();
        settings.validate().unwrap();
        let rows = settings.keyboard_shortcuts.unwrap();
        for (key, action) in [
            ("Home", "next"),
            ("Up", "prev"),
            ("End", "scroll-image-bottom"),
            ("Down", "scroll-image-down"),
        ] {
            assert!(
                rows.iter()
                    .any(|row| row.key == key && row.action == action)
            );
        }
    }

    #[test]
    fn portable_keys_match_keys_exposed_by_the_input_adapter() {
        let expected: std::collections::BTreeSet<_> = eframe::egui::Key::ALL
            .iter()
            .map(|key| key.name())
            .filter(|name| !modifier_key_name(name))
            .collect();
        assert_eq!(
            KEY_NAMES
                .iter()
                .copied()
                .collect::<std::collections::BTreeSet<_>>(),
            expected
        );
    }
}
