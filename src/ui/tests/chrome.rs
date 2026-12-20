use super::*;
use crate::core::{
    commands::shortcut_label,
    settings::{KeyboardShortcut, Settings},
};
use crate::i18n::tr;

fn hover_icon(window: &mut TestWindow, icon: &str) -> String {
    window.reveal_controls();
    let position = window.titlebar_icon(icon).rect.center();
    window.pointer(position.x, position.y);
    window.time += 1.;
    for _ in 0..3 {
        window.draw(None);
    }
    window.draw(None).0
}

#[test]
fn idle_empty_window_sleeps_and_wakes_for_menu_and_fullscreen_input() {
    let settings = Settings {
        toast_ms: 100,
        ..Default::default()
    };
    let mut window = TestWindow::open_with_settings(None, &settings);
    let settle = |window: &mut TestWindow, state| {
        for _ in 0..8 {
            window.time += 1.;
            window.draw(None);
        }
        assert_eq!(
            window.repaint_delay,
            Duration::MAX,
            "{state}: {:?}",
            window.ctx.repaint_causes()
        );
    };
    settle(&mut window, "start screen");

    window.draw(Some(Key::Escape));
    settle(&mut window, "command menu");
    assert!(window.menu_tile("settings").is_some());

    for fullscreen in [true, false] {
        window.draw(Some(Key::F));
        assert!(
            window
                .viewport_commands
                .contains(&egui::ViewportCommand::Fullscreen(fullscreen))
        );
        std::thread::sleep(Duration::from_millis(settings.toast_ms.into()));
        settle(&mut window, "fullscreen toggle");
    }
}

#[test]
fn mobile_open_button_keeps_its_full_touch_target_without_a_second_home_button() {
    let _phone = PhonePreview::enter();
    for language in [
        crate::i18n::Language::English,
        crate::i18n::Language::Arabic,
    ] {
        let mut window = TestWindow::sample_with_settings(&Settings {
            language,
            ..Default::default()
        });
        window.screen_size = egui::vec2(390., 844.);
        window.wait_for("(1/5)");
        window.time += 0.3;
        window.draw(Some(Key::ArrowRight));
        window.wait_for("(2/5)");
        let fitted = window.photo_rects().1;
        window.draw(Some(Key::Equals));
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(8);
        loop {
            window.draw(None);
            if window.photo_rects().1.width() > fitted.width() + 1. {
                break;
            }
            assert!(
                std::time::Instant::now() < deadline,
                "zoomed photo was not drawn"
            );
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        let photo = window.photo_rects().1;
        let open = window.titlebar_icon("open").rect;
        assert!(open.width() >= 44. && open.height() >= 44.);
        assert!(
            window
                .ctx
                .read_response(egui::Id::unique(("titlebar", "home")))
                .is_none()
        );
        assert!(
            window
                .ctx
                .read_response(egui::Id::unique(("titlebar", "minimize")))
                .is_none()
        );
        window.click(open.left_center() + egui::vec2(3., 0.));
        let text = window.draw(None).0;
        assert!(
            text.contains(tr("recent")) && text.contains(tr("bookmarks")),
            "{text}"
        );
        let close = window
            .ctx
            .read_response(egui::Id::unique(("titlebar", "library-close")))
            .unwrap();
        window.click(close.rect.center());
        window.wait_for("(2/5)");
        assert_eq!(window.photo_rects().1, photo);
    }
}

#[test]
fn mobile_bars_match_spacing_and_only_show_actionable_selection_buttons() {
    let _phone = PhonePreview::enter();
    let mut window = TestWindow::sample();
    window.wait_for("(1/5)");
    for width in [390., 1180.] {
        window.screen_size = egui::vec2(width, 820.);
        settle_checks(&mut window);
        let trash = window.titlebar_icon("trash").rect;
        let bookmark = window.titlebar_icon("bookmark").rect;
        if width < window.screen_size.y {
            let top_gap = window.titlebar_icon("menu").rect.left()
                - window.titlebar_icon("open").rect.right();
            assert!((top_gap - (bookmark.left() - trash.right())).abs() < 1.);
        } else {
            assert!(trash.bottom() <= bookmark.top());
            assert!((trash.center().x - bookmark.center().x).abs() < 1.);
        }
    }
    let shown = |window: &TestWindow, name| {
        window
            .ctx
            .read_response(egui::Id::unique(("titlebar", name)))
            .is_some()
    };
    assert!(!shown(&window, "clear-selection") && !shown(&window, "undo-trash"));
    window.draw(Some(Key::Space));
    settle_checks(&mut window);
    assert!(shown(&window, "clear-selection") && !shown(&window, "undo-trash"));
    window.click(window.titlebar_icon("clear-selection").rect.center());
    settle_checks(&mut window);
    assert!(!shown(&window, "clear-selection") && shown(&window, "undo-trash"));
    window.draw(Some(Key::ArrowRight));
    window.draw(Some(Key::Space));
    settle_checks(&mut window);
    let buttons = [
        "clear-selection",
        "undo-trash",
        "select-all",
        "trash",
        "bookmark",
    ]
    .map(|id| window.titlebar_icon(id).rect);
    assert!(
        buttons
            .windows(2)
            .all(|pair| pair[0].bottom() <= pair[1].top())
    );
    window.click(buttons[1].center());
    settle_checks(&mut window);
    assert_eq!(checked_sample_pages(&window), [1]);
    assert!(!shown(&window, "undo-trash"));
}

#[test]
fn toolbar_and_menu_open_the_same_screen_on_desktop_and_mobile() {
    for mobile in [false, true] {
        let _phone = mobile.then(PhonePreview::enter);
        for language in [crate::i18n::Language::Korean, crate::i18n::Language::Arabic] {
            let mut window = TestWindow::sample_with_settings(&Settings {
                language,
                ..Default::default()
            });
            if mobile {
                window.screen_size = egui::vec2(320., 568.);
            }
            window.reveal_controls();
            window.wait_for("(1/5)");
            let open = window.titlebar_icon("open").rect;
            let menu = window.titlebar_icon("menu").rect;
            let gap = if cfg!(windows) && !mobile {
                open.left() - menu.right()
            } else {
                menu.left() - open.right()
            };
            assert!((0. ..16.).contains(&gap));
            assert!(
                window
                    .ctx
                    .read_response(egui::Id::unique(("titlebar", "settings")))
                    .is_none()
            );
            window.click(open.center());
            for route in ["toolbar", "menu", "shortcut"] {
                if route == "menu" {
                    window.reveal_controls();
                    window.click(window.titlebar_icon("menu").rect.center());
                    window.click(window.menu_tile("open").unwrap().rect.center());
                } else if route == "shortcut" {
                    let primary = egui::Modifiers::COMMAND;
                    window.draw_events(
                        [true, false]
                            .map(|pressed| key_event(Key::O, pressed, false, primary))
                            .into(),
                        primary,
                    );
                }
                window.wait_for(tr("open-image"));
                let labels = window.draw(None).0;
                assert!(labels.lines().any(|line| line == tr("open")));
                assert!(labels.contains(tr("open-folder")), "{route}");
                assert!(window.menu_tile("open").is_none());
                window.draw(Some(Key::Escape));
                window.reveal_controls();
                window.wait_for("(1/5)");
            }
        }
    }
}

#[test]
fn desktop_title_has_no_brand_image_or_home_button() {
    let mut window = TestWindow::sample();
    window.reveal_controls();
    window.wait_for("(1/5)");
    let bar = window.titlebar_icon("menu").rect;
    assert!(!window.paint.iter().any(|shape| {
        matches!(&shape.shape, Shape::Mesh(mesh) if mesh.calc_bounds().center().y <= bar.bottom())
    }));
    assert!(
        window
            .ctx
            .read_response(egui::Id::unique(("titlebar", "home")))
            .is_none()
    );
}

#[test]
fn chrome_tooltips_show_current_native_shortcuts_on_a_smaller_second_line() {
    let settings = Settings {
        language: crate::i18n::Language::English,
        keyboard_shortcuts: Some(vec![
            KeyboardShortcut {
                action: "open".into(),
                key: "Primary+Alt+Comma".into(),
            },
            KeyboardShortcut {
                action: "open".into(),
                key: "F2".into(),
            },
            KeyboardShortcut {
                action: "metadata".into(),
                key: "Primary+Shift+I".into(),
            },
            KeyboardShortcut {
                action: "chrome".into(),
                key: "H".into(),
            },
            KeyboardShortcut {
                action: "close-window".into(),
                key: "Primary+W".into(),
            },
            KeyboardShortcut {
                action: "spread".into(),
                key: "B".into(),
            },
            KeyboardShortcut {
                action: "random".into(),
                key: "Y".into(),
            },
        ]),
        ..Default::default()
    };
    let mut window = TestWindow::sample_with_settings(&settings);
    window.reveal_controls();
    window.wait_for("(1/5)");
    for (icon, label, keys) in [
        (
            "open",
            "Open",
            format!("{} / F2", shortcut_label("Primary+Alt+Comma")),
        ),
        (
            "metadata",
            tr("image-metadata"),
            shortcut_label("Primary+Shift+I"),
        ),
        ("pin", "Pin controls", "H".into()),
        #[cfg(not(target_os = "macos"))]
        ("close", "Close window", shortcut_label("Primary+W")),
        ("spread", tr("single-page-view"), "B".into()),
        ("random", "Random order", "Y".into()),
    ] {
        let text = hover_icon(&mut window, icon);
        assert!(text.contains(&keys), "Missing {icon} shortcut: {text}");
        let text_shape = |expected: &str| {
            window
                .paint
                .iter()
                .rev()
                .find_map(|shape| match &shape.shape {
                    Shape::Text(text) if text.galley.job.text == expected => Some(text),
                    _ => None,
                })
                .unwrap_or_else(|| panic!("Missing tooltip text: {expected}"))
        };
        let title = text_shape(label);
        let shortcut = text_shape(&keys);
        assert!(shortcut.pos.y >= title.pos.y + title.galley.size().y);
        assert!(
            shortcut.galley.job.sections[0].format.font_id.size
                < title.galley.job.sections[0].format.font_id.size
        );
    }
    let text = hover_icon(&mut window, "slideshow");
    assert!(text.contains("Slideshow"));
    assert!(!text.lines().any(|line| line == "Q"));

    for label in ["spread-right", "spread-left", "single-page-view"].map(tr) {
        window.click(window.titlebar_icon("spread").rect.center());
        let text = hover_icon(&mut window, "spread");
        assert!(text.lines().any(|line| line == label), "{text}");
    }
}

#[cfg(not(any(windows, target_os = "macos")))]
#[test]
fn minimize_stays_immediately_left_of_close_in_both_layout_directions() {
    use crate::i18n::Language;

    for language in [Language::English, Language::Arabic] {
        let rtl = language.is_rtl();
        let mut window = TestWindow::sample_with_settings(&Settings {
            language,
            ..Default::default()
        });
        window.reveal_controls();
        window.wait_for("(1/5)");
        for width in [1080., 800., 699., 640., 560.] {
            window.screen_size.x = width;
            window.draw(None);
            window.reveal_controls();
            let minimize = window.titlebar_icon("minimize").rect;
            let close = window.titlebar_icon("close").rect;
            let gap = close.left() - minimize.right();
            assert!(
                (0. ..minimize.width()).contains(&gap),
                "{minimize:?}, {close:?}"
            );
            assert!(window.ctx.viewport_rect().contains_rect(minimize));
            assert!(window.ctx.viewport_rect().contains_rect(close));
            if !rtl {
                assert!((width - close.right() - 11.).abs() <= 0.1);
            }
        }
    }
}

#[test]
fn short_chrome_tooltips_stay_on_one_line_when_the_screen_has_room() {
    let icons = [
        ("move", "move-images"),
        ("open", "open"),
        ("metadata", "image-metadata"),
        #[cfg(not(target_os = "macos"))]
        ("close", "close-window"),
    ];
    for scale in [1., 1.25, 1.5, 1.75] {
        let mut window = TestWindow::sample_with_settings(&Settings {
            language: crate::i18n::Language::English,
            ..Default::default()
        });
        window.scale = scale;
        window.reveal_controls();
        window.wait_for("(1/5)");
        for (icon, key) in icons.into_iter().chain(icons) {
            hover_icon(&mut window, icon);
            let label = crate::i18n::tr(key);
            let rows = window
                .paint
                .iter()
                .rev()
                .find_map(|shape| match &shape.shape {
                    Shape::Text(text) if text.galley.job.text == label => {
                        Some(text.galley.rows.len())
                    }
                    _ => None,
                });
            assert_eq!(rows, Some(1), "{icon} tooltip wrapped at {scale}x: {label}");
        }
    }
}

#[test]
fn mobile_starter_collections_keep_the_initial_open_action_prominent() {
    let _mobile = PhonePreview::enter();
    for defaults in [
        crate::core::photo_library::ANDROID,
        crate::core::photo_library::IOS_DEFAULTS,
    ] {
        let root = tempfile::tempdir().unwrap();
        let make_store =
            || Store::in_directories(root.path().join("config"), root.path().join("state"));
        let sources = root.path().join("document-sources");
        let store = make_store();
        store
            .initialize_photo_bookmarks(&sources, defaults)
            .unwrap();
        let mut window = TestWindow::open(None);
        let is_primary = |window: &mut TestWindow, store: Store| {
            window.app = Viewer::new(
                &CreationContext::_new_kittest(window.ctx.clone()),
                None,
                Ok(store),
            );
            window.draw(None);
            window.time += 1.;
            window.draw(None);
            window.draw(None);
            let picker = window
                .ctx
                .read_response(egui::Id::unique(("titlebar", "library-open")))
                .unwrap()
                .rect;
            window.paint.iter().any(|s| {
                matches!(&s.shape, Shape::Rect(r) if r.rect == picker
                && r.fill == Color32::from_rgb(120, 185, 222))
            })
        };
        assert!(is_primary(&mut window, store));
        let store = make_store();
        store
            .initialize_photo_bookmarks(&sources, defaults)
            .unwrap();
        let folder = store.library().unwrap()[0].folder.clone();
        store.rename_bookmark(&folder, "My collection").unwrap();
        assert_eq!(store.library().unwrap()[0].title(), "My collection");
        assert!(!is_primary(&mut window, store));
    }
}

#[test]
fn empty_viewer_explains_image_commands_from_the_menu_and_keyboard() {
    let mut window = TestWindow::open(None);
    window.draw(Some(Key::Escape));
    for _ in 0..3 {
        window.draw(None);
    }
    for action in ["metadata", "bookmark"] {
        assert!(window.menu_tile(action).is_none());
    }
    for action in ["normalize-names", "convert-images", "trash"] {
        let rect = window.menu_tile(action).unwrap().rect;
        window.click(rect.center());
        assert!(
            window.draw(None).0.contains(tr("no-open-images")),
            "{action}"
        );
    }
    window.draw(Some(Key::ArrowRight));
    assert!(window.draw(None).0.contains(tr("no-open-images")));
}
