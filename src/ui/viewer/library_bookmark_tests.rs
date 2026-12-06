use super::*;
use crate::core::photo_library::IOS_LIBRARY;

#[test]
fn pin_reuses_the_saved_bookmark_and_keeps_recent_and_other_bookmarks_independent() {
    let root = tempfile::tempdir().unwrap();
    let sources = root.path().join("document-sources");
    let folder = sources.join(IOS_LIBRARY);
    let saved = Entry {
        kind: Kind::Bookmark,
        image: Some(folder.join("saved.png")),
        name: Some("My photos".into()),
        thumbnail: Some("saved-thumbnail".into()),
        folder: folder.clone(),
        available: true,
    };
    let recent = Entry {
        kind: Kind::Recent,
        ..saved.clone()
    };
    let other = Entry {
        folder: sources.join("nabi-ios-screenshots"),
        image: None,
        ..saved.clone()
    };
    let mut library = Library::default();
    library.items = [recent.clone(), other.clone(), saved.clone()]
        .map(Item::new)
        .into();
    library.pin_bookmark(folder.clone());
    assert_eq!(library.items.len(), 3);
    assert_eq!(library.items[0].entry, recent);
    assert_eq!(library.items[1].entry, saved);
    assert_eq!(library.items[2].entry, other);

    let ctx = egui::Context::default();
    let _ = ctx.run_ui(Default::default(), |ui| {
        entry_list(ui, &library, Kind::Bookmark);
    });
    let button = |action: &str, path: &Path| ctx.read_response(egui::Id::unique((action, path)));
    let pinned = button("bookmark-folder", &folder).unwrap();
    assert!(pinned.rect.top() < button("bookmark-folder", &other.folder).unwrap().rect.top());
    assert!(button("bookmark-remove", &folder).is_none());
    assert!(button("bookmark-rename", &folder).is_some());
    assert!(button("bookmark-remove", &other.folder).is_some());
}

#[test]
fn missing_bookmark_targets_the_builtin_source_without_a_saved_row_or_marker() {
    let root = tempfile::tempdir().unwrap();
    let folder = root.path().join("document-sources").join(IOS_LIBRARY);
    let mut library = Library::default();
    library.pin_bookmark(folder.clone());
    library.pin_bookmark(folder.clone());
    assert_eq!(library.items.len(), 1);
    let shortcut = &library.items[0];
    assert!(shortcut.entry.available && !shortcut.can_remove && !shortcut.can_rename);
    assert_eq!(shortcut.entry.kind, Kind::Bookmark);
    assert_eq!(shortcut.entry.folder, folder);
    assert!(shortcut.entry.image.is_none());
    assert_eq!(shortcut.entry.title(), tr("photo-library"));
    let source = crate::core::documents::source_record(&shortcut.entry.folder).unwrap();
    assert_eq!(source.id, IOS_LIBRARY);
    assert!(source.pages.is_empty());
    assert!(!folder.exists());
}
