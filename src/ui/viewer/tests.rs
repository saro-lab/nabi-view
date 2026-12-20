#[test]
fn shortcut_editing_and_search_block_repeated_quit_and_native_close() {
    use eframe::App;
    let root = crate::test_support::root();
    std::fs::create_dir_all(&root).unwrap();
    for editing in [false, true] {
        let directory = tempfile::tempdir_in(&root).unwrap();
        let ctx = egui::Context::default();
        let store = Store::in_directories(
            directory.path().join("config"),
            directory.path().join("state"),
        );
        let signal = store.close_signal_path();
        let mut app = Viewer::new(
            &eframe::CreationContext::_new_kittest(ctx.clone()),
            None,
            Ok(store),
        );
        app.library.open = false;
        app.settings_open = true;
        if editing {
            app.shortcut_editor = Some(settings::ShortcutEditor {
                index: None,
                action: "open".into(),
                key: String::new(),
                listening: true,
                error: String::new(),
            });
        } else {
            app.shortcut_search = Some(String::new());
        }
        let modifiers = egui::Modifiers {
            command: true,
            mac_cmd: cfg!(target_os = "macos"),
            ctrl: !cfg!(target_os = "macos"),
            ..Default::default()
        };
        let _ = ctx.run_pass(
            egui::RawInput {
                events: vec![egui::Event::Key {
                    key: if cfg!(target_os = "macos") {
                        Key::SuperLeft
                    } else {
                        Key::ControlLeft
                    },
                    physical_key: None,
                    pressed: true,
                    repeat: false,
                    modifiers,
                }],
                ..Default::default()
            },
            |ctx| app.keyboard(ctx),
        );
        if editing {
            assert!(app.shortcut_editor.as_ref().unwrap().listening);
            assert!(app.shortcut_editor.as_ref().unwrap().key.is_empty());
        } else {
            assert!(app.shortcut_search.as_ref().unwrap().is_empty());
        }
        for _ in 0..3 {
            let input = egui::RawInput {
                events: vec![
                    egui::Event::ModifiersChanged(modifiers),
                    egui::Event::Key {
                        key: Key::Q,
                        physical_key: None,
                        pressed: true,
                        repeat: false,
                        modifiers,
                    },
                ],
                ..Default::default()
            };
            let output = ctx.run_pass(input, |ctx| app.keyboard(ctx));
            assert!(
                !output
                    .viewport_output
                    .values()
                    .any(|v| v.commands.contains(&egui::ViewportCommand::Close))
            );
            assert!(!signal.exists(), "capture broadcast a quit request");
        }
        assert_eq!(
            if editing {
                &app.shortcut_editor.as_ref().unwrap().key
            } else {
                app.shortcut_search.as_ref().unwrap()
            },
            "Primary+Q"
        );
        let mut input = egui::RawInput::default();
        input
            .viewports
            .get_mut(&egui::ViewportId::ROOT)
            .unwrap()
            .events
            .push(egui::ViewportEvent::Close);
        let output = ctx.run_ui(input.clone(), |ui| {
            let mut frame = eframe::Frame::_new_kittest();
            app.logic(ui.ctx(), &mut frame);
            app.ui(ui, &mut frame);
        });
        assert!(
            output
                .viewport_output
                .values()
                .any(|v| v.commands.contains(&egui::ViewportCommand::CancelClose))
        );
        input
            .viewports
            .get_mut(&egui::ViewportId::ROOT)
            .unwrap()
            .minimized = Some(true);
        let output = ctx.run_logic(&input, |ctx| {
            app.logic(ctx, &mut eframe::Frame::_new_kittest());
        });
        assert!(
            output
                .viewport_commands
                .values()
                .any(|commands| { commands.contains(&egui::ViewportCommand::CancelClose) })
        );
        app.closing_all = true;
        let output = ctx.run_ui(input, |ui| {
            let mut frame = eframe::Frame::_new_kittest();
            app.logic(ui.ctx(), &mut frame);
            app.ui(ui, &mut frame);
        });
        assert!(
            !output
                .viewport_output
                .values()
                .any(|v| v.commands.contains(&egui::ViewportCommand::CancelClose))
        );
    }
}

#[test]
fn hidden_window_processes_close_all_without_ui() {
    use eframe::App;
    use std::time::{Duration, Instant};

    let root = crate::test_support::root();
    std::fs::create_dir_all(&root).unwrap();
    let directory = tempfile::tempdir_in(root).unwrap();
    let ctx = egui::Context::default();
    let mut app = Viewer::new(
        &eframe::CreationContext::_new_kittest(ctx.clone()),
        None,
        Err(String::new()),
    );
    let path = directory.path().join("close-all");
    app.close_signal = Some(crate::platform::close_signal::CloseSignal::new(
        path.clone(),
        ctx.clone(),
    ));
    let mut sender = crate::platform::close_signal::CloseSignal::new(path, ctx.clone());
    let mut input = egui::RawInput {
        focused: false,
        ..Default::default()
    };
    input
        .viewports
        .get_mut(&egui::ViewportId::ROOT)
        .unwrap()
        .minimized = Some(true);
    sender.broadcast().unwrap();
    let deadline = Instant::now() + Duration::from_secs(3);
    loop {
        let output = ctx.run_logic(&input, |ctx| {
            app.logic(ctx, &mut eframe::Frame::_new_kittest());
        });
        if output
            .viewport_commands
            .values()
            .any(|commands| commands.contains(&egui::ViewportCommand::Close))
        {
            break;
        }
        assert!(Instant::now() < deadline, "hidden window ignored close-all");
        std::thread::sleep(Duration::from_millis(10));
    }
    assert!(app.closing_all);
}

#[test]
fn mobile_safe_area_is_applied_once_to_viewport_content_and_popups() {
    let ctx = egui::Context::default();
    let screen = Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(390., 844.));
    let safe = Rect::from_min_max(egui::pos2(0., 59.), egui::pos2(390., 810.));
    let native = egui::SafeAreaInsets(egui::epaint::MarginF32 {
        top: 59.,
        bottom: 34.,
        ..Default::default()
    });
    let pointer = egui::pos2(120., 200.);
    for native_insets in [Some(native), None] {
        let mut input = egui::RawInput {
            screen_rect: Some(screen),
            safe_area_insets: native_insets,
            events: vec![egui::Event::PointerMoved(pointer)],
            ..Default::default()
        };
        input
            .viewports
            .get_mut(&egui::ViewportId::ROOT)
            .unwrap()
            .native_pixels_per_point = Some(3.);
        prepare_mobile_safe_area(&ctx, &mut input, [177., 0., 102., 0.]);
        assert_eq!(input.screen_rect, Some(safe));
        assert_eq!(input.safe_area_insets, Some(Default::default()));
        let _ = ctx.run_ui(input, |ui| {
            assert_eq!(ui.ctx().viewport_rect(), safe);
            assert_eq!(ui.ctx().content_rect(), safe);
            assert_eq!(ui.max_rect(), safe);
            assert_eq!(ui.ctx().pointer_latest_pos(), Some(pointer));
            let clip = egui::Area::new(egui::Id::unique("safe-area-popup"))
                .fixed_pos(safe.min)
                .show(ui.ctx(), |popup| popup.clip_rect())
                .inner;
            assert_eq!(clip, safe);
        });
    }
    let mut input = egui::RawInput::default();
    prepare_mobile_safe_area(&ctx, &mut input, [177., 0., 102., 0.]);
    assert_eq!(input.safe_area_insets, Some(Default::default()));
}

#[test]
fn open_path_keeps_missing_paths_and_distinct_files() {
    let root = crate::test_support::root();
    std::fs::create_dir_all(&root).unwrap();
    let folder = tempfile::tempdir_in(root).unwrap();
    let missing = folder.path().join("missing.png");
    assert_eq!(normalize_open_path(missing.clone()), missing);
    let lower = folder.path().join("image.png");
    let upper = folder.path().join("IMAGE.PNG");
    std::fs::write(&lower, b"lower").unwrap();
    if !upper.exists() {
        std::fs::write(&upper, b"upper").unwrap();
        assert_ne!(normalize_open_path(lower), normalize_open_path(upper));
    }
}

#[cfg(unix)]
#[test]
fn open_path_preserves_symlink_entry_and_its_folder() {
    let root = crate::test_support::root();
    std::fs::create_dir_all(&root).unwrap();
    let folder = tempfile::tempdir_in(root).unwrap();
    let target_dir = folder.path().join("target");
    std::fs::create_dir(&target_dir).unwrap();
    let target = target_dir.join("image.png");
    std::fs::write(&target, b"original").unwrap();
    let link = folder.path().join("selected.png");
    std::os::unix::fs::symlink(&target, &link).unwrap();
    assert_eq!(
        normalize_open_path(link),
        folder.path().canonicalize().unwrap().join("selected.png")
    );
    assert_eq!(std::fs::read(target).unwrap(), b"original");
}

#[test]
fn adaptive_spreads_follow_monitor_aspect_and_never_skip_pages() {
    assert!(width_limited([2400, 1000], egui::vec2(1920., 1080.)));
    assert!(width_limited([1600, 1200], egui::vec2(1920., 1080.)));
    assert!(!width_limited([800, 1200], egui::vec2(1920., 1080.)));
    assert!(width_limited([1600, 1200], egui::vec2(1080., 1920.)));
    assert!(!width_limited([0, 100], egui::vec2(1920., 1080.)));
    for mask in 0u32..128 {
        for cover in [false, true] {
            let span = |i| adaptive_focus_span(i, 7, true, cover, false, |j| mask & (1 << j) != 0);
            let mut i = 0;
            let mut visited = Vec::new();
            let mut groups = Vec::new();
            loop {
                let (a, b) = span(i);
                groups.push((a, b));
                visited.extend(a..=b);
                for member in a..=b {
                    assert_eq!(span(member), (a, b));
                }
                if b == 6 {
                    break;
                }
                i = b + 1;
            }
            assert_eq!(visited, (0..7).collect::<Vec<_>>());
            for pair in groups.windows(2) {
                assert_eq!(span(pair[1].0 - 1), pair[0]);
            }
        }
    }
}

#[test]
fn random_cycles_visit_every_file_and_reconcile_changes() {
    let ctx = egui::Context::default();
    let mut app = Viewer::new(
        &eframe::CreationContext::_new_kittest(ctx.clone()),
        None,
        Err(String::new()),
    );
    app.files = (0..9).map(|i| PathBuf::from(format!("{i}.png"))).collect();
    let expected: HashSet<_> = app.files.iter().cloned().collect();
    app.run("random", &ctx);
    for _ in 0..3 {
        let mut seen = HashSet::new();
        for _ in 0..9 {
            assert!(seen.insert(app.files[app.focus_index].clone()));
            app.move_page(&ctx, true);
        }
        assert_eq!(seen, expected);
    }
    let current = app.files[app.focus_index].clone();
    let mut live = app.files.clone();
    live.remove(4);
    live.push("added.png".into());
    app.refresh_folder(live.clone(), &[]);
    assert_eq!(app.files[app.focus_index], current);
    assert_eq!(
        app.files.iter().collect::<HashSet<_>>(),
        live.iter().collect()
    );
    assert_eq!(app.files.last().unwrap(), &PathBuf::from("added.png"));
    app.run("random", &ctx);
    assert!(
        app.files
            .windows(2)
            .all(|p| media::compare_file_names(&p[0], &p[1]).is_le())
    );
    assert_eq!(app.files[app.focus_index], current);
}

#[test]
fn slideshow_interval_shortcuts_repeat_with_configured_timing_and_stop() {
    for (key, action, step) in [
        (Key::Comma, "slideshow-decrease", -100),
        (Key::Period, "slideshow-increase", 100),
        (Key::K, "slideshow-increase", 100),
    ] {
        let ctx = egui::Context::default();
        let mut app = Viewer::new(
            &eframe::CreationContext::_new_kittest(ctx.clone()),
            None,
            Err(String::new()),
        );
        app.settings.key_delay_ms = 400;
        app.library.open = false;
        app.settings.key_repeat_ms = 200;
        if key == Key::K {
            app.save_shortcut_rows(vec![KeyboardShortcut {
                action: action.into(),
                key: "K".into(),
            }])
            .unwrap();
        }
        let event = |pressed, repeat| egui::Event::Key {
            key,
            physical_key: None,
            pressed,
            repeat,
            modifiers: egui::Modifiers::NONE,
        };
        let tick = |app: &mut Viewer, time, events, focused| {
            let _ = ctx.run_pass(
                egui::RawInput {
                    time: Some(time),
                    events,
                    focused,
                    ..Default::default()
                },
                |ctx| app.keyboard(ctx),
            );
        };
        let expected = |count| (1000 + step * count) as u32;
        tick(&mut app, 0., vec![event(true, false)], true);
        assert_eq!(app.settings.slide_ms, expected(1));
        tick(&mut app, 0.2, vec![event(true, true)], true);
        tick(&mut app, 0.39, vec![], true);
        assert_eq!(
            app.settings.slide_ms,
            expected(1),
            "OS repeat bypassed hold delay"
        );
        tick(&mut app, 0.41, vec![], true);
        assert_eq!(app.settings.slide_ms, expected(2));
        tick(&mut app, 0.60, vec![], true);
        assert_eq!(
            app.settings.slide_ms,
            expected(2),
            "Repeat interval was ignored"
        );
        tick(&mut app, 0.62, vec![], true);
        assert_eq!(app.settings.slide_ms, expected(3));
        tick(&mut app, 0.63, vec![event(false, false)], true);
        tick(&mut app, 1., vec![], true);
        assert_eq!(app.settings.slide_ms, expected(3));

        tick(&mut app, 1.1, vec![event(true, false)], true);
        tick(&mut app, 1.6, vec![], false);
        tick(&mut app, 2., vec![], true);
        assert_eq!(
            app.settings.slide_ms,
            expected(4),
            "Focus loss must cancel the hold"
        );
        tick(&mut app, 2.01, vec![event(false, false)], true);

        for block in 0..3 {
            let time = 3. + block as f64 * 2.;
            tick(&mut app, time, vec![event(true, false)], true);
            let before = app.settings.slide_ms;
            app.settings_open = block == 0;
            app.menu_open = block == 1;
            app.zoom_input = (block == 2).then(|| "100".into());
            tick(&mut app, time + 0.5, vec![], true);
            assert!(app.held_key.is_none());
            app.settings_open = false;
            app.menu_open = false;
            app.zoom_input = None;
            tick(&mut app, time + 1., vec![], true);
            assert_eq!(app.settings.slide_ms, before);
            tick(&mut app, time + 1.1, vec![event(false, false)], true);
        }
    }
}

#[test]
fn setting_toasts_survive_automatic_slides_without_extending_their_lifetime() {
    let ctx = egui::Context::default();
    let mut app = Viewer::new(
        &eframe::CreationContext::_new_kittest(ctx.clone()),
        None,
        Err(String::new()),
    );
    app.files = vec!["a.png".into(), "b.png".into(), "c.png".into()];
    app.library.open = false;
    app.settings.slide_ms = 100;
    app.run("slideshow", &ctx);
    app.show_slide_interval_toast(&ctx);
    let notice = app.toast.as_ref().unwrap().message.clone();
    let expires = app.toast.as_ref().unwrap().deadline;
    let tick = |app: &mut Viewer, time| {
        let _ = ctx.run_pass(
            egui::RawInput {
                time: Some(time),
                ..Default::default()
            },
            |ctx| {
                app.advance_slideshow(ctx);
                app.toast_overlay(ctx, false);
            },
        );
    };
    tick(&mut app, 0.);
    for (time, page) in [(0.11, 1), (0.22, 2), (0.33, 0)] {
        tick(&mut app, time);
        assert_eq!(app.focus_index, page);
        let toast = app.toast.as_ref().unwrap();
        assert_eq!(
            toast.message, notice,
            "Automatic boundary notices must not replace setting feedback"
        );
        assert_eq!(toast.deadline, expires);
    }
    app.toast.as_mut().unwrap().deadline =
        std::time::Instant::now() - std::time::Duration::from_secs(1);
    tick(&mut app, 0.34);
    assert!(app.toast.is_none());
    app.show_slide_interval_toast(&ctx);
    app.run("next", &ctx);
    assert!(
        app.toast.is_none(),
        "Manual page navigation still dismisses the notice"
    );
    app.run("in", &ctx);
    assert!(!app.toast.as_ref().unwrap().keep_on_slideshow);
    tick(&mut app, 0.35);
    tick(&mut app, 0.46);
    assert!(
        !app.toast
            .as_ref()
            .is_some_and(|t| t.message.starts_with(tr("zoom")))
    );

    app.toast = None;
    app.checked.insert(app.files[app.focus_index].clone());
    app.run("random", &ctx);
    assert!(app.random_prompt && !app.random);
    assert!(
        app.toast.is_none(),
        "An unconfirmed setting must not claim success"
    );
}

#[test]
fn slideshow_interval_shortcuts_persist_clamp_and_reschedule_playback() {
    let directory = tempfile::tempdir().unwrap();
    let store = || {
        Store::in_directories(
            directory.path().join("config"),
            directory.path().join("state"),
        )
    };
    let ctx = egui::Context::default();
    let mut app = Viewer::new(
        &eframe::CreationContext::_new_kittest(ctx.clone()),
        None,
        Ok(store()),
    );
    app.files = vec!["a.png".into(), "b.png".into(), "c.png".into()];
    app.library.open = false;
    app.run("slideshow", &ctx);
    let tick = |app: &mut Viewer, time, action| {
        let _ = ctx.run_pass(
            egui::RawInput {
                time: Some(time),
                ..Default::default()
            },
            |ctx| {
                if let Some(action) = action {
                    app.run(action, ctx);
                }
                app.advance_slideshow(ctx);
            },
        );
    };
    tick(&mut app, 0., None);
    tick(&mut app, 0.2, Some("slideshow-increase"));
    assert_eq!(store().load().unwrap().slide_ms, 1100);
    assert!(app.toast.as_ref().unwrap().message.contains("1.1"));
    tick(&mut app, 1.01, None);
    assert_eq!(app.focus_index, 0, "Old playback deadline must be replaced");
    tick(&mut app, 1.31, None);
    assert_eq!(app.focus_index, 1);
    app.settings.slide_ms = 100;
    let deadline = app.slide_deadline;
    app.run("slideshow-decrease", &ctx);
    assert_eq!(app.settings.slide_ms, 100);
    assert_eq!(
        app.slide_deadline, deadline,
        "Clamped changes must not postpone playback"
    );
    app.run("slideshow-increase", &ctx);
    app.run("slideshow-decrease", &ctx);
    assert_eq!(store().load().unwrap().slide_ms, 100);
    app.settings.slide_ms = 99_900;
    app.run("slideshow-increase", &ctx);
    app.run("slideshow-increase", &ctx);
    assert_eq!(app.settings.slide_ms, 100_000);
    assert_eq!(store().load().unwrap().slide_ms, 100_000);
    assert!(app.slideshow);
    app.run("slideshow", &ctx);
    app.run("slideshow-decrease", &ctx);
    assert!(
        !app.slideshow,
        "Changing the interval must not start playback"
    );
    assert_eq!(store().load().unwrap().slide_ms, 99_900);
    assert_eq!(shortcut_label("Comma"), ",");
    assert_eq!(shortcut_label("Period"), ".");
}

#[test]
fn slideshow_obeys_interval_pause_and_stop() {
    let ctx = egui::Context::default();
    let mut app = Viewer::new(
        &eframe::CreationContext::_new_kittest(ctx.clone()),
        None,
        Err(String::new()),
    );
    app.files = vec!["a.png".into(), "b.png".into(), "c.png".into()];
    app.library.open = false;
    app.run("slideshow", &ctx);
    let tick = |app: &mut Viewer, time| {
        let _ = ctx.run_pass(
            egui::RawInput {
                time: Some(time),
                ..Default::default()
            },
            |ctx| app.advance_slideshow(ctx),
        );
    };
    tick(&mut app, 0.);
    tick(&mut app, 0.9);
    assert_eq!(app.focus_index, 0);
    tick(&mut app, 1.01);
    assert_eq!(app.focus_index, 1);
    app.settings_open = true;
    tick(&mut app, 3.);
    assert_eq!(app.focus_index, 2);
    app.settings_open = false;
    tick(&mut app, 3.1);
    tick(&mut app, 3.2);
    assert_eq!(app.focus_index, 2);
    app.run("slideshow", &ctx);
    tick(&mut app, 8.);
    assert_eq!(app.focus_index, 2);
}
use super::*;

#[test]
fn retained_pages_and_detail_tiles_recenter_when_the_canvas_grows() {
    let ctx = egui::Context::default();
    let handle = ctx.load_texture(
        "retained-center-test",
        egui::ColorImage::filled([4, 4], Color32::WHITE),
        egui::TextureOptions::LINEAR,
    );
    let canvas = Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1080., 760.));
    let enlarged = Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1080., 1400.));
    let pan = egui::vec2(64., -30.);
    for pages in [1, 2] {
        let width = canvas.width() / pages as f32;
        let mut presentation = Presentation {
            canvas: Some(canvas),
            pan,
            ..Default::default()
        };
        for page in 0..pages {
            let slot = Rect::from_min_size(
                egui::pos2(width * page as f32, 0.),
                egui::vec2(width, canvas.height()),
            );
            let shown = egui::vec2(900. / pages as f32, 1180.);
            let x = if pages == 1 {
                slot.center().x
            } else if page == 0 {
                slot.right() - shown.x / 2.
            } else {
                slot.left() + shown.x / 2.
            };
            let rect = Rect::from_center_size(egui::pos2(x, slot.center().y) + pan, shown);
            for layer in [
                rect,
                Rect::from_center_size(rect.center(), egui::vec2(80., 80.)),
            ] {
                presentation.images.push(PresentedImage {
                    hdr: None,
                    handle: handle.clone(),
                    rect: layer,
                    clip: slot,
                    backdrop: rect,
                });
            }
        }
        let draw = |presentation: &mut Presentation, canvas| {
            ctx.run_pass(egui::RawInput::default(), |ctx| {
                ctx.root_ui(|ui| {
                    presentation.paint(
                        ui,
                        canvas,
                        ImageTransform::default(),
                        Color32::BLACK,
                        false,
                    );
                });
            })
            .shapes
            .into_iter()
            .filter_map(|shape| match shape.shape {
                egui::Shape::Mesh(mesh) => Some(mesh.calc_bounds()),
                _ => None,
            })
            .collect::<Vec<_>>()
        };
        let original = draw(&mut presentation, canvas);
        assert_eq!(presentation.pan, pan);
        let centered = draw(&mut presentation, enlarged);
        assert_eq!(centered.len(), pages * 2);
        assert_eq!(presentation.pan, Vec2::ZERO);
        for (before, after) in original.iter().zip(&centered) {
            assert_eq!(
                *after,
                before.translate(enlarged.center() - canvas.center() - pan)
            );
        }
        let restored = draw(&mut presentation, canvas);
        for (before, after) in original.iter().zip(&restored) {
            assert_eq!(*after, before.translate(-pan));
        }
    }
}

#[test]
fn pending_navigation_keeps_the_last_painted_texture_and_geometry() {
    let ctx = egui::Context::default();
    let mut app = Viewer::new(
        &eframe::CreationContext::_new_kittest(ctx.clone()),
        None,
        Err(String::new()),
    );
    app.settings.controls_pinned = false;
    app.files = vec!["1.png".into(), "2.png".into(), "3.png".into()];
    let texture = |name: &str| {
        ctx.load_texture(
            name,
            egui::ColorImage::filled([16, 24], Color32::WHITE),
            egui::TextureOptions::LINEAR,
        )
    };
    let first = texture("first");
    app.pictures.insert(
        app.files[0].clone(),
        Picture {
            hdr: None,
            animation: None,
            handle: first.clone(),
            original: [16, 24],
            requested: 24,
            last_used: 0,
        },
    );
    app.zoom = 2.;
    app.pan = egui::vec2(20., 30.);
    let draw = |app: &mut Viewer| {
        let output = ctx.run_pass(
            egui::RawInput {
                screen_rect: Some(Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(1080., 760.),
                )),
                ..Default::default()
            },
            |ctx| ctx.root_ui(|ui| app.canvas(ui)),
        );
        output
            .shapes
            .into_iter()
            .filter_map(|s| match s.shape {
                egui::Shape::Mesh(m)
                    if m.texture_id != egui::TextureId::default()
                        && !crate::ui::transparency::is_backdrop(&ctx, m.texture_id) =>
                {
                    Some((m.texture_id, m.calc_bounds()))
                }
                _ => None,
            })
            .collect::<Vec<_>>()
    };
    let original = draw(&mut app);
    assert_eq!(original.len(), 1);
    app.focus(1);
    app.pictures.clear();
    for _ in 0..6 {
        assert_eq!(draw(&mut app), original);
    }
    app.settings.controls_pinned = true;
    let pinned = draw(&mut app);
    assert_eq!(pinned[0].0, original[0].0);
    assert!(
        (pinned[0].1.aspect_ratio() - original[0].1.aspect_ratio()).abs() < 0.001,
        "Pinning chrome distorted the retained image"
    );
    assert!(pinned[0].1.height() < original[0].1.height());
    app.settings.controls_pinned = false;
    assert_eq!(draw(&mut app), original);
    app.focus(2);
    let stale = texture("superseded");
    app.pictures.insert(
        app.files[1].clone(),
        Picture {
            hdr: None,
            animation: None,
            handle: stale,
            original: [16, 24],
            requested: 24,
            last_used: 0,
        },
    );
    assert_eq!(
        draw(&mut app),
        original,
        "A superseded target must not flash on screen"
    );
    let current = texture("current");
    app.pictures.insert(
        app.files[2].clone(),
        Picture {
            hdr: None,
            animation: None,
            handle: current.clone(),
            original: [16, 24],
            requested: 24,
            last_used: 0,
        },
    );
    let replacement = draw(&mut app);
    assert_eq!(replacement.len(), 1);
    assert_eq!(replacement[0].0, current.id());
    assert!(!app.transition_waiting);
    app.settings.spread = true;
    app.focus(0);
    assert_eq!(
        draw(&mut app),
        replacement,
        "Keep the complete previous view while one spread page is missing"
    );
    app.pictures.insert(
        app.files[0].clone(),
        Picture {
            hdr: None,
            animation: None,
            handle: first,
            original: [16, 24],
            requested: 24,
            last_used: 0,
        },
    );
    assert_eq!(draw(&mut app).len(), 2, "Swap a prepared spread together");
    app.focus(2);
    app.pictures.remove(&app.files[2]);
    app.failures
        .insert(app.files[2].clone(), "Unreadable image".into());
    assert!(
        draw(&mut app).is_empty(),
        "A terminal error must not pretend the previous picture is the target"
    );
    assert!(!app.transition_waiting);
    app.refresh_folder(Vec::new(), &[]);
    assert!(draw(&mut app).is_empty());
    assert!(app.presentation.images.is_empty());
}

#[test]
fn navigation_wraps_each_layout_in_both_directions() {
    for (spread, cover, expected) in [
        (false, false, vec![0, 1, 2, 3, 4, 0]),
        (true, false, vec![0, 2, 4, 0]),
        (true, true, vec![0, 1, 3, 0]),
    ] {
        let mut index = 0;
        for next in expected.into_iter().skip(1) {
            index = next_page(index, 5, spread, cover, true);
            assert_eq!(index, next);
        }
        assert_eq!(next_page(0, 5, spread, cover, false), 4);
        assert_eq!(next_page(0, 1, spread, cover, true), 0);
        assert_eq!(next_page(0, 0, spread, cover, false), 0);
    }
}

#[test]
fn refreshed_focus_preserves_anchor_or_uses_natural_successor() {
    let paths = |names: &[&str]| names.iter().map(PathBuf::from).collect::<Vec<_>>();
    let old = paths(&["1.png", "2.png", "10.png"]);
    assert_eq!(
        refreshed_focus_index(
            &old,
            1,
            &paths(&["0.png", "1.png", "2.png", "3.png", "10.png"])
        ),
        2
    );
    assert_eq!(
        refreshed_focus_index(&old, 1, &paths(&["1.png", "3.png", "10.png"])),
        1
    );
    assert_eq!(
        refreshed_focus_index(&old, 2, &paths(&["0.png", "1.png"])),
        0
    );
    assert_eq!(refreshed_focus_index(&old, 1, &[]), 0);
}

#[test]
fn imported_control_chords_execute_and_preserve_the_saved_spelling() {
    for saved in ["Ctrl+R", "Primary+Ctrl+R"] {
        let ctx = egui::Context::default();
        let mut app = Viewer::new(
            &eframe::CreationContext::_new_kittest(ctx.clone()),
            None,
            Err(String::new()),
        );
        app.settings.keyboard_shortcuts = Some(vec![KeyboardShortcut {
            action: "flip-horizontal".into(),
            key: saved.into(),
        }]);
        app.library.open = false;
        app.files.push(crate::app::sample_path().unwrap());
        assert!(validate_keys(&app.settings).is_ok());
        let command = !cfg!(target_os = "macos") || saved.starts_with("Primary+");
        let modifiers = egui::Modifiers {
            ctrl: true,
            command,
            mac_cmd: cfg!(target_os = "macos") && command,
            ..Default::default()
        };
        let _ = ctx.run_pass(
            egui::RawInput {
                events: vec![
                    egui::Event::ModifiersChanged(modifiers),
                    egui::Event::Key {
                        key: Key::R,
                        physical_key: Some(Key::R),
                        pressed: true,
                        repeat: false,
                        modifiers,
                    },
                ],
                ..Default::default()
            },
            |ctx| app.keyboard(ctx),
        );
        assert!(
            app.settings.flip_horizontal,
            "Saved {saved} must match its physical modifier"
        );
        assert_eq!(
            app.settings.keyboard_shortcuts.as_ref().unwrap()[0].key,
            saved
        );
        let json = serde_json::to_value(&app.settings).unwrap();
        assert_eq!(json["keyboard_shortcuts"][0]["key"], saved);
    }
}

#[test]
fn control_alias_collisions_follow_the_target_platform() {
    let mut settings = Settings {
        keyboard_shortcuts: Some(vec![
            KeyboardShortcut {
                action: "open".into(),
                key: "Ctrl+O".into(),
            },
            KeyboardShortcut {
                action: "next".into(),
                key: "Primary+O".into(),
            },
        ]),
        ..Default::default()
    };
    assert!(validate_keys_for_platform(&settings, false).is_err());
    assert!(validate_keys_for_platform(&settings, true).is_ok());
    settings.keyboard_shortcuts.as_mut().unwrap()[1].key = "Primary+Ctrl+O".into();
    assert!(validate_keys_for_platform(&settings, false).is_err());
    assert!(validate_keys_for_platform(&settings, true).is_ok());
    assert_eq!(
        canonical_chord_for_platform("Ctrl+Alt+Shift+O", false),
        "Primary+Alt+Shift+O"
    );
    assert_eq!(
        canonical_chord_for_platform("Ctrl+Alt+Shift+O", true),
        "Ctrl+Alt+Shift+O"
    );
}

#[test]
fn modifier_labels_use_native_symbols_and_order() {
    for (saved, windows, macos) in [
        ("Primary+O", "Ctrl+O", "⌘O"),
        ("Ctrl+O", "Ctrl+O", "⌃O"),
        ("Primary+Ctrl+Alt+Shift+O", "Ctrl+Alt+Shift+O", "⌃⌥⇧⌘O"),
        ("Primary+Alt+Shift+OpenBracket", "Ctrl+Alt+Shift+[", "⌥⇧⌘["),
        ("Shift+CloseBracket", "Shift+]", "⇧]"),
        ("Alt+Enter", "Alt+Enter", "⌥Enter"),
        ("Escape", "Esc", "Esc"),
        ("Primary+Comma", "Ctrl+,", "⌘,"),
        ("Shift+Left", "Shift+←", "⇧←"),
        ("Right", "→", "→"),
        ("Equals", "=", "="),
        ("Minus", "−", "−"),
    ] {
        assert_eq!(shortcut_label_for_platform(saved, false), windows);
        assert_eq!(shortcut_label_for_platform(saved, true), macos);
    }
}

#[test]
fn legacy_mapping_is_listed_without_adding_default_keys() {
    let mut s = Settings {
        keyboard_shortcuts: None,
        ..Default::default()
    };
    s.shortcuts.insert("new-window".into(), "D".into());
    s.normalize();
    assert!(validate_keys(&s).is_ok());
    assert_eq!(effective_keys(&s, "new-window"), vec!["D"]);
    assert!(effective_keys(&s, "next").is_empty());
    assert!(effective_keys(&s, "metadata").is_empty());
    assert!(s.shortcuts.is_empty());
    s.keyboard_shortcuts = Some(Vec::new());
    s.shortcuts.insert("new-window".into(), "D".into());
    s.normalize();
    assert!(effective_keys(&s, "new-window").is_empty());
}
#[test]
fn direct_open_keeps_middle_page_in_each_layout() {
    let focus_index = 3;
    assert_eq!(page_focus_span(focus_index, 5, false, false), (3, 3));
    assert_eq!(page_focus_span(focus_index, 5, true, false), (2, 3));
    assert_eq!(page_focus_span(focus_index, 5, true, true), (3, 4));
    assert_eq!(page_focus_span(0, 5, true, true), (0, 0));
    assert_eq!(page_focus_span(4, 5, true, false), (4, 4));
}

#[test]
fn listed_keys_are_fixed_and_duplicates_are_rejected() {
    let mut s = Settings::default();
    assert!(validate_keys(&s).is_ok());
    assert_eq!(effective_keys(&s, "next"), vec!["Right", "D"]);
    s.rtl = true;
    s.spread = true;
    assert_eq!(effective_keys(&s, "next"), vec!["Right", "D"]);
    s.keyboard_shortcuts = Some(vec![KeyboardShortcut {
        action: "next".into(),
        key: "J".into(),
    }]);
    assert!(validate_keys(&s).is_ok());
    assert_eq!(effective_keys(&s, "next"), vec!["J"]);
    assert!(effective_keys(&s, "prev").is_empty());
    s.keyboard_shortcuts
        .as_mut()
        .unwrap()
        .push(KeyboardShortcut {
            action: "prev".into(),
            key: "J".into(),
        });
    assert!(validate_keys(&s).is_err());
    s.keyboard_shortcuts = Some(vec![KeyboardShortcut {
        action: "fit".into(),
        key: "Escape".into(),
    }]);
    assert!(validate_keys(&s).is_err());
    s.keyboard_shortcuts.as_mut().unwrap()[0].action = "close-window".into();
    assert!(validate_keys(&s).is_err());
    s.keyboard_shortcuts.as_mut().unwrap()[0].action = "close-all".into();
    assert!(validate_keys(&s).is_err());
    s.keyboard_shortcuts.as_mut().unwrap()[0].action = "clear-selection".into();
    assert!(validate_keys(&s).is_ok());
    s.keyboard_shortcuts.as_mut().unwrap()[0].key = "Shift+Escape".into();
    assert!(validate_keys(&s).is_err());
}
#[test]
fn shortcut_rows_are_independent_and_reset_only_changes_shortcuts() {
    let ctx = egui::Context::default();
    let mut app = Viewer::new(
        &eframe::CreationContext::_new_kittest(ctx),
        None,
        Err(String::new()),
    );
    app.settings.flip_horizontal = true;
    app.settings.rtl = true;
    app.settings.spread = true;
    app.settings.shortcuts.insert("next".into(), "J".into());
    let rows = vec![
        KeyboardShortcut {
            action: "next".into(),
            key: "J".into(),
        },
        KeyboardShortcut {
            action: "next".into(),
            key: "K".into(),
        },
        KeyboardShortcut {
            action: "clear-selection".into(),
            key: "Escape".into(),
        },
    ];
    app.save_shortcut_rows(rows.clone()).unwrap();
    assert!(app.settings.shortcuts.is_empty());
    assert_eq!(app.bindings("next"), vec!["J", "K"]);
    assert!(app.bindings("prev").is_empty());
    app.settings.rtl = false;
    assert_eq!(app.bindings("next"), vec!["J", "K"]);
    let mut duplicate = rows.clone();
    duplicate.push(KeyboardShortcut {
        action: "prev".into(),
        key: "K".into(),
    });
    assert!(app.save_shortcut_rows(duplicate).is_err());
    assert_eq!(
        app.shortcut_rows(),
        rows,
        "Rejected edits must keep the saved list"
    );
    let mut duplicate = rows.clone();
    duplicate.push(rows[0].clone());
    assert!(app.save_shortcut_rows(duplicate).is_err());
    app.save_shortcut_rows(Vec::new()).unwrap();
    assert!(app.shortcut_rows().is_empty());
    assert!(app.bindings("close-window").is_empty());
    app.reset_shortcuts().unwrap();
    assert_eq!(
        app.settings.keyboard_shortcuts,
        Some(default_shortcut_rows())
    );
    assert!(app.settings.flip_horizontal && app.settings.spread);
    assert_eq!(app.bindings("next"), vec!["Right", "D"]);
    assert_eq!(app.bindings("close-window"), vec!["Primary+W"]);
    assert_eq!(app.bindings("clear-selection"), vec!["Escape"]);
    app.settings.rtl = true;
    assert_eq!(app.bindings("next"), vec!["Right", "D"]);
}

fn bare_viewer() -> (Viewer, egui::Context) {
    let ctx = egui::Context::default();
    let mut app = Viewer::new(
        &eframe::CreationContext::_new_kittest(ctx.clone()),
        None,
        Err(String::new()),
    );
    app.last_error.clear();
    (app, ctx)
}

#[test]
fn granting_current_folder_keeps_window_photo_texture_and_position() {
    let folder = tempfile::Builder::new().prefix("미주").tempdir().unwrap();
    let other = tempfile::tempdir().unwrap();
    let dir = folder.path();
    for name in ["1.png", "4.png", "6.png", "8.png", "10.png"] {
        image::RgbaImage::new(351, 269)
            .save(dir.join(name))
            .unwrap();
    }
    let image = dir.join("8.png");
    let (mut app, ctx) = bare_viewer();
    app.library.open = false;
    app.launched_folders = Some(vec![]);
    app.folder = Some(dir.to_owned());
    app.files = vec![image.clone()];
    app.checked.insert(image.clone());
    app.queue_images();
    let wait = |app: &mut Viewer| {
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
        while app.listing.is_some() || !app.pictures.contains_key(&image) {
            assert!(std::time::Instant::now() < deadline, "{:?}", app.failures);
            app.collect(&ctx);
            std::thread::sleep(std::time::Duration::from_millis(1));
        }
    };
    wait(&mut app);
    let texture = app.pictures[&image].handle.id();
    app.listing = Some(1);
    app.move_page(&ctx, true);
    app.listing = None;
    app.folder_result(&ctx, 1, Err(media::FolderError::AccessDenied));
    assert!(app.last_error.is_empty() && app.toast.is_none());
    app.zoom = 2.5;
    app.zoom_override = Some(3.);
    let pan = egui::vec2(25., -30.);
    app.pan = pan;
    for command in ["next", "prev", "first", "last", "page-next", "page-prev"] {
        app.run(command, &ctx);
        assert_eq!(app.zoom, 2.5);
        assert_eq!(app.pan, pan);
    }
    assert!(app.open_from_user(other.path().to_owned()));
    assert_eq!(
        app.launched_folders.as_mut().unwrap().pop().as_deref(),
        Some(other.path())
    );
    assert!(app.folder_issue.is_some());
    app.folder_issue.as_mut().unwrap().dismissed = true;
    app.library.open = true;
    assert!(app.open_from_user(dir.to_owned()));
    assert!(!app.library.open && app.listing.is_some());
    assert_eq!(app.files, std::slice::from_ref(&image));
    wait(&mut app);
    assert!(app.launched_folders.as_ref().unwrap().is_empty());
    assert_eq!(app.files.len(), 5);
    assert_eq!(app.focus_index, 3);
    assert_eq!(app.files[app.focus_index], image);
    assert_eq!(app.pictures[&image].handle.id(), texture);
    assert_eq!(app.checked, HashSet::from([image.clone()]));
    assert_eq!((app.zoom, app.zoom_override, app.pan), (2.5, Some(3.), pan));
    assert!(app.folder_issue.is_none() && app.folder_watch.is_some());
    app.move_page(&ctx, true);
    assert_eq!(app.files[app.focus_index], dir.join("10.png"));
    app.move_page(&ctx, false);
    assert_eq!(app.files[app.focus_index], image);
}

#[test]
fn folder_recovery_replays_only_queued_steps_and_preserves_unrelated_errors() {
    let (mut app, ctx) = bare_viewer();
    app.files = vec!["8.png".into()];
    app.listing = Some(17);
    app.move_page(&ctx, true);
    app.listing = None;
    app.folder_result(&ctx, 17, Err(media::FolderError::Other("temporary".into())));
    app.last_error = "Independent file error".into();
    let snapshot = || media::FolderUpdate {
        files: vec!["7.png".into(), "8.png".into(), "9.png".into()],
        changed: Vec::new(),
    };
    for _ in 0..2 {
        app.folder_result(&ctx, 17, Ok(snapshot()));
        assert!(app.folder_issue.is_none());
        assert!(app.pending_steps.is_empty());
        assert_eq!(app.focus_index, 2);
        assert_eq!(app.last_error, "Independent file error");
    }
    app.folder_result(&ctx, 17, Err(media::FolderError::AccessDenied));
    app.reset_view();
    assert!(app.folder_issue.is_none());
}

#[test]
fn folder_denial_has_one_localized_action_without_an_error_toast() {
    let (mut app, ctx) = bare_viewer();
    crate::i18n::set_language(Language::Korean);
    app.library.open = false;
    app.files = vec!["8.png".into()];
    app.folder_result(&ctx, 1, Err(media::FolderError::AccessDenied));
    let screen = Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(480., 420.));
    let draw = |app: &mut Viewer| {
        let output = ctx.run_pass(
            egui::RawInput {
                screen_rect: Some(screen),
                ..Default::default()
            },
            |ctx| app.folder_notice(ctx),
        );
        output
            .shapes
            .into_iter()
            .filter_map(|shape| match shape.shape {
                egui::Shape::Text(text) => Some(text.galley.job.text.clone()),
                _ => None,
            })
            .collect::<Vec<_>>()
    };
    draw(&mut app);
    let labels = draw(&mut app);
    let top = app.folder_issue.as_ref().unwrap().notice_top.unwrap();
    assert!(app.chrome_layout(screen, &ctx).canvas.bottom() - top < 80.);
    for key in ["photo-access-limited", "open-folder"] {
        assert_eq!(labels.iter().filter(|s| s.as_str() == tr(key)).count(), 1);
    }
    assert!(app.toast.is_none() && app.last_error.is_empty());
    app.folder_issue.as_mut().unwrap().dismissed = true;
    assert!(draw(&mut app).is_empty());
    app.move_page(&ctx, true);
    assert!(!app.folder_issue.as_ref().unwrap().dismissed);
}

#[test]
fn unfocused_idle_frames_do_not_synthesize_pointer_input() {
    let (mut app, _) = bare_viewer();
    let ctx = egui::Context::default();
    let _ = ctx.run_pass(egui::RawInput::default(), |_| {});
    let mut blur = egui::RawInput {
        focused: false,
        events: vec![egui::Event::WindowFocused(false)],
        ..Default::default()
    };
    app.prepare_pointer_input(&ctx, &mut blur);
    assert!(matches!(
        blur.events[0],
        egui::Event::PointerButton { pressed: false, .. }
    ));
    let _ = ctx.run_pass(blur, |_| {});

    let mut delay = std::time::Duration::ZERO;
    for events in [
        vec![egui::Event::PointerMoved(egui::pos2(2., 3.))],
        vec![],
        vec![],
    ] {
        let mut idle = egui::RawInput {
            focused: false,
            events,
            ..Default::default()
        };
        app.prepare_pointer_input(&ctx, &mut idle);
        assert!(idle.events.is_empty(), "An inactive window generated input");
        let output = ctx.run_pass(idle, |_| {});
        delay = output.viewport_output[&egui::ViewportId::ROOT].repaint_delay;
    }
    assert_eq!(delay, std::time::Duration::MAX);
    let mut refocus = egui::RawInput {
        events: vec![
            egui::Event::WindowFocused(true),
            egui::Event::PointerMoved(egui::pos2(4., 5.)),
        ],
        ..Default::default()
    };
    app.prepare_pointer_input(&ctx, &mut refocus);
    let _ = ctx.run_pass(refocus, |_| {});
    assert_eq!(ctx.pointer_hover_pos(), Some(egui::pos2(4., 5.)));
}

#[test]
fn idle_controls_repaint_only_to_finish_hiding() {
    use std::time::Duration;

    let (mut app, _) = bare_viewer();
    app.settings.controls_pinned = false;
    let ctx = egui::Context::default();
    let frame = |app: &mut Viewer, time, events| {
        let input = egui::RawInput {
            time: Some(time),
            screen_rect: Some(Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(1080., 760.),
            )),
            events,
            ..Default::default()
        };
        let output = ctx.run_pass(input, |ctx| app.update_controls(ctx));
        output.viewport_output[&egui::ViewportId::ROOT].repaint_delay
    };
    let pointer = |x, y| vec![egui::Event::PointerMoved(egui::pos2(x, y))];

    frame(&mut app, 0., pointer(500., 2.));
    frame(&mut app, 0.1, vec![]);
    assert_eq!(frame(&mut app, 1., vec![]), Duration::MAX);
    assert!(app.controls_visible);

    frame(&mut app, 5., pointer(500., 300.));
    frame(&mut app, 5.01, vec![]);
    let delay = frame(&mut app, 5.02, vec![]);
    assert!(delay > Duration::ZERO && delay <= Duration::from_millis(50));
    assert!(app.controls_visible);
    assert_eq!(frame(&mut app, 5.06, vec![]), Duration::MAX);
    assert!(!app.controls_visible);

    app.library.open = false;
    assert_eq!(frame(&mut app, 6., vec![]), Duration::MAX);
    assert!(app.controls_visible);
}

#[test]
fn mobile_side_rails_fit_around_window_edges_with_thumbnails_and_touch_inside() {
    let (mut app, ctx) = bare_viewer();
    let photo = PathBuf::from("first.png");
    app.files.push(photo.clone());
    app.checked.insert(photo.clone());
    let screen = Rect::from_min_size(egui::pos2(14., 32.), egui::vec2(744., 360.));
    crate::ui::mobile::set_preview(true);
    let normal = app.chrome_layout(screen, &ctx);
    let cut = |x0, x1| {
        Rect::from_min_max(
            egui::pos2(x0, screen.top()),
            egui::pos2(x1, screen.bottom()),
        )
    };
    for (left, right, width) in [(32., 25., 78.), (198., 198., 50.)] {
        app.reserved_regions = vec![
            cut(screen.left(), screen.left() + left),
            cut(screen.right() - right, screen.right()),
        ];
        let layout = app.chrome_layout(screen, &ctx);
        assert_eq!(layout.thumbnails.left(), screen.left() + left);
        assert_eq!(layout.status.right(), screen.right() - right);
        assert_eq!(layout.thumbnails.width(), width);
        assert_eq!(layout.status.width(), width);
        assert_eq!(layout.canvas.left(), layout.thumbnails.right());
        assert_eq!(layout.canvas.right(), layout.status.left());
        assert!(layout.canvas.width() >= screen.width() / 3.);
        let mut shapes = Vec::new();
        for tick in 0..4 {
            shapes = ctx
                .run_pass(
                    egui::RawInput {
                        screen_rect: Some(screen),
                        time: Some(tick as f64),
                        ..Default::default()
                    },
                    |ctx| app.thumbnail_bar(ctx),
                )
                .shapes;
        }
        let thumb = ctx
            .read_response(egui::Id::unique(("viewer-thumbnail", &photo)))
            .unwrap();
        let badge = ctx
            .read_response(egui::Id::unique(("thumbnail-check", &photo)))
            .unwrap();
        assert_eq!(thumb.rect.width(), THUMBNAIL_WIDTH.min(width - 6.));
        assert!(layout.thumbnails.contains_rect(thumb.rect.expand(3.)));
        assert_eq!(thumb.rect, thumb.interact_rect);
        assert!(thumb.rect.contains_rect(badge.rect.expand(1.)));
        let outline = shapes.iter().find(|s| {
            matches!(&s.shape, egui::Shape::Rect(r) if r.rect == thumb.rect.expand(2.) && r.fill == ACCENT)
        }).expect("selection outline of the first row");
        assert!(outline.clip_rect.contains_rect(thumb.rect.expand(2.)));
    }
    app.reserved_regions = vec![cut(screen.center().x, screen.center().x)];
    let hinge = app.chrome_layout(screen, &ctx);
    assert_eq!(hinge.thumbnails, normal.thumbnails);
    assert_eq!(hinge.status, normal.status);
    crate::ui::mobile::set_preview(false);
}

#[test]
fn native_vertical_toolbar_reclaims_only_the_tool_strip() {
    let (mut app, ctx) = bare_viewer();
    crate::ui::mobile::set_preview(true);
    let safe = Rect::from_min_size(egui::pos2(20., 10.), egui::vec2(720., 360.));
    let old = app.chrome_layout(safe, &ctx);
    app.native_toolbar = true;
    let layout = app.chrome_layout(safe, &ctx);
    assert_eq!(layout.thumbnails, old.thumbnails);
    assert_eq!(layout.canvas.right(), safe.right());
    assert_eq!(layout.status.width(), 0.);
    let portrait = Rect::from_min_size(safe.min, egui::vec2(360., 720.));
    let layout = app.chrome_layout(portrait, &ctx);
    assert_eq!(layout.status.height(), 0.);
    assert_eq!(layout.thumbnails.bottom(), portrait.bottom());
    assert_eq!(layout.thumbnails.height(), THUMBNAIL_BAR_HEIGHT);
    app.files.push("example.png".into());
    app.landscape = true;
    let ids = |app: &Viewer| {
        app.mobile_toolbar_commands()
            .into_iter()
            .map(|item| item.id)
            .collect::<Vec<_>>()
    };
    for id in [
        "spread",
        "slideshow",
        "random",
        "share",
        "metadata",
        "select-all",
        "trash",
        "bookmark",
    ] {
        assert!(ids(&app).contains(&id), "{id}");
    }
    assert!(!ids(&app).contains(&"clear-selection"));
    app.checked.insert(app.files[0].clone());
    app.landscape = false;
    let items = ids(&app);
    assert!(items.contains(&"clear-selection"));
    assert!(!items.contains(&"spread"));
    crate::ui::mobile::set_preview(false);
}

#[test]
fn landscape_title_shows_large_spread_before_filename() {
    let (mut app, ctx) = bare_viewer();
    app.files = (1..=10_000)
        .map(|i| PathBuf::from(format!("{i}.png")))
        .collect();
    app.focus_index = 9_998;
    app.landscape = true;
    app.settings.spread = true;
    app.settings.cover = false;
    let screen = Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(744., 360.));
    crate::ui::mobile::set_preview(true);
    let mut frame = None;
    for tick in 0..4 {
        frame = Some(ctx.run_pass(
            egui::RawInput {
                screen_rect: Some(screen),
                time: Some(tick as f64),
                ..Default::default()
            },
            |ctx| {
                app.top(ctx);
                app.bottom(ctx);
            },
        ));
    }
    crate::ui::mobile::set_preview(false);
    let frame = frame.unwrap();
    let label = |value| {
        let mut matches = frame.shapes.iter().filter_map(|s| match &s.shape {
            egui::Shape::Text(t) if t.galley.job.text == value => Some(t.visual_bounding_rect()),
            _ => None,
        });
        let rect = matches.next().unwrap();
        assert!(matches.next().is_none());
        rect
    };
    let title = label("(9999–10000/10000) 9999.png");
    assert!(title.bottom() <= MOBILE_TOP_BAR_HEIGHT);
}

#[cfg(target_os = "macos")]
#[test]
fn mac_title_centers_caption_and_mirrors_controls_by_native_button_position() {
    let (mut app, ctx) = bare_viewer();
    crate::platform::fonts::install(&ctx);
    for language in [Language::English, Language::Arabic] {
        crate::i18n::set_language(language);
        for (width, inset, height, zoom) in [
            (560., 132_f32, 28_f32, 1.),
            (560., -132., 32., 1.25),
            (1080., 72., 32., 2.),
            (1080., -72., 28., 0.5),
        ] {
            ctx.options_mut(|o| o.zoom_factor = zoom);
            ctx.data_mut(|data| {
                data.insert_temp(egui::Id::unique("mac-traffic-lights"), (inset, height))
            });
            let screen = Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(width, 540.) / zoom);
            let long = width < 700.;
            let filename = if long {
                "صورة طويلة abc ".repeat(30)
            } else {
                "사진".to_owned()
            };
            app.files = vec![PathBuf::from(format!("{filename}.png"))];
            let mut shapes = Vec::new();
            for _ in 0..3 {
                shapes = ctx
                    .run_pass(
                        egui::RawInput {
                            screen_rect: Some(screen),
                            ..Default::default()
                        },
                        |ctx| app.top(ctx),
                    )
                    .shapes;
            }
            let text = shapes
                .iter()
                .find_map(|shape| match &shape.shape {
                    egui::Shape::Text(t) if t.galley.job.text.contains("(1/1)") => Some(t),
                    _ => None,
                })
                .unwrap();
            assert_eq!(text.galley.elided, long);
            assert_eq!(text.galley.rows.len(), 1);
            assert!((text.pos.x - screen.center().x).abs() < 1.);
            let title = text.visual_bounding_rect();
            assert!((title.center().y * zoom - height / 2.).abs() < 0.1);
            assert!((app.chrome_layout(screen, &ctx).canvas.top() * zoom - height).abs() < 0.1);
            assert!((text.galley.job.sections[0].format.font_id.size * zoom - 12.).abs() < 0.1);
            let [pin, open, menu] = ["pin", "open", "menu"].map(|name| {
                let rect = ctx
                    .read_response(egui::Id::unique(("titlebar", name)))
                    .unwrap()
                    .rect;
                assert!((rect.width() * zoom - 32.).abs() < 0.1);
                assert!(rect.top().abs() < 0.1 && (rect.bottom() * zoom - height).abs() < 0.1);
                rect
            });
            if inset > 0. {
                assert!(title.left() * zoom > inset && title.right() < pin.left());
                assert!((width - menu.right() * zoom - 5.).abs() < 0.1);
                assert_eq!((pin.right(), open.right()), (open.left(), menu.left()));
            } else {
                assert!(title.right() * zoom < width + inset && title.left() > pin.right());
                assert!((menu.left() * zoom - 5.).abs() < 0.1);
                assert_eq!((pin.left(), open.left()), (open.right(), menu.right()));
            }
        }
    }
}

#[test]
fn windows_title_keeps_tools_left_and_window_buttons_right_in_both_languages() {
    use egui::ViewportCommand::{Close, Maximized, Minimized};
    let (mut app, ctx) = bare_viewer();
    crate::platform::fonts::install(&ctx);
    app.library.open = false;
    app.files = vec![PathBuf::from(format!("{}.png", "긴 이름 صورة ".repeat(25)))];
    for language in [Language::English, Language::Arabic] {
        crate::i18n::set_language(language);
        for width in [560., 1080.] {
            let bar =
                Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(width, COMPACT_TOP_BAR_HEIGHT));
            let mut draw = |maximized, events| {
                let mut input = egui::RawInput {
                    screen_rect: Some(Rect::from_min_size(bar.min, egui::vec2(width, 540.))),
                    events,
                    ..Default::default()
                };
                input
                    .viewports
                    .get_mut(&input.viewport_id)
                    .unwrap()
                    .maximized = Some(maximized);
                ctx.run_ui(input, |ui| app.windows_title_bar(ui, &ctx, bar))
            };
            draw(false, vec![]);
            let output = draw(false, vec![]);
            let title = output
                .shapes
                .iter()
                .find_map(|shape| match &shape.shape {
                    egui::Shape::Text(t) if t.galley.job.text.contains("(1/1)") => Some(t),
                    _ => None,
                })
                .unwrap();
            assert!(title.galley.elided);
            assert_eq!(title.pos.x, bar.center().x);
            let [menu, open, pin, minimize, maximize, close] =
                ["menu", "open", "pin", "minimize", "maximize", "close"].map(|name| {
                    let rect = ctx
                        .read_response(egui::Id::unique(("titlebar", name)))
                        .unwrap()
                        .rect;
                    assert!(bar.contains_rect(rect));
                    assert_eq!(rect.y_range(), bar.y_range());
                    rect
                });
            assert_eq!(menu.left(), 5.);
            assert_eq!([menu, open, pin].map(|r| r.width()), [32.; 3]);
            assert_eq!([minimize, maximize, close].map(|r| r.width()), [40.; 3]);
            assert_eq!((menu.right(), open.right()), (open.left(), pin.left()));
            let bounds = title.visual_bounding_rect();
            assert!((bounds.center().y - bar.center().y).abs() <= 0.5);
            assert!(
                pin.right() < bounds.left() && bounds.right() < minimize.left(),
                "pin {pin:?}, title {bounds:?}, minimize {minimize:?}"
            );
            assert_eq!(
                (minimize.right(), maximize.right(), close.right()),
                (maximize.left(), close.left(), width)
            );
            for (button, maximized, expected) in [
                (minimize, false, Minimized(true)),
                (maximize, false, Maximized(true)),
                (maximize, true, Maximized(false)),
                (close, false, Close),
            ] {
                let pos = button.center();
                let press = |pressed| egui::Event::PointerButton {
                    pos,
                    button: egui::PointerButton::Primary,
                    pressed,
                    modifiers: egui::Modifiers::NONE,
                };
                draw(maximized, vec![egui::Event::PointerMoved(pos), press(true)]);
                let output = draw(maximized, vec![press(false)]);
                assert!(
                    output.viewport_output[&egui::ViewportId::ROOT]
                        .commands
                        .contains(&expected)
                );
            }
        }
    }
}

#[test]
fn windows_settings_centers_title_and_separates_back_from_window_controls() {
    use egui::ViewportCommand::{Close, Maximized, Minimized};
    use egui::emath::GuiRounding as _;

    let (mut app, ctx) = bare_viewer();
    crate::platform::fonts::install(&ctx);
    app.library.open = false;
    for (language, width, zoom) in [
        (Language::Korean, 1080., 1.),
        (Language::English, 560., 1.25),
        (Language::Arabic, 560., 2.),
    ] {
        let rtl = language.is_rtl();
        crate::i18n::set_language(language);
        ctx.options_mut(|o| o.zoom_factor = zoom);
        let bar = Rect::from_min_size(
            egui::Pos2::ZERO,
            egui::vec2(width, COMPACT_TOP_BAR_HEIGHT) / zoom,
        );
        app.settings_open = true;
        let mut draw = |events| {
            ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(bar.with_max_y(540. / zoom)),
                    events,
                    ..Default::default()
                },
                |ui| {
                    forms::style(ui);
                    app.windows_title_bar(ui, &ctx, bar);
                },
            )
        };
        draw(vec![]);
        let output = draw(vec![]);
        let title = output
            .shapes
            .iter()
            .find_map(|s| match &s.shape {
                egui::Shape::Text(t) if t.galley.job.text == tr("settings") => Some(t),
                _ => None,
            })
            .unwrap();
        assert_eq!(title.pos.x, bar.center().x);
        let bounds = title.visual_bounding_rect();
        assert!((bounds.center().y - bar.center().y).abs() < 0.1);
        let [back, min, max, close] =
            ["settings-close", "minimize", "maximize", "close"].map(|name| {
                let r = ctx
                    .read_response(egui::Id::unique(("titlebar", name)))
                    .unwrap()
                    .rect;
                assert!(bar.round_ui().contains_rect(r.round_ui()));
                assert_eq!(r.round_ui().y_range(), bar.round_ui().y_range());
                r
            });
        assert!((back.width() * zoom - 32.).abs() < 0.1);
        assert!((min.left() * zoom - (width - 120.)).abs() < 0.1);
        assert_eq!(
            (min.right(), max.right(), close.right()),
            (max.left(), close.left(), bar.right())
        );
        assert!(back.right() < min.left() && bounds.right() < min.left());
        assert!(if rtl {
            bounds.right() < back.left()
        } else {
            back.right() < bounds.left()
        });
        let mut click = |pos| {
            let press = |pressed| egui::Event::PointerButton {
                pos,
                button: egui::PointerButton::Primary,
                pressed,
                modifiers: egui::Modifiers::NONE,
            };
            draw(vec![egui::Event::PointerMoved(pos), press(true)]);
            draw(vec![press(false)]).viewport_output[&egui::ViewportId::ROOT]
                .commands
                .clone()
        };
        assert!(click(min.center()).contains(&Minimized(true)));
        assert!(click(max.center()).contains(&Maximized(true)));
        assert!(click(close.center()).contains(&Close));
        assert!(!click(back.center()).contains(&Close));
        assert!(!app.settings_open);
    }
}

#[cfg(target_os = "macos")]
#[test]
fn mac_native_fullscreen_exits_through_the_system_and_preserves_pinning() {
    use eframe::App;
    let (mut app, ctx) = bare_viewer();
    app.library.open = false;
    let mut input = egui::RawInput::default();
    input
        .viewports
        .get_mut(&input.viewport_id)
        .unwrap()
        .fullscreen = Some(true);
    app.raw_input_hook(&ctx, &mut input);
    assert!(app.native_fullscreen && app.fullscreen);
    let output = ctx.run_pass(input, |ctx| app.run("fullscreen", ctx));
    assert!(
        output.viewport_output[&egui::ViewportId::ROOT]
            .commands
            .contains(&egui::ViewportCommand::Fullscreen(false))
    );
    assert!(app.fullscreen);
    let mut input = egui::RawInput::default();
    input
        .viewports
        .get_mut(&input.viewport_id)
        .unwrap()
        .fullscreen = Some(false);
    app.raw_input_hook(&ctx, &mut input);
    assert!(!app.native_fullscreen && !app.fullscreen);
    assert!(app.fixed_controls());
}

#[test]
fn top_chrome_centers_visible_page_number_and_multilingual_filename() {
    let (mut app, ctx) = bare_viewer();
    crate::platform::fonts::install(&ctx);
    for (width, mobile, scale) in [(1080., false, 1.), (390., true, 2.), (744., true, 3.)] {
        crate::ui::mobile::set_preview(mobile);
        for filename in [
            "Alpine Light.png",
            "한글 사진.jpg",
            "Mixed_제목_02.png",
            "صورة.png",
        ] {
            app.files = vec![PathBuf::from(filename)];
            let caption = format!("(1/1) {filename}");
            let mut center = None;
            for _ in 0..3 {
                let mut input = egui::RawInput {
                    screen_rect: Some(Rect::from_min_size(
                        egui::Pos2::ZERO,
                        egui::vec2(width, 640.),
                    )),
                    ..Default::default()
                };
                input
                    .viewports
                    .get_mut(&egui::ViewportId::ROOT)
                    .unwrap()
                    .native_pixels_per_point = Some(scale);
                let output = ctx.run_pass(input, |ctx| app.top(ctx));
                center = output.shapes.iter().find_map(|s| match &s.shape {
                    egui::Shape::Text(t) if t.galley.job.text == caption => {
                        assert_eq!(t.galley.rows.len(), 1);
                        Some(t.visual_bounding_rect().center().y)
                    }
                    _ => None,
                });
            }
            let center = center.expect("counter and filename should share one label");
            assert!(
                (center - top_bar_height(&ctx) / 2.).abs() * scale <= 0.51,
                "{filename} at {scale}x: title center {center}"
            );
        }
    }
    crate::ui::mobile::set_preview(false);
}

#[test]
fn phone_back_closes_the_topmost_layer_before_leaving_the_app() {
    let (mut app, ctx) = bare_viewer();
    assert!(app.library.open);
    assert!(!app.handle_back(&ctx));
    assert!(app.library.open);

    app.files = vec!["1.png".into(), "2.png".into()];
    app.library.open = false;
    app.fullscreen = true;
    app.inspector.open = true;
    app.settings_open = true;
    app.menu_open = true;
    app.random_prompt = true;
    app.library.clear_prompt = true;
    app.shortcut_reset_prompt = true;
    app.held_key = Some((Key::ArrowRight, "next", 0.));

    assert!(app.handle_back(&ctx));
    assert!(!app.shortcut_reset_prompt && app.random_prompt);
    assert!(app.held_key.is_none());
    assert!(app.handle_back(&ctx));
    assert!(!app.random_prompt && app.library.clear_prompt);
    assert!(app.handle_back(&ctx));
    assert!(!app.library.clear_prompt && app.menu_open);
    assert!(app.handle_back(&ctx));
    assert!(!app.menu_open && app.settings_open);
    assert!(app.handle_back(&ctx));
    assert!(!app.settings_open && !app.library.open);
    assert!(app.handle_back(&ctx));
    assert!(app.library.open && !app.inspector.open && !app.fullscreen);
    assert_eq!(app.files.len(), 2);
    assert!(!app.handle_back(&ctx));
    assert!(app.library.open);
}

#[test]
fn returning_home_is_idempotent_and_keeps_the_current_photo_position() {
    let (mut app, ctx) = bare_viewer();
    app.files = vec!["1.png".into(), "2.png".into()];
    app.library.open = false;
    app.focus_index = 1;
    app.zoom = 2.;
    app.pan = egui::vec2(32., -19.);
    app.slideshow = true;
    app.touch_gesture.start(egui::pos2(200., 200.));
    for _ in 0..2 {
        app.open_mobile_home(&ctx);
        assert!(app.library.open);
        assert_eq!(app.focus_index, 1);
        assert_eq!(app.files.len(), 2);
        assert_eq!(app.zoom, 2.);
        assert_eq!(app.pan, egui::vec2(32., -19.));
        assert!(!app.slideshow && !app.touch_gesture.active());
    }
}

#[test]
fn back_from_the_empty_viewer_goes_home_before_leaving() {
    let (mut app, ctx) = bare_viewer();
    app.library.open = false;
    assert!(app.default_menu_visible());
    assert!(app.handle_back(&ctx));
    assert!(app.library.open && !app.default_menu_visible());
    assert!(!app.handle_back(&ctx));
}

#[test]
fn replacing_settings_ends_shortcut_editing_and_held_input() {
    let (mut app, _ctx) = bare_viewer();
    app.settings_open = true;
    app.shortcut_filter = "zoom".into();
    app.shortcut_search = Some(String::new());
    app.shortcut_editor = Some(settings::ShortcutEditor {
        index: Some(0),
        action: "open".into(),
        key: "O".into(),
        listening: false,
        error: String::new(),
    });
    app.held_key = Some((Key::ArrowRight, "next", 0.));
    let imported = Settings {
        slide_ms: 2500,
        ..Default::default()
    };
    app.replace_settings(imported.clone());
    assert_eq!(app.settings, imported);
    assert!(app.shortcut_editor.is_none() && app.shortcut_search.is_none());
    assert!(app.shortcut_filter.is_empty());
    assert!(app.held_key.is_none());
}

#[test]
fn spread_tooltips_and_setting_ranges_use_existing_catalog_keys() {
    for key in ["single-page-view", "spread-left", "spread-right"] {
        assert_ne!(tr(key), key, "{key} is not in the catalog");
    }
    let defaults = Settings::default();
    for ms in [
        defaults.slide_ms,
        defaults.key_delay_ms,
        defaults.key_repeat_ms,
        defaults.toast_ms,
        defaults.cursor_hide_ms,
    ] {
        assert!(limits::TIME_MS.contains(&ms) && ms % limits::TIME_STEP_MS == 0);
    }
    assert!(limits::SMALL_IMAGE_PERCENT.contains(&defaults.small_image_percent));
    assert!(limits::CACHE_IMAGE_LIMIT.contains(&defaults.cache_image_limit));
    assert!(limits::CACHE_MEMORY_MB.contains(&defaults.cache_memory_mb));
    assert!(limits::RECENT_LIMIT.contains(&defaults.recent_limit));
    assert!(limits::RECENT_LIMIT.contains(&defaults.recent_move_limit));
    assert!(limits::VIEW_MODES.contains(&defaults.view_mode.as_str()));
}
