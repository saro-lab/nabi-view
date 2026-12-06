use std::io;
#[cfg(not(any(target_os = "ios", target_os = "android")))]
use std::path::PathBuf;

#[derive(Clone)]
pub(super) enum Destination {
    #[cfg(not(any(target_os = "ios", target_os = "android")))]
    Local(PathBuf),
    #[cfg(any(target_os = "ios", target_os = "android"))]
    Provider(crate::platform::export_folder::Folder),
}
impl Destination {
    pub(super) fn label(&self) -> String {
        match self {
            #[cfg(not(any(target_os = "ios", target_os = "android")))]
            Self::Local(path) => path.display().to_string(),
            #[cfg(any(target_os = "ios", target_os = "android"))]
            Self::Provider(folder) => folder.label.clone(),
        }
    }
    pub(super) fn temporary(&self) -> io::Result<tempfile::NamedTempFile> {
        match self {
            #[cfg(not(any(target_os = "ios", target_os = "android")))]
            Self::Local(path) => tempfile::NamedTempFile::new_in(path),
            #[cfg(any(target_os = "ios", target_os = "android"))]
            Self::Provider(_) => crate::platform::mobile::conversion_temp(),
        }
    }
    pub(super) fn save(
        &self,
        temp: tempfile::NamedTempFile,
        name: &str,
        _mime: &str,
    ) -> io::Result<()> {
        match self {
            #[cfg(not(any(target_os = "ios", target_os = "android")))]
            Self::Local(dir) => temp
                .persist_noclobber(dir.join(name))
                .map(|_| ())
                .map_err(|e| e.error),
            #[cfg(any(target_os = "ios", target_os = "android"))]
            Self::Provider(f) => {
                crate::platform::export_folder::store(&f.token, temp.path(), name, _mime)
            }
        }
    }
}
