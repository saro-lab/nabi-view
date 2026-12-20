use super::*;

fn drag_touch(window: &mut TestWindow, start: egui::Pos2, delta: egui::Vec2) {
    let touch = |phase, pos| Event::Touch {
        device_id: egui::TouchDeviceId(1),
        id: egui::TouchId(1),
        phase,
        pos,
        force: None,
    };
    window.pointer(start.x, start.y);
    window.draw_events(
        vec![
            touch(egui::TouchPhase::Start, start),
            Event::PointerButton {
                pos: start,
                button: egui::PointerButton::Primary,
                pressed: true,
                modifiers: egui::Modifiers::NONE,
            },
        ],
        egui::Modifiers::NONE,
    );
    let end = start + delta;
    window.draw_events(
        vec![touch(egui::TouchPhase::Move, end), Event::PointerMoved(end)],
        egui::Modifiers::NONE,
    );
    window.draw_events(
        vec![
            touch(egui::TouchPhase::End, end),
            Event::PointerButton {
                pos: end,
                button: egui::PointerButton::Primary,
                pressed: false,
                modifiers: egui::Modifiers::NONE,
            },
            Event::PointerGone,
        ],
        egui::Modifiers::NONE,
    );
    window.draw(None);
    assert!(!window.started_window_drag());
}

fn tap_thumbnail(window: &mut TestWindow, page: usize) {
    let position = window.label_position(&page.to_string());
    drag_touch(window, position, egui::Vec2::ZERO);
    settle_checks(window);
}

#[test]
fn phone_current_thumbnail_taps_toggle_checks_without_moving_or_zooming() {
    let _phone = PhonePreview::enter();
    let mut window = TestWindow::sample_with_settings(&crate::core::settings::Settings {
        touch: crate::core::settings::TouchSettings {
            double_tap: "next".into(),
            ..Default::default()
        },
        ..Default::default()
    });
    window.screen_size = egui::vec2(390., 844.);
    window.wait_for("(1/5)");
    for _ in 0..4 {
        window.draw(Some(Key::Equals));
    }
    let zoomed = window.photo_rects().1;
    assert!(zoomed.width() > window.photo_rects().0.width());

    tap_thumbnail(&mut window, 1);
    assert_eq!(checked_sample_pages(&window), [1]);
    tap_thumbnail(&mut window, 1);
    assert!(checked_sample_pages(&window).is_empty());
    assert_eq!(focused_thumbnail_pages(&window), [1]);
    assert_eq!(window.photo_rects().1, zoomed);

    tap_thumbnail(&mut window, 1);
    let path = window
        ._images
        .as_ref()
        .unwrap()
        .path()
        .join("01 Alpine Light.png");
    let badge = window
        .ctx
        .read_response(egui::Id::unique(("thumbnail-check", path)))
        .unwrap()
        .rect;
    drag_touch(&mut window, badge.center(), egui::Vec2::ZERO);
    settle_checks(&mut window);
    assert!(checked_sample_pages(&window).is_empty());
    assert_eq!(window.photo_rects().1, zoomed);

    tap_thumbnail(&mut window, 1);
    tap_thumbnail(&mut window, 2);
    assert_eq!(focused_thumbnail_pages(&window), [2]);
    assert_eq!(checked_sample_pages(&window), [1]);
    tap_thumbnail(&mut window, 2);
    assert_eq!(checked_sample_pages(&window), [1, 2]);
    tap_thumbnail(&mut window, 2);
    assert_eq!(checked_sample_pages(&window), [1]);

    tap_thumbnail(&mut window, 1);
    assert_eq!(focused_thumbnail_pages(&window), [1]);
    assert_eq!(checked_sample_pages(&window), [1]);
    tap_thumbnail(&mut window, 1);
    assert!(checked_sample_pages(&window).is_empty());
}

#[test]
fn focused_checked_thumbnail_draws_a_distinct_inner_keyboard_ring() {
    let _phone = PhonePreview::enter();
    let mut window = TestWindow::sample();
    window.screen_size = egui::vec2(744., 400.);
    window.wait_for("(1/5)");
    window.time += 0.3;
    settle_checks(&mut window);
    tap_thumbnail(&mut window, 1);
    let file = window
        ._images
        .as_ref()
        .unwrap()
        .path()
        .join("01 Alpine Light.png");
    let id = egui::Id::unique(("viewer-thumbnail", &file));
    window.ctx.memory_mut(|memory| memory.request_focus(id));
    settle_checks(&mut window);
    let widget = window.ctx.read_response(id).unwrap();
    assert!(widget.has_focus());
    assert_eq!(focused_thumbnail_pages(&window), [1]);
    assert_eq!(checked_sample_pages(&window), [1]);
    let strokes: Vec<_> = window
        .paint
        .iter()
        .filter_map(|shape| match &shape.shape {
            Shape::Rect(rect) if rect.rect == widget.rect.shrink(1.) => {
                Some((rect.stroke.width, rect.stroke.color))
            }
            _ => None,
        })
        .collect();
    assert_eq!(
        strokes,
        [
            (3., Color32::from_rgb(16, 32, 42)),
            (1.5, Color32::from_rgb(231, 234, 236))
        ]
    );
}

#[test]
fn tablet_current_spread_thumbnails_toggle_independently_in_both_directions() {
    let _tablet = PhonePreview::enter();
    let mut window = TestWindow::sample();
    window.screen_size = egui::vec2(1280., 760.);
    window.wait_for("(1/5)");
    window.time += 0.25;
    settle_checks(&mut window);
    window.draw(Some(Key::CloseBracket));
    settle_checks(&mut window);
    assert_eq!(focused_thumbnail_pages(&window), [1, 2]);

    tap_thumbnail(&mut window, 2);
    assert_eq!(checked_sample_pages(&window), [2]);
    assert_eq!(focused_thumbnail_pages(&window), [1, 2]);
    tap_thumbnail(&mut window, 1);
    assert_eq!(checked_sample_pages(&window), [1, 2]);
    tap_thumbnail(&mut window, 2);
    assert_eq!(checked_sample_pages(&window), [1]);

    window.draw(Some(Key::OpenBracket));
    tap_thumbnail(&mut window, 1);
    assert!(checked_sample_pages(&window).is_empty());
    assert_eq!(focused_thumbnail_pages(&window), [1, 2]);
    tap_thumbnail(&mut window, 2);
    assert_eq!(checked_sample_pages(&window), [2]);

    window.draw(Some(Key::Space));
    settle_checks(&mut window);
    assert_eq!(checked_sample_pages(&window), [1, 2]);
}

#[test]
fn phone_rotation_preserves_manual_backing_pixel_zoom_page_and_checks() {
    let _phone = PhonePreview::enter();
    let mut window = TestWindow::sample();
    let portrait = egui::vec2(390., 844.);
    let landscape = egui::vec2(844., 390.);
    window.screen_size = portrait;
    window.scale = 2.;
    window.wait_for("(1/5)");
    window.time += 0.3;
    settle_checks(&mut window);
    let previous = window.photo_texture();
    tap_thumbnail(&mut window, 2);
    window.wait_for_texture_replacement(previous);
    tap_thumbnail(&mut window, 2);
    window.draw(Some(Key::Num1));
    window.draw(Some(Key::Equals));
    let source = window
        ._images
        .as_ref()
        .unwrap()
        .path()
        .join("02 Pelagic.png");
    let (width, height) = image::image_dimensions(source).unwrap();
    let expected = egui::vec2(width as f32, height as f32) * 1.25;
    for orientation in [portrait, landscape, portrait] {
        window.screen_size = orientation;
        window.draw(None);
        window.time += f64::from(window.ctx.global_style().animation_time) + 0.1;
        settle_checks(&mut window);
        let (canvas, photo) = window.photo_rects();
        assert_eq!(canvas.left() > 0., orientation == landscape);
        assert_eq!(focused_thumbnail_pages(&window), [2], "{orientation:?}");
        assert_eq!(checked_sample_pages(&window), [2], "{orientation:?}");
        let backing = photo.size() * window.ctx.pixels_per_point();
        assert!(
            (backing - expected).abs().max_elem() < 1.,
            "{orientation:?}: {backing:?} vs {expected:?}"
        );
    }
}

#[test]
fn phone_rotation_fits_spreads_before_reserving_chrome() {
    let _phone = PhonePreview::enter();
    let images = tempfile::tempdir().unwrap();
    for name in ["1.png", "2.png"] {
        image::RgbImage::new(750, 764)
            .save(images.path().join(name))
            .unwrap();
    }
    let mut window = TestWindow::open_with_settings(
        Some(images.path().join("1.png")),
        &crate::core::settings::Settings {
            spread: true,
            ..Default::default()
        },
    );
    window.monitor_size = Some(egui::vec2(402., 874.));
    window.screen_size = egui::vec2(402., 778.);
    window.wait_for("(1/2)");
    window.screen_size = egui::vec2(750., 382.);
    window.wait_for("(1–2/2)");
    window.time += 0.3;
    settle_checks(&mut window);
    let wait_for_pair = |window: &mut TestWindow, slot_width: f32| {
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(8);
        loop {
            window.draw(None);
            let widths: Vec<_> = window
                .paint
                .iter()
                .filter_map(|s| match &s.shape {
                    Shape::Mesh(m)
                        if window.is_photo_texture(m.texture_id)
                            && (s.clip_rect.width() - slot_width).abs() < 1. =>
                    {
                        Some(m.calc_bounds().width())
                    }
                    _ => None,
                })
                .collect();
            if widths.len() == 2 {
                return widths;
            }
            assert!(
                std::time::Instant::now() < deadline,
                "Both spread pages should be painted"
            );
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
    };
    let visible = wait_for_pair(&mut window, 297.);
    let fullscreen = window.titlebar_icon("fullscreen").rect.center();
    window.click(fullscreen);
    let full = wait_for_pair(&mut window, 375.);
    assert!(!window.titlebar_visible());
    assert!(
        full.iter()
            .zip(visible)
            .all(|(full, visible)| *full > visible)
    );
    window.click(egui::pos2(375., 191.));
    window.wait_for("(1–2/2)");
    window.screen_size = egui::vec2(402., 778.);
    window.wait_for("(1/2)");
}

#[test]
fn mobile_thumbnail_scrollbar_stays_hidden_even_when_the_rail_overflows() {
    let _phone = PhonePreview::enter();
    let mut window = TestWindow::sample();
    window.screen_size = egui::vec2(844., 230.);
    window.wait_for("(1/5)");
    for height in [230., 520.] {
        window.screen_size.y = height;
        window.draw(None);
        window.time += 1.;
        window.draw(None);
        let canvas = window.photo_rects().0;
        let has_handle = window.paint.iter().any(|s| {
            matches!(&s.shape, Shape::Rect(r)
                if (r.rect.right() - canvas.left()).abs() <= 1.
                    && r.rect.width() <= 10.
                    && (10. ..canvas.height() - 6.).contains(&r.rect.height())
                    && r.fill.r() > 0 && r.fill.a() > 0)
        });
        assert!(!has_handle, "rail in a {height}-point window");
    }
}

#[test]
fn landscape_rails_scroll_independently_and_follow_photo_navigation() {
    let _phone = PhonePreview::enter();
    let mut window = TestWindow::sample();
    window.screen_size = egui::vec2(744., 230.);
    window.wait_for("(1/5)");
    window.time += 0.3;
    settle_checks(&mut window);
    let canvas = window.photo_rects().0;
    let first = window.label_position("1");
    let second = window.label_position("2");
    assert!(first.x < canvas.left() && second.y > first.y);
    assert!((first.x - second.x).abs() < 1.);
    assert_eq!(canvas.bottom(), window.screen_size.y);
    let right = window.titlebar_icon("spread").rect;
    assert!(right.left() >= canvas.right());

    for start in [first, right.center()] {
        let destination = egui::pos2(canvas.center().x, start.y);
        drag_touch(&mut window, start, destination - start);
        settle_checks(&mut window);
        assert_eq!(focused_thumbnail_pages(&window), [1]);
        assert!(checked_sample_pages(&window).is_empty());
        assert_eq!(window.photo_rects().0, canvas);
    }

    let top = egui::pos2(first.x, canvas.top() + 4.);
    let bottom = egui::pos2(first.x, canvas.bottom() - 7.);
    drag_touch(&mut window, bottom, top - bottom);
    for _ in 0..10 {
        window.draw(None);
    }
    assert!(window.draw(None).0.contains("(1/5)"));
    let fifth = window.label_position("5");
    assert!(fifth.x < canvas.left() && canvas.y_range().contains(fifth.y));
    tap_thumbnail(&mut window, 5);
    window.wait_for("(5/5)");
    tap_thumbnail(&mut window, 5);
    assert_eq!(checked_sample_pages(&window), [5]);

    window.draw(Some(Key::ArrowRight));
    window.wait_for("(1/5)");
    assert!(canvas.y_range().contains(window.label_position("1").y));
    let scroll_right = egui::vec2(0., -canvas.height() + 14.);
    let start = egui::pos2(right.center().x, canvas.bottom() - 7.);
    for _ in 0..5 {
        drag_touch(&mut window, start, scroll_right);
    }
    let bookmark = window.titlebar_icon("bookmark").rect;
    assert!(bookmark.bottom() <= canvas.bottom() && bookmark.left() >= canvas.right());
    assert_eq!(focused_thumbnail_pages(&window), [1]);

    window.screen_size = egui::vec2(390., 844.);
    window.wait_for("(1/5)");
    settle_checks(&mut window);
    let portrait = window.photo_rects().0;
    assert_eq!(portrait.left(), 0.);
    assert!(window.label_position("1").y > portrait.bottom());
    assert_eq!(checked_sample_pages(&window), [5]);
}

#[test]
fn phone_thumbnail_repeated_taps_keep_random_mode_checks_disabled() {
    let _phone = PhonePreview::enter();
    let mut window = TestWindow::sample_with_settings(&crate::core::settings::Settings {
        language: crate::i18n::Language::English,
        toast_ms: 5_000,
        ..Default::default()
    });
    window.screen_size = egui::vec2(390., 844.);
    window.wait_for("(1/5)");
    window.time += 0.25;
    settle_checks(&mut window);
    window.click(window.titlebar_icon("random").rect.center());
    window.wait_for("Random order: On");

    for page in [1, 1, 2, 2] {
        tap_thumbnail(&mut window, page);
        assert!(checked_sample_pages(&window).is_empty());
        assert_eq!(focused_thumbnail_pages(&window), [page]);
    }
    assert!(
        window
            .draw(None)
            .0
            .contains(crate::i18n::tr("checks-are-not-available-in-random-mode"))
    );
}

#[test]
fn desktop_current_thumbnail_clicks_keep_existing_check_state() {
    let mut window = TestWindow::sample();
    window.reveal_controls();
    window.wait_for("(1/5)");
    for page in [1, 1, 2, 2] {
        window.click(window.label_position(&page.to_string()));
        settle_checks(&mut window);
        assert!(checked_sample_pages(&window).is_empty());
        assert_eq!(focused_thumbnail_pages(&window), [page]);
    }
    window.draw(Some(Key::Space));
    settle_checks(&mut window);
    assert_eq!(checked_sample_pages(&window), [2]);
    window.click(window.label_position("2"));
    settle_checks(&mut window);
    assert_eq!(checked_sample_pages(&window), [2]);
}

#[test]
fn phone_bars_stay_visible_and_fullscreen_taps_restore_them() {
    let _phone = PhonePreview::enter();
    let mut window = TestWindow::sample();
    window.screen_size = egui::vec2(390., 844.);
    window.wait_for("(1/5)");
    window.time += 5.;
    window.click(egui::pos2(195., 400.));
    window.draw(Some(Key::H));
    window.draw(Some(Key::I));
    window.draw(Some(Key::I));
    window.draw(None);
    assert!(window.titlebar_visible());
    assert!(window.draw(None).0.contains("(1/5)"));
    let normal_canvas = window.photo_rects().0;
    assert!(normal_canvas.top() > 0. && normal_canvas.bottom() < window.screen_size.y);
    assert!(
        window
            .ctx
            .read_response(egui::Id::unique(("titlebar", "pin")))
            .is_none()
    );

    for position in [
        egui::pos2(5., 5.),
        egui::pos2(195., 400.),
        egui::pos2(385., 839.),
    ] {
        let fullscreen = window.titlebar_icon("fullscreen").rect.center();
        window.click(fullscreen);
        window.draw(None);
        assert!(!window.titlebar_visible());
        assert_eq!(window.photo_rects().0, window.ctx.viewport_rect());
        window.click(position);
        window.draw(None);
        assert!(window.titlebar_visible());
        assert_eq!(window.photo_rects().0, normal_canvas);
    }

    window.draw(Some(Key::I));
    window.draw(Some(Key::F));
    window.draw(None);
    assert!(!window.titlebar_visible());
    window.click(egui::pos2(50., 100.));
    window.draw(None);
    assert!(window.titlebar_visible());

    window.draw(Some(Key::I));
    window.draw(Some(Key::F));
    let hold = egui::pos2(195., 400.);
    window.pointer(hold.x, hold.y);
    window.draw_events(
        vec![
            Event::Touch {
                device_id: egui::TouchDeviceId(2),
                id: egui::TouchId(2),
                phase: egui::TouchPhase::Start,
                pos: hold,
                force: None,
            },
            Event::PointerButton {
                pos: hold,
                button: egui::PointerButton::Primary,
                pressed: true,
                modifiers: egui::Modifiers::NONE,
            },
        ],
        egui::Modifiers::NONE,
    );
    window.time += 1.;
    window.draw(None);
    window.draw_events(
        vec![
            Event::Touch {
                device_id: egui::TouchDeviceId(2),
                id: egui::TouchId(2),
                phase: egui::TouchPhase::End,
                pos: hold,
                force: None,
            },
            Event::PointerButton {
                pos: hold,
                button: egui::PointerButton::Primary,
                pressed: false,
                modifiers: egui::Modifiers::NONE,
            },
            Event::PointerGone,
        ],
        egui::Modifiers::NONE,
    );
    for _ in 0..3 {
        window.draw(None);
    }
    assert!(window.menu_tile("fullscreen").is_none());
    let open = window.menu_tile("open").expect("Long press opens the menu");
    window.click(open.rect.center());
    window.wait_for(crate::i18n::tr("open-folder"));
    assert!(window.menu_tile("open").is_none());
}

#[test]
fn phone_horizontal_drags_pan_when_zoomed_and_swipe_at_fit_or_fullscreen() {
    let _phone = PhonePreview::enter();
    let mut window = TestWindow::sample();
    window.screen_size = egui::vec2(390., 844.);
    window.wait_for("(1/5)");
    let start = egui::pos2(280., 400.);
    drag_touch(&mut window, start, egui::vec2(-160., 5.));
    window.wait_for("(2/5)");
    assert!(window.titlebar_visible());
    drag_touch(&mut window, egui::pos2(110., 400.), egui::vec2(160., -5.));
    window.wait_for("(1/5)");

    for _ in 0..4 {
        window.draw(Some(Key::Equals));
    }
    let zoomed = window.photo_rects().1;
    assert!(zoomed.width() > window.photo_rects().0.width());
    drag_touch(&mut window, start, egui::vec2(5., 80.));
    let panned = window.photo_rects().1;
    assert!(panned.center().y > zoomed.center().y + 50.);
    assert!(window.draw(None).0.contains("(1/5)"));
    drag_touch(&mut window, start, egui::vec2(-160., 0.));
    let horizontally_panned = window.photo_rects().1;
    assert!(horizontally_panned.center().x < panned.center().x - 100.);
    assert!((horizontally_panned.width() - panned.width()).abs() < 1.);
    assert!((horizontally_panned.height() - panned.height()).abs() < 1.);
    assert!(window.draw(None).0.contains("(1/5)"));

    window.draw(Some(Key::Num0));
    window.draw(None);
    assert!(
        window
            .photo_rects()
            .0
            .expand(1.)
            .contains_rect(window.photo_rects().1)
    );
    let previous = window.photo_texture();
    drag_touch(&mut window, start, egui::vec2(-160., 0.));
    window.wait_for("(2/5)");
    window.wait_for_texture_replacement(previous);

    window.draw(Some(Key::F));
    window.draw(None);
    drag_touch(&mut window, start, egui::vec2(-160., 0.));
    assert!(
        !window.titlebar_visible(),
        "A swipe must not exit fullscreen"
    );
    window.click(egui::pos2(195., 400.));
    window.wait_for("(3/5)");
    assert!(window.titlebar_visible());
}

#[test]
fn phone_pinch_and_two_finger_pan_do_not_swipe_or_exit_fullscreen() {
    let _phone = PhonePreview::enter();
    let mut window = TestWindow::sample();
    window.screen_size = egui::vec2(390., 844.);
    window.wait_for("(1/5)");
    window.draw(Some(Key::F));
    window.draw(None);
    let before = window.photo_rects().1;
    let touch = |id, phase, pos| Event::Touch {
        device_id: egui::TouchDeviceId(1),
        id: egui::TouchId(id),
        phase,
        pos,
        force: None,
    };
    let first = egui::pos2(160., 400.);
    let second = egui::pos2(230., 400.);
    window.draw_events(
        vec![
            Event::PointerMoved(first),
            Event::PointerButton {
                pos: first,
                button: egui::PointerButton::Primary,
                pressed: true,
                modifiers: egui::Modifiers::NONE,
            },
            touch(1, egui::TouchPhase::Start, first),
        ],
        egui::Modifiers::NONE,
    );
    window.draw_events(
        vec![touch(2, egui::TouchPhase::Start, second)],
        egui::Modifiers::NONE,
    );
    let moved_first = egui::pos2(60., 430.);
    let moved_second = egui::pos2(260., 430.);
    window.draw_events(
        vec![
            Event::PointerMoved(moved_first),
            touch(1, egui::TouchPhase::Move, moved_first),
            touch(2, egui::TouchPhase::Move, moved_second),
        ],
        egui::Modifiers::NONE,
    );
    window.draw(None);
    let after = window.photo_rects().1;
    assert!(
        after.width() > before.width() * 2.,
        "before={before:?}, after={after:?}, touch={:?}",
        window.ctx.input(|i| i.multi_touch())
    );
    assert!(after.center().x < before.center().x - 20.);
    assert!(after.center().y > before.center().y + 20.);
    window.draw_events(
        vec![
            touch(1, egui::TouchPhase::End, moved_first),
            touch(2, egui::TouchPhase::End, moved_second),
            Event::PointerButton {
                pos: moved_first,
                button: egui::PointerButton::Primary,
                pressed: false,
                modifiers: egui::Modifiers::NONE,
            },
            Event::PointerGone,
        ],
        egui::Modifiers::NONE,
    );
    window.draw(None);
    assert!(!window.titlebar_visible());
    window.click(egui::pos2(195., 400.));
    window.wait_for("(1/5)");
    assert!(window.titlebar_visible());
}

#[test]
fn tablet_settings_adapt_to_rotation_and_split_screen() {
    let _mobile = PhonePreview::enter();
    let mut window = TestWindow::sample();
    window.screen_size = egui::vec2(834., 1194.);
    window.wait_for("(1/5)");
    window.open_settings();
    for _ in 0..3 {
        window.draw(None);
    }
    let text = window.draw(None).0;
    assert!(
        text.lines()
            .any(|line| line == crate::i18n::tr("keyboard-shortcuts"))
    );
    for hidden in ["connections", "mouse"] {
        assert!(
            !text.lines().any(|line| line == crate::i18n::tr(hidden)),
            "{hidden}: {text}"
        );
    }
    window.click(window.label_position(crate::i18n::tr("data")));
    window.draw(None);

    for (size, sidebar) in [
        (egui::vec2(507., 1194.), false),
        (egui::vec2(1194., 834.), true),
        (egui::vec2(600., 834.), false),
        (egui::vec2(834., 1194.), true),
    ] {
        window.screen_size = size;
        for _ in 0..4 {
            window.draw(None);
        }
        let text = window.draw(None).0;
        assert!(
            text.contains(crate::i18n::tr("export-settings")),
            "{size:?}: {text}"
        );
        assert_eq!(
            text.lines()
                .any(|line| line == crate::i18n::tr("keyboard-shortcuts")),
            sidebar,
            "Category navigation at {size:?}: {text}"
        );
        for hidden in ["connections", "mouse"] {
            assert!(
                !text.lines().any(|line| line == crate::i18n::tr(hidden)),
                "{hidden}: {text}"
            );
        }
        let close = window
            .ctx
            .read_response(egui::Id::unique(("titlebar", "settings-close")))
            .unwrap();
        assert!(window.ctx.viewport_rect().contains_rect(close.rect));
        assert!(close.rect.width() >= 44. && close.rect.height() >= 44.);
    }
    assert!(!window.started_window_drag());
}

#[test]
fn phone_uses_desktop_bars_without_zoom_and_hides_desktop_commands() {
    let _phone = PhonePreview::enter();
    let mut window = TestWindow::sample();
    for width in [320., 390., 430., 844., 1200.] {
        window.screen_size = egui::vec2(width, 844.);
        for _ in 0..4 {
            window.draw(None);
        }
        let screen = window.ctx.viewport_rect();
        let landscape = screen.width() > screen.height();
        assert_eq!(
            window
                .ctx
                .read_response(egui::Id::unique(("titlebar", "spread")))
                .is_some(),
            landscape,
            "Spread control visibility at {width} points"
        );
        for name in ["orientation", "fullscreen", "open", "menu", "random"] {
            let response = window
                .ctx
                .read_response(egui::Id::unique(("titlebar", name)))
                .unwrap_or_else(|| panic!("Missing phone control: {name}"));
            assert!(
                screen.contains_rect(response.rect),
                "{name} outside {width}-point screen: {:?}",
                response.rect
            );
            assert!(response.rect.width() >= 44. && response.rect.height() >= 44.);
        }
        for name in ["slideshow", "share", "metadata", "trash"] {
            assert!(
                window
                    .ctx
                    .read_response(egui::Id::unique(("titlebar", name)))
                    .is_some(),
                "Missing phone status command: {name}"
            );
        }
        assert!(
            window
                .ctx
                .memory(|m| m.area_rect(egui::Id::unique("thumbnails")))
                .is_some()
        );
        assert!(
            window
                .ctx
                .read_response(egui::Id::unique("zoom-value"))
                .is_none()
        );
        for name in ["close", "reveal", "move", "settings"] {
            assert!(
                window
                    .ctx
                    .read_response(egui::Id::unique(("titlebar", name)))
                    .is_none(),
                "{name} shown on a phone"
            );
        }
        let menu = window
            .ctx
            .read_response(egui::Id::unique(("titlebar", "menu")))
            .unwrap()
            .rect
            .center();
        window.click(menu);
        for _ in 0..3 {
            window.draw(None);
        }
        for action in [
            "open",
            "settings",
            "rotate-right",
            "rotate-left",
            "convert-images",
            "trash",
            "undo-trash",
        ] {
            assert!(
                window
                    .ctx
                    .read_response(egui::Id::unique(("menu-command", action)))
                    .is_some(),
                "Missing phone menu action: {action}"
            );
        }
        let open = window
            .ctx
            .read_response(egui::Id::unique(("menu-command", "open")))
            .unwrap();
        assert!(screen.contains_rect(open.rect));
        window.draw(Some(Key::Escape));
    }
    let menu = window
        .ctx
        .read_response(egui::Id::unique(("titlebar", "menu")))
        .unwrap()
        .rect
        .center();
    window.click(menu);
    let (text, _) = window.draw(None);
    assert!(!text.contains("새 창") && !text.contains("최소화"));
    for action in [
        "new-window",
        "metadata",
        "bookmark",
        "move",
        "reveal",
        "minimize",
        "close-window",
        "recent",
        "open-image",
        "folder",
    ] {
        assert!(
            window
                .ctx
                .read_response(egui::Id::unique(("menu-command", action)))
                .is_none(),
            "{action} shown on a phone"
        );
    }
    assert!(!window.started_window_drag());
}

#[test]
fn phone_orientation_toggle_cycles_through_all_modes() {
    let _phone = PhonePreview::enter();
    let mut window = TestWindow::sample();
    window.screen_size = egui::vec2(390., 844.);
    window.wait_for("(1/5)");
    let store = Store::in_directories(
        window._storage.path().join("config"),
        window._storage.path().join("state"),
    );
    for mode in ["portrait", "landscape", "auto"] {
        let toggle = window
            .ctx
            .read_response(egui::Id::unique(("titlebar", "orientation")))
            .unwrap();
        window.click(toggle.rect.center());
        let text = window.draw(None).0;
        let label = crate::i18n::tr(match mode {
            "portrait" => "orientation-portrait",
            "landscape" => "orientation-landscape",
            _ => "orientation-auto",
        });
        assert!(text.contains(label), "Missing {label}: {text}");
        assert_eq!(store.load().unwrap().orientation, mode);
    }
}

#[test]
fn window_mode_hides_orientation_and_preserves_saved_preference_and_keys() {
    let _phone = PhonePreview::enter();
    let mut settings = crate::core::settings::Settings {
        orientation: "portrait".into(),
        language: crate::i18n::Language::Korean,
        ..Default::default()
    };
    settings
        .keyboard_shortcuts
        .as_mut()
        .unwrap()
        .push(crate::core::settings::KeyboardShortcut {
            action: "orientation".into(),
            key: "F9".into(),
        });
    let mut window = TestWindow::sample_with_settings(&settings);
    window.screen_size = egui::vec2(560., 1400.);
    window.wait_for("(1/5)");
    let store = Store::in_directories(
        window._storage.path().join("config"),
        window._storage.path().join("state"),
    );
    let saved = serde_json::to_value(store.load().unwrap()).unwrap();
    let orientation = egui::Id::unique(("titlebar", "orientation"));
    assert!(window.ctx.read_response(orientation).is_some());
    let menu = window
        .ctx
        .read_response(egui::Id::unique(("titlebar", "menu")))
        .unwrap();
    window.click(menu.rect.center());

    for state in [Some(true), None, Some(false)] {
        window.app.set_mobile_windowed_for_test(state);
        for _ in 0..3 {
            window.draw(None);
        }
        let available = state == Some(false);
        for id in [
            "orientation-auto",
            "orientation-portrait",
            "orientation-landscape",
        ] {
            assert_eq!(
                window
                    .ctx
                    .read_response(egui::Id::unique(("menu-command", id)))
                    .is_some(),
                false,
                "{id} in {state:?}"
            );
        }
        assert_eq!(serde_json::to_value(store.load().unwrap()).unwrap(), saved);
        window.draw(Some(Key::Escape));
        for _ in 0..3 {
            window.draw(None);
        }
        assert_eq!(window.ctx.read_response(orientation).is_some(), available);
        let menu = window
            .ctx
            .read_response(egui::Id::unique(("titlebar", "menu")))
            .unwrap();
        window.click(menu.rect.center());
    }
    window.draw(Some(Key::Escape));
    window.app.set_mobile_windowed_for_test(Some(true));
    window.draw(Some(Key::F9));
    assert_eq!(serde_json::to_value(store.load().unwrap()).unwrap(), saved);

    window.screen_size = egui::vec2(1200., 900.);
    window.app.set_mobile_windowed_for_test(Some(false));
    for _ in 0..3 {
        window.draw(None);
    }
    assert!(window.ctx.read_response(orientation).is_some());
    window.draw(Some(Key::F9));
    let restored = store.load().unwrap();
    assert_eq!(restored.orientation, "landscape");
    assert_eq!(
        serde_json::to_value(restored.keyboard_shortcuts).unwrap(),
        saved["keyboard_shortcuts"]
    );
}

#[test]
fn desktop_keeps_zoom_and_uses_platform_window_buttons_without_orientation() {
    let mut window = TestWindow::sample();
    window.reveal_controls();
    window.wait_for("(1/5)");
    assert!(
        window
            .ctx
            .read_response(egui::Id::unique("zoom-value"))
            .is_some()
    );
    for name in ["close", "minimize"] {
        assert_eq!(
            window
                .ctx
                .read_response(egui::Id::unique(("titlebar", name)))
                .is_some(),
            !cfg!(target_os = "macos"),
            "unexpected desktop button state for {name}"
        );
    }
    for name in ["orientation", "share"] {
        assert!(
            window
                .ctx
                .read_response(egui::Id::unique(("titlebar", name)))
                .is_none(),
            "{name} shown on desktop"
        );
    }
}

#[test]
fn phone_settings_show_data_resets_and_file_transfer() {
    let _phone = PhonePreview::enter();
    let mut window = TestWindow::sample();
    window.screen_size = egui::vec2(390., 844.);
    window.wait_for("(1/5)");
    window.draw(None);
    let store = Store::in_directories(
        window._storage.path().join("config"),
        window._storage.path().join("state"),
    );
    assert_eq!(store.recent().unwrap().len(), 1);

    window.open_settings();
    window.draw(None);
    window.click(window.label_position(crate::i18n::tr("general")));
    window.draw(None);
    window.click(window.label_position(crate::i18n::tr("data")));
    let text = window.draw(None).0;
    for key in ["reset-settings", "reset-data", "reset-everything"] {
        assert!(text.contains(crate::i18n::tr(key)), "Missing {key}: {text}");
    }
    assert!(text.contains(crate::i18n::tr("export-settings")));
    assert!(text.contains(crate::i18n::tr("import-settings")));

    let row = window.label_position(crate::i18n::tr("reset-data"));
    let button = window
        .paint
        .iter()
        .filter_map(|s| match &s.shape {
            Shape::Text(t) if t.galley.job.text == crate::i18n::tr("reset-dialog") => {
                Some(t.visual_bounding_rect().center())
            }
            _ => None,
        })
        .min_by(|a, b| (a.y - row.y).abs().total_cmp(&(b.y - row.y).abs()))
        .unwrap();
    window.click(button);
    window.draw(None);
    let text = window.draw(None).0;
    assert!(
        text.contains(crate::i18n::tr("reset-data-confirm")),
        "{text}"
    );
    window.click(window.label_position(crate::i18n::tr("reset")));
    window.draw(None);
    assert!(store.recent().unwrap().is_empty());
}

#[test]
fn phone_preview_remembers_and_reopens_recent_folders() {
    let _phone = PhonePreview::enter();
    let mut window = TestWindow::sample();
    window.screen_size = egui::vec2(320., 568.);
    window.wait_for("(1/5)");
    window.draw(None);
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
    assert_eq!(store.recent().unwrap(), std::slice::from_ref(&dir));

    window.draw(Some(Key::ArrowRight));
    window.wait_for("(2/5)");

    let menu = window
        .ctx
        .read_response(egui::Id::unique(("titlebar", "menu")))
        .unwrap();
    window.click(menu.rect.center());
    for _ in 0..3 {
        window.draw(None);
    }
    let recent = window
        .ctx
        .read_response(egui::Id::unique(("menu-command", "open")))
        .unwrap();
    window.click(recent.rect.center());
    for _ in 0..4 {
        window.draw(None);
    }
    let folder = window
        .ctx
        .read_response(egui::Id::unique(("recent-folder", &dir)))
        .unwrap();
    window.click(folder.rect.center());
    window.wait_for("(2/5)");
    assert!(
        window
            .ctx
            .read_response(egui::Id::unique(("titlebar", "library-folder")))
            .is_none(),
        "Recent overlay did not close"
    );

    window.app = Viewer::new(
        &CreationContext::_new_kittest(window.ctx.clone()),
        None,
        Ok(store),
    );
    for _ in 0..4 {
        window.draw(None);
    }
    let screen = window.ctx.viewport_rect();
    for action in ["library-open", "library-folder"] {
        let button = window
            .ctx
            .read_response(egui::Id::unique(("titlebar", action)))
            .unwrap();
        assert!(screen.contains_rect(button.rect));
    }
    let folder = window
        .ctx
        .read_response(egui::Id::unique(("recent-folder", &dir)))
        .unwrap();
    assert!(screen.contains_rect(folder.rect));
    window.click(folder.rect.center());
    window.wait_for("(2/5)");
}
