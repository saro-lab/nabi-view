use super::*;

#[cfg(target_os = "macos")]
#[test]
fn compact_headers_avoid_native_buttons_independently_of_app_language() {
    use crate::i18n::{Language, tr};

    for language in [Language::English, Language::Arabic] {
        for inset in [88_f32, -88.] {
            let mut window = TestWindow::open_with_settings(
                None,
                &crate::core::settings::Settings {
                    language: language.clone(),
                    ..Default::default()
                },
            );
            window.screen_size = egui::vec2(560., 420.);
            window.ctx.data_mut(|data| {
                data.insert_temp(egui::Id::unique("mac-traffic-lights"), (inset, 32_f32));
            });
            let check_header = |window: &mut TestWindow, title: &str, close: Option<&str>| {
                for _ in 0..4 {
                    window.draw(None);
                }
                let mut safe = window.ctx.viewport_rect();
                safe.min.x += inset.max(0.);
                safe.max.x += inset.min(0.);
                let label = window
                    .paint
                    .iter()
                    .find_map(|s| match &s.shape {
                        Shape::Text(t) if t.galley.job.text == tr(title) && t.pos.y < 48. => {
                            Some(t.visual_bounding_rect())
                        }
                        _ => None,
                    })
                    .unwrap();
                assert!(
                    safe.contains_rect(label),
                    "{title} {label:?} outside {safe:?}"
                );
                if let Some(id) = close {
                    let button = window
                        .ctx
                        .read_response(egui::Id::unique(("titlebar", id)))
                        .unwrap();
                    assert!(safe.contains_rect(button.rect));
                    assert_eq!(button.rect.center().x < label.center().x, language.is_rtl());
                }
            };
            check_header(&mut window, "open", Some("library-close"));
            window.draw(Some(Key::Escape));
            check_header(&mut window, "menu", None);
            window.draw(Some(Key::F));
            assert!(
                window
                    .viewport_commands
                    .contains(&egui::ViewportCommand::Fullscreen(true))
            );
            check_header(&mut window, "menu", None);
            window.open_settings();
            check_header(&mut window, "settings", Some("settings-close"));
        }
    }
}

#[test]
fn recent_overlay_keeps_emptied_folder_and_opens_first_image() {
    let mut window = TestWindow::open(None);
    let store = Store::in_directories(
        window._storage.path().join("config"),
        window._storage.path().join("state"),
    );
    let root = tempfile::tempdir().unwrap();
    let emptied = root.path().join("emptied");
    let album = root.path().join("album");
    for folder in [&emptied, &album] {
        std::fs::create_dir(folder).unwrap();
        store.record_folder(folder, 10).unwrap();
    }
    let pixel = image::RgbImage::from_pixel(8, 4, image::Rgb([220, 50, 50]));
    pixel.save(emptied.join("1.png")).unwrap();
    pixel.save(album.join("10.png")).unwrap();
    pixel.save(album.join("2.png")).unwrap();
    std::fs::create_dir(album.join("1.png")).unwrap();
    let album = album
        .canonicalize()
        .map(crate::core::paths::simplified)
        .unwrap();
    let emptied = emptied
        .canonicalize()
        .map(crate::core::paths::simplified)
        .unwrap();
    window.app = Viewer::new(
        &CreationContext::_new_kittest(window.ctx.clone()),
        None,
        Ok(store),
    );
    for _ in 0..4 {
        window.draw(None);
    }
    let row = window
        .ctx
        .read_response(egui::Id::unique(("recent-folder", &emptied)))
        .unwrap();
    std::fs::remove_file(emptied.join("1.png")).unwrap();
    window.click(row.rect.center());
    for _ in 0..4 {
        window.draw(None);
    }
    assert!(emptied.is_dir());
    assert!(
        window
            .ctx
            .read_response(egui::Id::unique(("recent-folder", &emptied)))
            .is_some()
    );
    assert!(
        window
            .draw(None)
            .0
            .contains(crate::i18n::tr("folder-unavailable"))
    );
    let row = window
        .ctx
        .read_response(egui::Id::unique(("recent-folder", &album)))
        .unwrap();
    window.click(row.rect.center());
    window.reveal_controls();
    window.wait_for("2.png");
    window.wait_for("(1/2)");
    assert!(
        window.draw(None).1,
        "The first image must actually be painted"
    );

    pixel.save(emptied.join("1.png")).unwrap();
    let store = Store::in_directories(
        window._storage.path().join("config"),
        window._storage.path().join("state"),
    );
    assert_eq!(store.recent().unwrap(), [album, emptied]);
}

#[test]
fn library_prunes_missing_folders_on_display_focus_and_click() {
    let mut window = TestWindow::open(None);
    let store = Store::in_directories(
        window._storage.path().join("config"),
        window._storage.path().join("state"),
    );
    let root = tempfile::tempdir().unwrap();
    let folders = [
        "missing-at-start",
        "missing-on-reopen",
        "missing-on-focus",
        "missing-on-click",
    ]
    .map(|name| {
        let path = root.path().join(name);
        std::fs::create_dir(&path).unwrap();
        std::fs::write(path.join("1.png"), b"image").unwrap();
        store.record_folder(&path, 10).unwrap();
        store.add_bookmark(&path.join("1.png"), name).unwrap();
        path.canonicalize()
            .map(crate::core::paths::simplified)
            .unwrap()
    });
    std::fs::remove_dir_all(&folders[0]).unwrap();
    window.app = Viewer::new(
        &CreationContext::_new_kittest(window.ctx.clone()),
        None,
        Ok(store),
    );
    for _ in 0..4 {
        window.draw(None);
    }
    assert!(
        window
            .ctx
            .read_response(egui::Id::unique(("recent-folder", &folders[0])))
            .is_none()
    );

    window.draw(Some(Key::Escape));
    std::fs::remove_dir_all(&folders[1]).unwrap();
    let modifiers = egui::Modifiers {
        command: true,
        mac_cmd: cfg!(target_os = "macos"),
        ctrl: !cfg!(target_os = "macos"),
        alt: true,
        shift: true,
    };
    window.draw_events(vec![key_event(Key::O, true, false, modifiers)], modifiers);
    window.draw_events(vec![key_event(Key::O, false, false, modifiers)], modifiers);
    for _ in 0..4 {
        window.draw(None);
    }
    assert!(
        window
            .ctx
            .read_response(egui::Id::unique(("recent-folder", &folders[1])))
            .is_none()
    );
    std::fs::remove_dir_all(&folders[2]).unwrap();
    window.draw_events(vec![Event::WindowFocused(true)], egui::Modifiers::NONE);
    for _ in 0..2 {
        window.draw(None);
    }
    for folder in &folders[..3] {
        for kind in ["recent-folder", "bookmark-folder"] {
            assert!(
                window
                    .ctx
                    .read_response(egui::Id::unique((kind, folder)))
                    .is_none()
            );
        }
    }
    let row = window
        .ctx
        .read_response(egui::Id::unique(("bookmark-folder", &folders[3])))
        .unwrap();
    std::fs::remove_dir_all(&folders[3]).unwrap();
    window.click(row.rect.center());
    for _ in 0..4 {
        window.draw(None);
    }
    for kind in ["recent-folder", "bookmark-folder"] {
        assert!(
            window
                .ctx
                .read_response(egui::Id::unique((kind, &folders[3])))
                .is_none()
        );
    }
    assert!(window.draw(None).0.contains(crate::i18n::test_tr(
        "Recently opened items will appear here."
    )));

    for folder in &folders {
        std::fs::create_dir(folder).unwrap();
        std::fs::write(folder.join("1.png"), b"image").unwrap();
    }
    let store = Store::in_directories(
        window._storage.path().join("config"),
        window._storage.path().join("state"),
    );
    assert!(store.library().unwrap().is_empty());
}

#[test]
fn empty_window_returns_to_menu_after_dismissing_recent_overlay() {
    let mut window = TestWindow::open(None);
    for _ in 0..4 {
        window.draw(None);
    }
    window.time += 0.3;
    let (text, image) = window.draw(None);
    for label in [
        crate::i18n::tr("open"),
        crate::i18n::test_tr("Recent"),
        crate::i18n::tr("bookmarks"),
        crate::i18n::test_tr("Recently opened items will appear here."),
        crate::i18n::tr("bookmarked-folders-will-appear-here"),
    ] {
        assert!(text.contains(label), "Missing {label}: {text}");
    }
    assert!(
        window
            .ctx
            .read_response(egui::Id::unique(("titlebar", "library-close")))
            .is_none()
    );
    assert!(!image);
    let overlay = window
        .ctx
        .memory(|m| m.area_rect(egui::Id::unique("library")))
        .unwrap();
    for icon in ["library-open", "library-folder"] {
        let button = window
            .ctx
            .read_response(egui::Id::unique(("titlebar", icon)))
            .unwrap();
        assert!(overlay.contains_rect(button.rect));
    }
    assert!((overlay.center() - window.screen_size.to_pos2() / 2.).length() < 2.);
    assert!(window.paint.iter().any(|s| {
        matches!(&s.shape, Shape::Rect(r)
            if r.fill == Color32::from_rgba_unmultiplied(36, 40, 44, 250) && r.rect == overlay)
    }));
    window.draw(Some(Key::Escape));
    assert!(
        !window
            .viewport_commands
            .contains(&egui::ViewportCommand::Close)
    );
    for _ in 0..4 {
        window.draw(None);
    }
    assert!(
        window
            .ctx
            .read_response(egui::Id::unique(("menu-command", "open")))
            .is_some()
    );
    assert!(window.titlebar_visible());
}

#[test]
fn recent_overlay_resizes_scrolls_and_removes_only_selected_history() {
    let mut window = TestWindow::open(None);
    let store = Store::in_directories(
        window._storage.path().join("config"),
        window._storage.path().join("state"),
    );
    let root = tempfile::tempdir().unwrap();
    let mut folders = Vec::new();
    for index in 0..35 {
        let dir = root.path().join(format!(
            "{index:02} A long folder name with enough text to overflow a phone screen"
        ));
        std::fs::create_dir(&dir).unwrap();
        std::fs::write(dir.join("1.png"), b"image").unwrap();
        store.record_folder(&dir, 50).unwrap();
        folders.push(
            dir.canonicalize()
                .map(crate::core::paths::simplified)
                .unwrap(),
        );
    }
    window.app = Viewer::new(
        &CreationContext::_new_kittest(window.ctx.clone()),
        None,
        Ok(store),
    );
    for size in [
        egui::vec2(1080., 760.),
        egui::vec2(600., 420.),
        egui::vec2(320., 568.),
        egui::vec2(390., 844.),
        egui::vec2(800., 360.),
    ] {
        window.screen_size = size;
        for _ in 0..5 {
            window.draw(None);
        }
        let screen = window.ctx.viewport_rect();
        let overlay = window
            .ctx
            .memory(|m| m.area_rect(egui::Id::unique("library")))
            .unwrap();
        assert!(
            screen.expand(1.).contains_rect(overlay),
            "Overlay escaped {size:?}: {overlay:?}"
        );
        assert!((overlay.center() - screen.center()).length() < 2.);
        if size.x <= 600. {
            assert!((overlay.width() - size.x).abs() < 1.);
        }
        assert_eq!(
            window
                .ctx
                .read_response(egui::Id::unique(("titlebar", "library-close")))
                .is_some(),
            size.x <= 600.
        );
        assert_eq!(
            window
                .paint
                .iter()
                .any(|shape| matches!(&shape.shape, Shape::Text(text)
            if text.galley.job.text == crate::i18n::tr("bookmarked-folders-will-appear-here"))),
            size.x > 520.
        );
        for action in ["library-open", "library-folder"] {
            let button = window
                .ctx
                .read_response(egui::Id::unique(("titlebar", action)))
                .unwrap();
            assert!(overlay.contains_rect(button.rect));
        }
        let delete = window
            .ctx
            .read_response(egui::Id::unique(("recent-remove", &folders[34])))
            .unwrap();
        assert!(overlay.contains_rect(delete.rect));
        assert_eq!(delete.rect.size(), egui::Vec2::splat(44.));
        let open = window
            .ctx
            .read_response(egui::Id::unique(("recent-folder", &folders[34])))
            .unwrap();
        assert!(open.rect.right() < delete.rect.left());
        for shape in &window.paint {
            if let Shape::Text(text) = &shape.shape
                && text.galley.job.text.contains("34 A long folder")
            {
                assert!(text.pos.x + text.galley.size().x <= open.rect.right());
            }
        }
    }
    let delete = window
        .ctx
        .read_response(egui::Id::unique(("recent-remove", &folders[34])))
        .unwrap();
    window.click(delete.rect.center());
    assert!(
        folders[34].is_dir(),
        "Removing history must leave the user's folder intact"
    );
    let store = Store::in_directories(
        window._storage.path().join("config"),
        window._storage.path().join("state"),
    );
    assert_eq!(store.recent().unwrap().len(), 34);
    assert!(!store.recent().unwrap().contains(&folders[34]));
    std::fs::remove_dir_all(&folders[33]).unwrap();
    for _ in 0..4 {
        window.draw(None);
    }
    let delete = window
        .ctx
        .read_response(egui::Id::unique(("recent-remove", &folders[33])))
        .unwrap();
    window.click(delete.rect.center());
    assert_eq!(store.recent().unwrap().len(), 33);
    assert!(!store.recent().unwrap().contains(&folders[33]));
    let list = window
        .ctx
        .read_response(egui::Id::unique(("recent-folder", &folders[32])))
        .unwrap();
    window.pointer(list.rect.center().x, 230.);
    window.draw_events(
        vec![Event::MouseWheel {
            phase: egui::TouchPhase::Move,
            source: egui::MouseWheelSource::Wheel,
            unit: egui::MouseWheelUnit::Point,
            delta: egui::vec2(0., -5000.),
            modifiers: egui::Modifiers::NONE,
        }],
        egui::Modifiers::NONE,
    );
    for _ in 0..30 {
        window.draw(None);
    }
    let last = window
        .ctx
        .read_response(egui::Id::unique(("recent-remove", &folders[0])))
        .unwrap();
    let overlay = window
        .ctx
        .memory(|m| m.area_rect(egui::Id::unique("library")))
        .unwrap();
    assert!(
        overlay.contains_rect(last.rect),
        "Cannot scroll to the final history entry"
    );
    window.click(egui::pos2(10., 180.));
    window.draw(None);
    assert!(
        window
            .ctx
            .read_response(egui::Id::unique(("titlebar", "library-folder")))
            .is_none()
    );
}

#[test]
fn recent_overlay_blocks_background_and_opens_a_folder_in_an_empty_window() {
    let mut window = TestWindow::sample();
    window.reveal_controls();
    window.wait_for("(1/5)");
    window.click(window.titlebar_icon("menu").rect.center());
    let recent = window
        .ctx
        .read_response(egui::Id::unique(("menu-command", "open")))
        .unwrap();
    window.click(recent.rect.center());
    for key in [Key::ArrowRight, Key::Delete, Key::F] {
        window.draw(Some(key));
    }
    assert_eq!(focused_thumbnail_pages(&window), [1]);
    assert!(!window.started_window_drag());
    window.click(egui::pos2(24., 180.));
    window.draw(None);
    assert!(
        window
            .ctx
            .read_response(egui::Id::unique(("titlebar", "library-folder")))
            .is_none()
    );

    let store = Store::in_directories(
        window._storage.path().join("config"),
        window._storage.path().join("state"),
    );
    let dir = window
        ._images
        .as_ref()
        .unwrap()
        .path()
        .canonicalize()
        .map(crate::core::paths::simplified)
        .unwrap();
    store.record_folder(&dir, 50).unwrap();
    window.app = Viewer::new(
        &CreationContext::_new_kittest(window.ctx.clone()),
        None,
        Ok(store),
    );
    for _ in 0..4 {
        window.draw(None);
    }
    let folder = window
        .ctx
        .read_response(egui::Id::unique(("recent-folder", &dir)))
        .unwrap();
    window.click(folder.rect.center());
    window.reveal_controls();
    window.wait_for("01 Alpine Light.png");
    window.draw(None);
    assert!(
        window
            .ctx
            .read_response(egui::Id::unique(("titlebar", "library-folder")))
            .is_none()
    );
}

#[test]
fn centered_icon_menu_scrolls_and_executes_without_background_input() {
    let mut window = TestWindow::sample_with_settings(&crate::core::settings::Settings {
        language: crate::i18n::Language::English,
        ..Default::default()
    });
    window.screen_size = egui::vec2(520., 360.);
    window.reveal_controls();
    window.wait_for("(1/5)");
    let focused_texture = window.photo_texture();
    window.click(window.titlebar_icon("menu").rect.center());
    for size in [
        egui::vec2(1080., 760.),
        egui::vec2(600., 420.),
        egui::vec2(320., 568.),
        egui::vec2(390., 844.),
        egui::vec2(520., 360.),
    ] {
        window.screen_size = size;
        for _ in 0..5 {
            window.draw(None);
        }
        let screen = window.ctx.viewport_rect();
        let overlay = window
            .ctx
            .memory(|m| m.area_rect(egui::Id::unique("command-menu")))
            .unwrap();
        assert!(
            screen.expand(1.).contains_rect(overlay),
            "Menu escaped {size:?}: {overlay:?}"
        );
        assert!((overlay.center() - screen.center()).length() < 2.);
        if size.x <= 600. {
            assert_eq!(overlay, screen);
        }
        assert_eq!(
            window
                .ctx
                .read_response(egui::Id::unique(("titlebar", "menu-close")))
                .is_some(),
            size.x <= 600.
        );
        assert_eq!(
            window
                .paint
                .iter()
                .any(|shape| matches!(&shape.shape, Shape::Text(text)
            if text.galley.job.text == "Menu")),
            size.x <= 600.
        );
        for id in [
            "maximize",
            "minimize",
            "close-window",
            "close-all",
            "folder",
            "open-image",
            "recent",
        ] {
            assert!(
                window
                    .ctx
                    .read_response(egui::Id::unique(("menu-command", id)))
                    .is_none()
            );
        }
    }
    window.time += 0.25;
    window.draw(None);
    let menu = window
        .ctx
        .memory(|m| m.area_rect(egui::Id::unique("command-menu")))
        .unwrap();
    assert!(
        window
            .paint
            .iter()
            .any(|s| matches!(&s.shape, Shape::Rect(r)
        if r.fill == Color32::from_rgba_unmultiplied(36, 40, 44, 250) && r.rect == menu))
    );
    assert!(window.menu_tile("open").is_some());
    assert!(window.menu_tile("settings").is_some());
    assert!(
        (menu.center() - window.screen_size.to_pos2() / 2.).length() < 2.,
        "Menu is not centered: {menu:?}"
    );
    assert!(egui::Rect::from_min_size(egui::Pos2::ZERO, window.screen_size).contains_rect(menu));
    let open = window
        .ctx
        .read_response(egui::Id::unique(("menu-command", "open")))
        .unwrap()
        .rect;
    assert!(
        window.paint.iter().any(|shape| {
            matches!(&shape.shape, Shape::Path(path)
            if path.points.len() >= 6
                && path.stroke.width > 0.
                && path.points.iter().all(|&point| open.contains(point)))
        }),
        "Missing Open folder outline"
    );
    assert!(window.drag_pointer(menu.left_top() + egui::vec2(80., 24.), egui::vec2(30., 5.)));
    for key in [Key::ArrowRight, Key::T, Key::Delete, Key::F] {
        window.draw(Some(key));
        assert!(!window.viewport_commands.iter().any(|c| matches!(
            c,
            egui::ViewportCommand::Close | egui::ViewportCommand::Fullscreen(_)
        )));
    }
    assert!(!saved_viewer_settings(&window).flip_horizontal);
    assert_eq!(window.photo_texture(), focused_texture);
    let first_y = open.top();
    window.pointer(menu.center().x, menu.center().y);
    window.draw_events(
        vec![
            Event::MouseWheel {
                phase: egui::TouchPhase::Move,
                source: egui::MouseWheelSource::Wheel,
                unit: egui::MouseWheelUnit::Point,
                delta: egui::vec2(0., -1800.),
                modifiers: egui::Modifiers::NONE,
            },
            Event::Zoom(1.5),
        ],
        egui::Modifiers::NONE,
    );
    for _ in 0..30 {
        window.draw(None);
    }
    let shifted = window
        .ctx
        .read_response(egui::Id::unique(("menu-command", "open")))
        .unwrap()
        .rect;
    assert!(
        shifted.top() < first_y - 100.,
        "Wheel did not scroll the icon grid"
    );
    assert_eq!(
        window.photo_texture(),
        focused_texture,
        "Menu wheel navigated the image"
    );
    assert!(window.menu_tile("fullscreen").is_none());
    assert!(window.menu_tile("select-all").is_none());
    assert!(window.menu_tile("new-window").is_none());
    assert!(window.menu_tile("check").is_none());
    let undo = window.menu_tile("undo-trash").unwrap().rect;
    assert!(menu.contains_rect(undo), "Last action should be reachable");
    window.click(undo.center());
    window.wait_for(crate::i18n::tr("there-are-no-images-to-restore"));
    window.draw(None);
    window.draw(None);
    assert!(window.menu_tile("open").is_none());
}

#[test]
fn menu_and_recent_blank_space_moves_window_without_dismissing_or_activating_controls() {
    for mobile in [false, true] {
        let _phone = mobile.then(PhonePreview::enter);
        for fullscreen in [false, true] {
            if mobile && fullscreen {
                continue;
            }
            for recent in [false, true] {
                let mut window = TestWindow::open(None);
                for _ in 0..4 {
                    window.draw(None);
                }
                window.draw(Some(Key::Escape));
                if fullscreen {
                    window.draw(Some(Key::F));
                }
                window.reveal_controls();
                window.click(window.titlebar_icon("menu").rect.center());
                if recent {
                    let button = window
                        .ctx
                        .read_response(egui::Id::unique(("menu-command", "open")))
                        .unwrap();
                    window.click(button.rect.center());
                }
                let area_id = egui::Id::unique(if recent { "library" } else { "command-menu" });
                let control_id = if recent {
                    egui::Id::unique(("titlebar", "library-open"))
                } else {
                    egui::Id::unique(("menu-command", "open"))
                };
                let movable = !mobile && !fullscreen;
                for width in [1080., 520.] {
                    window.screen_size.x = width;
                    for _ in 0..5 {
                        window.draw(None);
                    }
                    let panel = window.ctx.memory(|m| m.area_rect(area_id)).unwrap();
                    let mut blanks = vec![panel.left_center() + egui::vec2(8., 0.)];
                    if recent {
                        blanks.push(panel.center());
                    } else {
                        let tile = window.ctx.read_response(control_id).unwrap().rect;
                        blanks.push(tile.right_center() + egui::vec2(4., 0.));
                    }
                    if width > 600. {
                        blanks.push(egui::pos2(24., 180.));
                    }
                    for start in blanks {
                        if panel.contains(start) {
                            assert_eq!(
                                window.drag_pointer(start, egui::vec2(1., 1.)),
                                movable,
                                "Small blank-space drag: recent={recent}, mobile={mobile}, fullscreen={fullscreen}, width={width}"
                            );
                        }
                        assert_eq!(
                            window.drag_pointer(start, egui::vec2(30., 8.)),
                            movable,
                            "recent={recent}, mobile={mobile}, fullscreen={fullscreen}, width={width}, start={start:?}"
                        );
                        assert!(
                            window.ctx.read_response(control_id).is_some(),
                            "Dragging dismissed the overlay"
                        );
                    }
                    let control = window.ctx.read_response(control_id).unwrap();
                    assert!(
                        !window.drag_pointer(control.rect.center(), egui::vec2(30., 8.)),
                        "Dragging a control must not move the window: recent={recent}, mobile={mobile}, fullscreen={fullscreen}, width={width}"
                    );
                    assert!(
                        window.ctx.read_response(control_id).is_some(),
                        "Dragging activated a control"
                    );
                }
            }
        }
    }
}

#[test]
fn centered_icon_menu_applies_view_mode_and_dismisses_with_close_or_backdrop() {
    let mut window = TestWindow::sample_with_settings(&crate::core::settings::Settings {
        language: crate::i18n::Language::English,
        ..Default::default()
    });
    window.reveal_controls();
    window.wait_for("(1/5)");
    window.click(window.titlebar_icon("menu").rect.center());
    window.draw(None);
    let width = window
        .ctx
        .read_response(egui::Id::unique(("menu-command", "width")))
        .unwrap()
        .rect;
    window.click(width.center());
    assert_eq!(saved_viewer_settings(&window).view_mode, "width");
    window.draw(None);
    assert!(window.menu_tile("open").is_none());
    for close_button in [true, false] {
        window.screen_size.x = if close_button { 520. } else { 1080. };
        for _ in 0..4 {
            window.draw(None);
        }
        window.click(window.titlebar_icon("menu").rect.center());
        for _ in 0..4 {
            window.draw(None);
        }
        let position = if close_button {
            window
                .ctx
                .read_response(egui::Id::unique(("titlebar", "menu-close")))
                .unwrap()
                .rect
                .center()
        } else {
            egui::pos2(24., 180.)
        };
        window.click(position);
        window.draw(None);
        assert!(
            window.menu_tile("open").is_none(),
            "Dismiss failed (close_button={close_button})"
        );
        window.reveal_controls();
        assert_eq!(focused_thumbnail_pages(&window), [1]);
        assert!(
            !window
                .viewport_commands
                .iter()
                .any(|c| matches!(c, egui::ViewportCommand::Close))
        );
    }
}

#[test]
fn empty_menu_returns_from_settings_and_library_and_stays_on_backdrop_click() {
    let mut window = TestWindow::open(None);
    for _ in 0..4 {
        window.draw(None);
    }
    let position = egui::pos2(540., 380.);
    let middle_click = |window: &mut TestWindow| {
        window.pointer(position.x, position.y);
        for pressed in [true, false] {
            window.draw_events(
                vec![Event::PointerButton {
                    pos: position,
                    button: egui::PointerButton::Middle,
                    pressed,
                    modifiers: egui::Modifiers::NONE,
                }],
                egui::Modifiers::NONE,
            );
        }
        for _ in 0..4 {
            window.draw(None);
        }
    };
    middle_click(&mut window);
    assert!(
        window
            .ctx
            .read_response(egui::Id::unique(("menu-command", "open")))
            .is_none()
    );
    window.click(egui::pos2(24., 180.));
    for _ in 0..4 {
        window.draw(None);
    }
    assert!(
        window
            .ctx
            .read_response(egui::Id::unique(("menu-command", "open")))
            .is_some()
    );
    assert!(!window.started_window_drag());
    assert!(
        window
            .ctx
            .read_response(egui::Id::unique(("titlebar", "menu-close")))
            .is_none()
    );
    window.click(egui::pos2(24., 180.));
    for _ in 0..4 {
        window.draw(None);
    }
    assert!(
        window
            .ctx
            .read_response(egui::Id::unique(("menu-command", "open")))
            .is_some()
    );
    assert!(
        !window
            .viewport_commands
            .contains(&egui::ViewportCommand::Close)
    );
    for action in ["settings", "open"] {
        let button = window
            .ctx
            .read_response(egui::Id::unique(("menu-command", action)))
            .unwrap();
        window.click(button.rect.center());
        for _ in 0..4 {
            window.draw(None);
        }
        assert!(
            window
                .ctx
                .read_response(egui::Id::unique(("menu-command", "open")))
                .is_none()
        );
        window.draw(Some(Key::Escape));
        for _ in 0..4 {
            window.draw(None);
        }
        assert!(
            window
                .ctx
                .read_response(egui::Id::unique(("menu-command", "open")))
                .is_some()
        );
    }
}

#[test]
fn phone_empty_menu_replaces_library_and_yields_to_opened_image() {
    let _phone = PhonePreview::enter();
    let mut window = TestWindow::open(None);
    window.screen_size = egui::vec2(390., 844.);
    for _ in 0..4 {
        window.draw(None);
    }
    let back = window
        .ctx
        .read_response(egui::Id::unique(("titlebar", "library-close")))
        .unwrap();
    window.click(back.rect.center());
    for _ in 0..4 {
        window.draw(None);
    }
    assert!(
        window
            .ctx
            .read_response(egui::Id::unique(("menu-command", "open")))
            .is_some()
    );
    assert!(
        window
            .ctx
            .read_response(egui::Id::unique(("titlebar", "menu-close")))
            .is_none()
    );
    assert!(!window.titlebar_visible());
    let settings = window
        .ctx
        .read_response(egui::Id::unique(("menu-command", "settings")))
        .unwrap();
    window.click(settings.rect.center());
    for _ in 0..4 {
        window.draw(None);
    }
    assert!(
        window
            .ctx
            .read_response(egui::Id::unique(("menu-command", "open")))
            .is_none()
    );
    window.draw(Some(Key::Escape));
    for _ in 0..4 {
        window.draw(None);
    }
    assert!(
        window
            .ctx
            .read_response(egui::Id::unique(("menu-command", "open")))
            .is_some()
    );
    window.app.new_window(sample_path().as_deref());
    window.wait_for("");
    assert!(
        window
            .ctx
            .read_response(egui::Id::unique(("menu-command", "open")))
            .is_none()
    );
}
