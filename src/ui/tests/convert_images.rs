use super::*;
use crate::core::{
    commands::default_shortcut_rows,
    settings::{KeyboardShortcut, Settings},
};
use crate::i18n::Language;

fn row_fill(window: &TestWindow, name: &str) -> Option<Color32> {
    let center = window.label_position(name);
    window.paint.iter().find_map(|shape| match &shape.shape {
        Shape::Rect(row)
            if row.rect.contains(center) && row.rect.height() < 32. && row.rect.width() > 200. =>
        {
            Some(row.fill)
        }
        _ => None,
    })
}

#[test]
fn convert_images_from_window_preserves_originals_and_continues_after_errors() {
    let mut keys = default_shortcut_rows();
    keys.push(KeyboardShortcut {
        action: "convert-images".into(),
        key: "N".into(),
    });
    let mut window = TestWindow::sample_with_settings(&Settings {
        language: Language::English,
        keyboard_shortcuts: Some(keys),
        ..Default::default()
    });
    window.app.launched_folders = Some(Vec::new());
    let dir = window._images.as_ref().unwrap().path().to_owned();
    let original = std::fs::read(dir.join("01 Alpine Light.png")).unwrap();
    std::fs::create_dir(dir.join("01 Alpine Light.jpg")).unwrap();
    std::fs::write(dir.join("02 Pelagic.png"), b"broken").unwrap();
    window.reveal_controls();
    window.wait_for("(1/5)");
    window.draw(Some(Key::Space));
    window.draw(Some(Key::N));
    window.wait_for("01 Alpine Light.jpg");
    for _ in 0..3 {
        window.draw(None);
    }
    assert!(window.draw(None).0.contains("and 4 more"));
    window.label_position("Preview (0/5)");
    window.label_position("Before");
    window.label_position("After");
    let button = window.label_position("Convert");
    assert!(
        (button.x - window.screen_size.x / 2.).abs() < 2.,
        "{button:?}"
    );
    let conflict = window.label_position("01 Alpine Light.jpg");
    assert_eq!(row_fill(&window, "01 Alpine Light.jpg"), None);
    window.pointer(conflict.x, conflict.y);
    window.wait_for(crate::i18n::tr("convert-name-conflict"));
    window.click(window.label_position("Convert"));
    window.wait_for("Save in the same folder as the originals?");
    for _ in 0..3 {
        window.draw(None);
    }
    window.click(window.label_position("Cancel"));
    for _ in 0..3 {
        window.draw(None);
    }
    assert!(!dir.join("03 Dune Forms.jpg").exists());
    window.click(window.label_position("Convert"));
    window.wait_for("Save in the same folder as the originals?");
    for _ in 0..3 {
        window.draw(None);
    }
    window.wait_for("Images with conflicting output names will be skipped.");
    std::fs::write(dir.join("05 Evergreen.jpg"), b"added after the preview").unwrap();
    window.click(window.label_position("Convert"));
    window.wait_for("Saved 2");
    window.label_position("Preview (5/5) / Skipped 2 / Errors 1");
    let skipped = row_fill(&window, "01 Alpine Light.jpg").unwrap();
    let success = row_fill(&window, "03 Dune Forms.jpg").unwrap();
    assert!(skipped.r() > skipped.g() && success.g() > success.r());
    assert_eq!(row_fill(&window, "02 Pelagic.png"), Some(skipped));
    assert_eq!(row_fill(&window, "05 Evergreen.jpg"), Some(skipped));
    window.assert_contiguous_rows(&[skipped, success], 5);
    assert_eq!(
        window.app.launched_folders.as_deref(),
        Some(std::slice::from_ref(&dir))
    );
    window.draw(Some(Key::Escape));
    press_undo(&mut window);
    window.wait_for("There are no images to restore.");
    assert!(dir.join("01 Alpine Light.jpg").is_dir());
    assert_eq!(
        std::fs::read(dir.join("01 Alpine Light.png")).unwrap(),
        original
    );
    assert_eq!(
        std::fs::read(dir.join("05 Evergreen.jpg")).unwrap(),
        b"added after the preview"
    );
    assert!(!dir.join("02 Pelagic.jpg").exists());
    for name in ["01 Alpine Light (2).jpg", "05 Evergreen (2).jpg"] {
        assert!(!dir.join(name).exists());
    }
    for name in ["03 Dune Forms.jpg", "04 After Dark.jpg"] {
        assert_eq!(
            image::guess_format(&std::fs::read(dir.join(name)).unwrap()).unwrap(),
            image::ImageFormat::Jpeg
        );
    }
}

#[test]
fn phone_offers_to_open_the_output_after_conversion() {
    let _phone = PhonePreview::enter();
    let mut window = TestWindow::sample_with_settings(&Settings {
        language: Language::English,
        ..Default::default()
    });
    window.screen_size = egui::vec2(390., 844.);
    window.wait_for("(1/5)");
    window.click(window.titlebar_icon("menu").rect.center());
    for _ in 0..3 {
        window.draw(None);
    }
    window.click(
        window
            .menu_tile("convert-images")
            .unwrap()
            .interact_rect
            .center(),
    );
    window.wait_for("01 Alpine Light.jpg");
    for _ in 0..3 {
        window.draw(None);
    }
    window.screen_size.y = 360.;
    for _ in 0..4 {
        window.draw(None);
    }
    let header = window.label_position("After");
    let first = window.label_position("01 Alpine Light.jpg");
    window.pointer(first.x, first.y);
    window.draw_events(
        vec![Event::MouseWheel {
            phase: egui::TouchPhase::Move,
            source: egui::MouseWheelSource::Wheel,
            unit: egui::MouseWheelUnit::Point,
            delta: egui::vec2(0., -500.),
            modifiers: egui::Modifiers::NONE,
        }],
        egui::Modifiers::NONE,
    );
    for _ in 0..30 {
        window.draw(None);
    }
    let last = window.label_position("05 Evergreen.jpg");
    assert_eq!(window.label_position("After"), header);
    assert!(header.y < last.y && last.y < window.label_position("Convert").y);
    window.screen_size.y = 844.;
    for _ in 0..4 {
        window.draw(None);
    }
    let button = window.label_position("Convert");
    assert!(
        (button.x - 195.).abs() < 2. && (button.y - (844. - 12. - 22.)).abs() < 4.,
        "{button:?}"
    );
    window.click(button);
    window.wait_for("Save in the same folder as the originals?");
    for _ in 0..3 {
        window.draw(None);
    }
    window.click(window.label_position("Convert"));
    window.wait_for("Open the folder containing the converted images?");
    for _ in 0..3 {
        window.draw(None);
    }
    window.click(window.label_position("Open"));
    window.wait_for("/10)");
    assert!(!window.draw(None).0.contains("Convert images"));
    assert!(window.menu_tile("open").is_none());
}

#[test]
fn duplicate_output_names_mark_both_preview_rows_and_count_as_skipped() {
    let folder = tempfile::tempdir().unwrap();
    let photo = folder.path().join("Photo.png");
    std::fs::copy(sample_path().unwrap(), &photo).unwrap();
    image::open(&photo)
        .unwrap()
        .save(folder.path().join("photo.bmp"))
        .unwrap();
    let mut keys = default_shortcut_rows();
    keys.push(KeyboardShortcut {
        action: "convert-images".into(),
        key: "N".into(),
    });
    let mut window = TestWindow::open_with_settings(
        Some(photo),
        &Settings {
            language: Language::English,
            keyboard_shortcuts: Some(keys),
            ..Default::default()
        },
    );
    window.reveal_controls();
    window.wait_for("/2)");
    window.draw(Some(Key::N));
    window.wait_for("Photo.jpg");
    for name in ["Photo.jpg", "photo.jpg"] {
        let row = window.label_position(name);
        window.pointer(row.x, row.y);
        window.wait_for(crate::i18n::tr("convert-name-conflict"));
    }
    window.click(window.label_position("Convert"));
    window.wait_for("Images with conflicting output names will be skipped.");
    for _ in 0..3 {
        window.draw(None);
    }
    window.click(window.label_position("Convert"));
    window.wait_for("Saved 0");
    window.label_position("Preview (2/2) / Skipped 2");
    assert!(!folder.path().join("Photo.jpg").exists());
}
