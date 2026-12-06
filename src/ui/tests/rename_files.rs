use super::*;
use crate::{
    core::{
        commands::default_shortcut_rows,
        settings::{KeyboardShortcut, Settings},
    },
    i18n::{Language, tr},
};

fn sample() -> TestWindow {
    sample_in(Language::English)
}
fn sample_in(language: Language) -> TestWindow {
    let mut shortcuts = default_shortcut_rows();
    shortcuts.push(KeyboardShortcut {
        action: "normalize-names".into(),
        key: "N".into(),
    });
    let mut window = TestWindow::sample_with_settings(&Settings {
        language,
        keyboard_shortcuts: Some(shortcuts),
        toast_ms: 5000,
        ..Default::default()
    });
    window.reveal_controls();
    window.wait_for("(1/5)");
    window
}
fn ready(window: &mut TestWindow) {
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        let text = window.draw(None).0;
        if !text.contains(crate::i18n::tr("rename-checking")) {
            return;
        }
        assert!(Instant::now() < deadline, "validation timed out: {text}");
        std::thread::sleep(Duration::from_millis(5));
    }
}
fn type_in(window: &mut TestWindow, id: &str, text: &str) {
    let response = window.ctx.read_response(egui::Id::unique(id)).unwrap();
    window.click(response.rect.center());
    let modifiers = egui::Modifiers {
        command: true,
        mac_cmd: cfg!(target_os = "macos"),
        ctrl: !cfg!(target_os = "macos"),
        ..Default::default()
    };
    window.draw_events(
        [true, false]
            .map(|pressed| key_event(Key::A, pressed, false, modifiers))
            .into(),
        modifiers,
    );
    window.draw_events(vec![Event::Text(text.into())], egui::Modifiers::NONE);
}
fn preview(window: &mut TestWindow) {
    window.click(window.label_position(tr("rename-preview")));
    ready(window);
}

#[test]
fn rename_tabs_accumulate_changes_and_commit_the_shared_preview() {
    let mut window = sample();
    window.draw(Some(Key::Space));
    window.draw(Some(Key::ArrowRight));
    window.wait_for("(2/5)");
    let source = window._images.as_ref().unwrap().path().to_owned();
    let folder_name = source.file_name().unwrap().to_string_lossy().into_owned();
    let before: Vec<_> = (1..=5)
        .map(|i| {
            let names = [
                "01 Alpine Light.png",
                "02 Pelagic.png",
                "03 Dune Forms.png",
                "04 After Dark.png",
                "05 Evergreen.png",
            ];
            let name = names[i - 1];
            (name, std::fs::read(source.join(name)).unwrap())
        })
        .collect();
    let store = Store::in_directories(
        window._storage.path().join("config"),
        window._storage.path().join("state"),
    );
    store
        .add_bookmark(&source.join(before[3].0), "Album")
        .unwrap();
    window.draw(Some(Key::N));
    window.wait_for("Use folder name");
    ready(&mut window);
    preview(&mut window);
    window.wait_for(&format!("{folder_name}_0001.png"));
    assert!(before.iter().all(|(name, _)| source.join(name).exists()));
    window.click(window.label_position(tr("rename-replace-tab")));
    type_in(&mut window, "rename-from", &folder_name);
    type_in(&mut window, "rename-to", "Album");
    preview(&mut window);
    window.wait_for("Album_0005.png");
    window.click(window.label_position("Use folder name"));
    window.wait_for("Album_0005.png");
    window.click(window.label_position(tr("rename-replace-tab")));
    window.wait_for("Album_0005.png");
    window.label_position("Album");
    type_in(&mut window, "rename-from", "Album");
    type_in(&mut window, "rename-to", "Final");
    preview(&mut window);
    window.wait_for("Final_0005.png");
    assert!(before.iter().all(|(name, _)| source.join(name).exists()));
    window.draw(Some(Key::Delete));
    window.draw(Some(Key::ArrowRight));
    assert!(before.iter().all(|(name, _)| source.join(name).exists()));
    window.click(window.label_position("Use folder name"));
    window.wait_for("Final_0005.png");
    window.click(window.label_position(tr("rename-commit")));
    window.wait_for("File names changed.");
    window.wait_for("Preview (5/5)");
    window.assert_contiguous_rows(&[Color32::from_rgb(35, 94, 62)], 5);
    window.click(window.label_position("Close"));
    window.reveal_controls();
    window.wait_for("Final_0002.png");
    press_undo(&mut window);
    window.wait_for("There are no images to restore.");
    for (index, (name, bytes)) in before.iter().enumerate() {
        assert!(!source.join(name).exists());
        assert_eq!(
            &std::fs::read(source.join(format!("Final_{:04}.png", index + 1))).unwrap(),
            bytes
        );
    }
    let bookmark = store
        .library()
        .unwrap()
        .into_iter()
        .find(|e| e.kind == crate::core::library::Kind::Bookmark)
        .unwrap();
    assert_eq!(
        bookmark.image.unwrap().file_name().unwrap(),
        "Final_0004.png"
    );
    window.draw(Some(Key::M));
    window.wait_for("Images to move: 1");
    window.draw(Some(Key::Escape));
}

#[cfg(target_os = "macos")]
#[test]
fn korean_folder_preview_can_be_edited_even_when_an_intermediate_name_is_occupied() {
    let root = tempfile::tempdir().unwrap();
    let folder = root.path().join("임시사진");
    std::fs::create_dir(&folder).unwrap();
    let source = folder.join("original.png");
    std::fs::copy(sample_path().unwrap(), &source).unwrap();
    std::fs::create_dir(folder.join("임시사진_0001.png")).unwrap();
    let mut shortcuts = default_shortcut_rows();
    shortcuts.push(KeyboardShortcut {
        action: "normalize-names".into(),
        key: "N".into(),
    });
    let mut window = TestWindow::open_with_settings(
        Some(source.clone()),
        &Settings {
            language: Language::English,
            keyboard_shortcuts: Some(shortcuts),
            ..Default::default()
        },
    );
    window.reveal_controls();
    window.wait_for("(1/1)");
    window.draw(Some(Key::N));
    ready(&mut window);
    preview(&mut window);
    window.wait_for("A name conflicts with another file");
    window.label_position("임시사진_0001.png");
    window.click(window.label_position(tr("rename-replace-tab")));
    type_in(&mut window, "rename-from", "임시");
    type_in(&mut window, "rename-to", "확정");
    preview(&mut window);
    window.label_position("확정사진_0001.png");
    window.label_position("Preview (0/1)");
    assert!(source.exists());
    window.click(window.label_position(tr("rename-commit")));
    window.wait_for("Preview (1/1)");
    assert!(folder.join("확정사진_0001.png").is_file());
    assert!(!source.exists());
}

#[test]
fn reset_clears_the_shared_preview_and_preserves_tab_inputs() {
    let mut window = sample();
    let source = window._images.as_ref().unwrap().path().to_owned();
    let folder_name = source.file_name().unwrap().to_string_lossy();
    window.draw(Some(Key::N));
    ready(&mut window);
    let row_y = window.label_position(tr("rename-digits")).y;
    let digits = window
        .paint
        .iter()
        .find_map(|shape| match &shape.shape {
            Shape::Text(text) if text.galley.job.text == "4" => {
                let center = text.visual_bounding_rect().center();
                ((center.y - row_y).abs() < 4.).then_some(center)
            }
            _ => None,
        })
        .expect("digit count on the folder tab");
    window.click(digits);
    window.draw_events(vec![Event::Text("3".into())], egui::Modifiers::NONE);
    preview(&mut window);
    window.wait_for(&format!("{folder_name}_001.png"));

    window.click(window.label_position(tr("rename-replace-tab")));
    type_in(&mut window, "rename-from", &folder_name);
    type_in(&mut window, "rename-to", "Album");
    preview(&mut window);
    window.wait_for("Album_001.png");
    window.click(window.label_position("Reset"));
    window.wait_for("01 Alpine Light.png");
    ready(&mut window);
    window.label_position(&folder_name);
    window.label_position("Album");
    window.click(window.label_position(tr("rename-commit")));
    window.wait_for("Use folder name");
    assert!(source.join("01 Alpine Light.png").is_file());

    window.click(window.label_position("Use folder name"));
    window.wait_for("01 Alpine Light.png");
    preview(&mut window);
    window.wait_for(&format!("{folder_name}_001.png"));
    window.click(window.label_position(tr("rename-replace-tab")));
    preview(&mut window);
    window.wait_for("Album_001.png");
    assert!(source.join("01 Alpine Light.png").is_file());
}

#[test]
fn conflicting_preview_blocks_commit_and_escape_discards_it() {
    let mut window = sample();
    let source = window._images.as_ref().unwrap().path().to_owned();
    window.draw(Some(Key::N));
    ready(&mut window);
    window.click(window.label_position(tr("rename-replace-tab")));
    type_in(&mut window, "rename-from", "01 Alpine Light");
    type_in(&mut window, "rename-to", "02 Pelagic");
    preview(&mut window);
    window.wait_for("A name conflicts with another file");
    window.wait_for("02 Pelagic.png");
    assert_eq!(std::fs::read_dir(&source).unwrap().count(), 5);
    window.draw(Some(Key::Escape));
    assert!(!window.draw(None).0.contains("Use folder name"));
    assert!(
        !window
            .viewport_commands
            .contains(&egui::ViewportCommand::Close)
    );
    window.draw(Some(Key::N));
    ready(&mut window);
    preview(&mut window);
    window.draw(Some(Key::Escape));
    assert!(source.join("01 Alpine Light.png").exists());
}

#[test]
fn rename_files_controls_and_bottom_apply_fit_small_windows() {
    let mut window = sample();
    window.draw(Some(Key::N));
    ready(&mut window);
    for size in [
        egui::vec2(320., 568.),
        egui::vec2(560., 420.),
        egui::vec2(1080., 760.),
    ] {
        window.screen_size = size;
        for _ in 0..4 {
            window.draw(None);
        }
        for label in [
            "Use folder name",
            tr("rename-replace-tab"),
            tr("rename-commit"),
        ] {
            let p = window.label_position(label);
            assert!(
                p.x >= 0. && p.x <= size.x && p.y >= 0. && p.y <= size.y,
                "{label} outside {size:?}: {p:?}"
            );
        }
        let text = window.draw(None).0;
        assert!(text.contains("Preview") && !text.contains("Cancel"));
        let close = window
            .ctx
            .read_response(egui::Id::unique(("titlebar", "normalize-names-close")))
            .unwrap()
            .rect
            .center();
        let title = window.label_position(crate::i18n::tr("normalize-names"));
        assert!(
            close.x > title.x && (close.y - title.y).abs() < 12.,
            "{close:?} {title:?}"
        );
        let buttons = ["Reset", tr("rename-commit")].map(|label| window.label_position(label));
        assert!(
            buttons
                .windows(2)
                .all(|pair| (pair[0].y - pair[1].y).abs() < 3. && pair[0].x < pair[1].x),
            "footer buttons are not on one row at {size:?}: {buttons:?}"
        );
        let overlay_height = if size.x <= 600. {
            size.y
        } else {
            (size.y - 48.).min(560.)
        };
        let bottom = (size.y + overlay_height) / 2.;
        let margin = if size.x <= 600. { 12. } else { 20. };
        assert!(
            (bottom - buttons[1].y - 18. - margin).abs() < 3.,
            "{size:?} {buttons:?}"
        );
        let lefts: Vec<_> = window
            .paint
            .iter()
            .filter_map(|shape| match &shape.shape {
                Shape::Text(text)
                    if matches!(
                        text.galley.job.text.as_str(),
                        "02 Pelagic.png" | "03 Dune Forms.png" | "04 After Dark.png"
                    ) =>
                {
                    Some(text.visual_bounding_rect().left())
                }
                _ => None,
            })
            .collect();
        assert_eq!(lefts.len(), 3);
        assert!(
            lefts.windows(2).all(|pair| (pair[0] - pair[1]).abs() < 1.),
            "names are not left-aligned: {lefts:?}"
        );
        window.click(window.label_position(tr("rename-replace-tab")));
        for _ in 0..4 {
            window.draw(None);
        }
        for id in ["rename-from", "rename-to"] {
            let rect = window.ctx.read_response(egui::Id::unique(id)).unwrap().rect;
            assert!(
                rect.left() >= 0. && rect.right() <= size.x && rect.bottom() <= size.y,
                "{rect:?} outside {size:?}"
            );
        }
        assert!(window.label_position(tr("rename-commit")).y <= size.y);
        window.click(window.label_position("Use folder name"));
    }
}

#[test]
fn rename_files_translated_buttons_fit_compact_windows() {
    for language in Language::ALL[1..].iter().cloned() {
        let mut window = sample_in(language.clone());
        window.screen_size = egui::vec2(320., 568.);
        window.draw(Some(Key::N));
        ready(&mut window);
        for replace in [false, true] {
            if replace {
                window.click(window.label_position(crate::i18n::tr("rename-replace-tab")));
            }
            for _ in 0..4 {
                window.draw(None);
            }
            let p = window.label_position(crate::i18n::tr("rename-commit"));
            assert!(
                p.x >= 0. && p.x <= 320. && p.y >= 0. && p.y <= 568.,
                "{language:?}: {p:?}"
            );
        }
    }
}

#[test]
fn rename_files_edge_hover_does_not_cover_modal_buttons() {
    let mut window = sample();
    window.draw(Some(Key::N));
    ready(&mut window);
    for size in [
        egui::vec2(520., 360.),
        egui::vec2(320., 568.),
        egui::vec2(780., 360.),
    ] {
        window.screen_size = size;
        for _ in 0..4 {
            window.draw(None);
        }
        for y in [2., size.y - 2.] {
            window.pointer(size.x / 2., y);
            for _ in 0..4 {
                window.draw(None);
            }
            for label in ["Use folder name", "Reset", tr("rename-commit")] {
                let position = window.label_position(label);
                assert_eq!(
                    window.ctx.layer_id_at(position).unwrap().id,
                    egui::Id::unique("normalize-names-window"),
                    "{label} covered at {size:?} with hover y={y}"
                );
            }
        }
        preview(&mut window);
        window.click(window.label_position("Reset"));
        ready(&mut window);
        window.wait_for("01 Alpine Light.png");
    }
    window.screen_size = egui::vec2(320., 568.);
    for _ in 0..4 {
        window.draw(None);
    }
    let back = window
        .ctx
        .read_response(egui::Id::unique(("titlebar", "normalize-names-close")))
        .unwrap();
    window.click(back.rect.center());
    assert!(!window.draw(None).0.contains("Use folder name"));
    window.pointer(160., 2.);
    window.draw(None);
    assert!(window.titlebar_visible());
}
