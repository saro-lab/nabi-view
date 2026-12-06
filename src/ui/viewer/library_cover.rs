use super::*;
use std::sync::atomic::{AtomicU64, Ordering};

impl Viewer {
    pub(super) fn reuse_strip_cover(&mut self) {
        let Some(folder) = self.folder.as_deref() else {
            return;
        };
        #[cfg(any(target_os = "ios", target_os = "android", test))]
        let folder = self
            .mobile_selection
            .as_ref()
            .filter(|selection| selection.directory() == folder)
            .and_then(|selection| selection.source())
            .map_or(folder, |source| source.root.as_path());
        let Some((path, texture)) = self
            .thumbs
            .iter()
            .min_by(|(a, _), (b, _)| media::compare_file_names(a, b))
        else {
            return;
        };
        let Some(name) = path.file_name() else { return };
        let key = format!("strip/{:?}", texture.id());
        for item in &mut self.library.items {
            if item.entry.folder == folder && matches!(item.cover, Some(Cover::Image(_))) {
                item.strip_cover = Some((PathBuf::from(name), key.clone()));
                self.library
                    .thumbnails
                    .textures
                    .insert(key.clone(), (texture.clone(), self.frame));
            }
        }
    }
}

pub(super) fn cached_alternative(
    dir: &Path,
    job: &Job,
    first: &Path,
    limit: &AtomicU64,
) -> Option<Thumbnail> {
    const WARM_RANGE: usize = 20;
    let folder = &job.owner.1;
    if !folder.is_dir() || first.file_name() == job.strip_page.as_deref().and_then(Path::file_name)
    {
        return None;
    }
    let nearby = || {
        let mut pages: Vec<_> = media::images_in_folder(folder)
            .ok()?
            .take(1000)
            .filter_map(|path| path.file_name().map(PathBuf::from))
            .collect();
        pages.sort_by(|a, b| media::compare_file_names(a, b));
        Some((folder.clone(), pages))
    };
    #[cfg(any(target_os = "ios", target_os = "android", test))]
    let (local_folder, pages) = if let Some(record) = crate::core::documents::source_record(folder)
    {
        let local = crate::core::documents::source_local_path(first)?;
        (local.parent()?.to_owned(), record.pages)
    } else {
        nearby()?
    };
    #[cfg(not(any(target_os = "ios", target_os = "android", test)))]
    let (local_folder, pages) = nearby()?;
    for page in pages.into_iter().take(WARM_RANGE) {
        if limit.load(Ordering::Relaxed) == 0
            || job.strip_page.as_ref().is_some_and(|strip| {
                media::compare_file_names(&page, strip) != std::cmp::Ordering::Less
            })
        {
            break;
        }
        let logical = folder.join(&page);
        if logical == first {
            continue;
        }
        let local = local_folder.join(&page);
        #[cfg(any(target_os = "ios", target_os = "android", test))]
        if crate::core::documents::provider_cache_identity(&local).is_err() {
            continue;
        }
        for path in [&logical, &local] {
            if let Some(key) = library::thumbnail_key(path)
                && let Ok(pixels) = library::load_thumbnail(dir, &key)
            {
                return Some(Thumbnail {
                    pixels,
                    fallback: Some(key.clone()),
                    written: Some(key),
                });
            }
            if logical == local {
                break;
            }
        }
        #[cfg(any(target_os = "ios", target_os = "android", test))]
        if crate::core::documents::has_provider_thumbnail(&local) {
            let cache = crate::core::disk_cache::Cache::new(
                dir.parent()?.to_owned(),
                limit.load(Ordering::Relaxed),
            );
            let generation = cache.current_generation();
            if let Some(key) = cache.provider_thumbnail_key(&local, library::THUMBNAIL_EDGE)
                && let Some(cached) = cache.load(&key)
                && let Some(name) = library::thumbnail_key(&logical)
                && library::store_thumbnail_image(&cache, generation, &name, &cached.image, || {
                    limit.load(Ordering::Relaxed)
                })
                .unwrap_or(false)
            {
                return Some(Thumbnail {
                    pixels: cached.image,
                    fallback: Some(name.clone()),
                    written: Some(name),
                });
            }
        }
    }
    None
}
