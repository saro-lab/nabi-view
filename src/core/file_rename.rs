use std::borrow::Cow;
use std::{
    collections::HashMap,
    fs, io,
    path::{Path, PathBuf},
};

#[derive(Clone, Debug)]
pub(crate) struct Entry {
    pub source: PathBuf,
    pub target: PathBuf,
}

#[derive(Clone, Debug)]
pub(crate) struct Plan {
    pub entries: Vec<Entry>,
}

#[derive(Clone, Debug)]
pub(crate) struct Error {
    pub path: PathBuf,
    pub message: &'static str,
    pub detail: String,
}
impl Error {
    fn new(path: &Path, message: &'static str) -> Self {
        Self {
            path: path.into(),
            message,
            detail: String::new(),
        }
    }
    fn io(path: &Path, error: impl std::fmt::Display) -> Self {
        Self {
            path: path.into(),
            message: "rename-file-error",
            detail: error.to_string(),
        }
    }
    pub fn display(&self) -> String {
        let message = crate::i18n::tr(self.message);
        if self.detail.is_empty() {
            format!("{message}\n{}", self.path.display())
        } else {
            format!("{message}\n{}\n{}", self.path.display(), self.detail)
        }
    }
}

#[cfg(target_os = "macos")]
fn filename_text(text: &str) -> Cow<'_, str> {
    if !text.chars().any(|c| matches!(c, 'ᅡ'..='ᅵ' | 'ᆨ'..='ᇂ')) {
        return Cow::Borrowed(text);
    }
    let mut chars = text.chars().peekable();
    let mut out = String::with_capacity(text.len());
    while let Some(mut c) = chars.next() {
        if ('ᄀ'..='ᄒ').contains(&c)
            && let Some(vowel) = chars.next_if(|v| ('ᅡ'..='ᅵ').contains(v))
        {
            let leading = c as u32 - 'ᄀ' as u32;
            let medial = vowel as u32 - 'ᅡ' as u32;
            c = char::from_u32('가' as u32 + (leading * 21 + medial) * 28).unwrap();
        }
        if ('가'..='힣').contains(&c)
            && (c as u32 - '가' as u32).is_multiple_of(28)
            && let Some(final_jamo) = chars.next_if(|t| ('ᆨ'..='ᇂ').contains(t))
        {
            c = char::from_u32(c as u32 + (final_jamo as u32 - 0x11a7)).unwrap();
        }
        out.push(c);
    }
    Cow::Owned(out)
}

#[cfg(not(target_os = "macos"))]
fn filename_text(text: &str) -> Cow<'_, str> {
    Cow::Borrowed(text)
}

impl Plan {
    pub fn new(paths: &[PathBuf]) -> Self {
        Self {
            entries: paths
                .iter()
                .map(|path| Entry {
                    source: path.clone(),
                    target: path.file_name().and_then(|name| name.to_str()).map_or_else(
                        || path.clone(),
                        |name| path.with_file_name(filename_text(name).as_ref()),
                    ),
                })
                .collect(),
        }
    }
    pub fn digits(&self) -> usize {
        self.entries.len().max(1).to_string().len().max(4)
    }
    pub fn changes(&self) -> usize {
        self.entries.iter().filter(|e| e.source != e.target).count()
    }
    pub fn folder_names(&self, digits: usize) -> Result<Self, Error> {
        let mut next = self.clone();
        for (index, entry) in next.entries.iter_mut().enumerate() {
            let folder = entry
                .source
                .parent()
                .and_then(Path::file_name)
                .and_then(|v| v.to_str())
                .ok_or_else(|| Error::new(&entry.source, "rename-invalid-name"))?;
            let stem = format!(
                "{folder}_{:0width$}",
                index + 1,
                width = digits.clamp(1, 20)
            );
            entry.target = with_stem(&entry.target, &stem)?;
        }
        Ok(next)
    }
    pub fn replace(&self, from: &str, to: &str) -> Result<Self, Error> {
        if from.is_empty() {
            return Ok(self.clone());
        }
        let mut next = self.clone();
        let from = filename_text(from);
        let to = filename_text(to);
        for entry in &mut next.entries {
            let stem = entry
                .target
                .file_stem()
                .and_then(|v| v.to_str())
                .ok_or_else(|| Error::new(&entry.source, "rename-invalid-name"))?;
            if stem.contains(from.as_ref()) && from != to {
                entry.target = with_stem(&entry.target, &stem.replace(from.as_ref(), &to))?;
            }
        }
        Ok(next)
    }
}
fn with_stem(source: &Path, stem: &str) -> Result<PathBuf, Error> {
    if stem.is_empty() || stem.contains(['/', '\\']) {
        return Err(Error::new(source, "rename-invalid-name"));
    }
    let mut name = std::ffi::OsString::from(filename_text(stem).as_ref());
    if let Some(extension) = source.extension() {
        name.push(".");
        name.push(extension);
    }
    Ok(source.with_file_name(name))
}

fn same_extension(source: &Path, target: &Path) -> bool {
    let (original, renamed) = (source.extension(), target.extension());
    original == renamed
        || original
            .and_then(|e| e.to_str())
            .zip(renamed.and_then(|e| e.to_str()))
            .is_some_and(|(a, b)| filename_text(a) == b)
}

pub(crate) fn valid_name(path: &Path) -> bool {
    let Some(name) = path.file_name().and_then(|v| v.to_str()) else {
        return false;
    };
    let base = name
        .split('.')
        .next()
        .unwrap_or_default()
        .trim_end()
        .to_ascii_uppercase();
    !name.is_empty()
        && name.len() <= 255
        && name.encode_utf16().count() <= 255
        && !name.ends_with(['.', ' '])
        && !name
            .chars()
            .any(|c| c.is_control() || "<>:\"/\\|?*".contains(c))
        && !matches!(
            base.as_str(),
            "CON" | "PRN" | "AUX" | "NUL" | "CONIN$" | "CONOUT$"
        )
        && !["COM", "LPT"].iter().any(|prefix| {
            base.strip_prefix(prefix).is_some_and(|n| {
                matches!(
                    n,
                    "1" | "2" | "3" | "4" | "5" | "6" | "7" | "8" | "9" | "¹" | "²" | "³"
                )
            })
        })
}
#[derive(Clone)]
struct FileStamp {
    metadata: fs::Metadata,
    #[cfg(windows)]
    id: Option<(u64, u128)>,
}

#[cfg(not(windows))]
fn file_stamp(path: &Path) -> io::Result<FileStamp> {
    Ok(FileStamp {
        metadata: fs::symlink_metadata(path)?,
    })
}

#[cfg(windows)]
fn file_stamp(path: &Path) -> io::Result<FileStamp> {
    use std::os::windows::{fs::OpenOptionsExt, io::AsRawHandle};
    use windows::Win32::{
        Foundation::HANDLE,
        Storage::FileSystem::{
            BY_HANDLE_FILE_INFORMATION, FILE_FLAG_BACKUP_SEMANTICS, FILE_FLAG_OPEN_REPARSE_POINT,
            FILE_ID_INFO, FileIdInfo, GetFileInformationByHandle, GetFileInformationByHandleEx,
        },
    };

    let file = fs::File::options()
        .access_mode(0)
        .custom_flags(FILE_FLAG_BACKUP_SEMANTICS.0 | FILE_FLAG_OPEN_REPARSE_POINT.0)
        .open(path)?;
    let metadata = file.metadata()?;
    if !metadata.is_file() {
        return Ok(FileStamp { metadata, id: None });
    }

    let handle = HANDLE(file.as_raw_handle());
    let mut info = FILE_ID_INFO::default();
    let id = if unsafe {
        GetFileInformationByHandleEx(
            handle,
            FileIdInfo,
            (&mut info as *mut FILE_ID_INFO).cast(),
            std::mem::size_of::<FILE_ID_INFO>() as u32,
        )
    }
    .is_ok()
    {
        (
            info.VolumeSerialNumber,
            u128::from_le_bytes(info.FileId.Identifier),
        )
    } else {
        let mut info = BY_HANDLE_FILE_INFORMATION::default();
        unsafe { GetFileInformationByHandle(handle, &mut info) }
            .map_err(|error| io::Error::from_raw_os_error((error.code().0 & 0xffff) as i32))?;
        let index = (u64::from(info.nFileIndexHigh) << 32) | u64::from(info.nFileIndexLow);
        (u64::from(info.dwVolumeSerialNumber), u128::from(index))
    };
    Ok(FileStamp {
        metadata,
        id: Some(id),
    })
}

fn same_file(a: &FileStamp, b: &FileStamp) -> bool {
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        if a.metadata.dev() != b.metadata.dev() || a.metadata.ino() != b.metadata.ino() {
            return false;
        }
    }
    #[cfg(windows)]
    {
        if a.id.is_none() || a.id != b.id {
            return false;
        }
    }
    b.metadata.is_file()
        && a.metadata.len() == b.metadata.len()
        && a.metadata.modified().ok() == b.metadata.modified().ok()
}

#[derive(Clone)]
pub(crate) struct CheckedPlan {
    pub plan: Plan,
    metadata: Vec<FileStamp>,
    occupants: Vec<Option<usize>>,
}

pub(crate) fn name_key(path: &Path) -> String {
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    filename_text(&name).to_lowercase()
}

pub(crate) fn check(plan: Plan, baseline: Option<&CheckedPlan>) -> Result<CheckedPlan, Error> {
    let folder = plan.entries.first().and_then(|e| e.source.parent());
    let mut sources = HashMap::new();
    let mut source_names: HashMap<String, Vec<usize>> = HashMap::new();
    let mut names: HashMap<String, usize> = HashMap::new();
    let mut metadata = Vec::with_capacity(plan.entries.len());
    for (index, entry) in plan.entries.iter().enumerate() {
        if entry.source.parent() != folder
            || entry.target.parent() != folder
            || sources.insert(entry.source.clone(), index).is_some()
            || (entry.source != entry.target
                && (!valid_name(&entry.target) || !same_extension(&entry.source, &entry.target)))
        {
            return Err(Error::new(&entry.target, "rename-invalid-name"));
        }
        source_names
            .entry(name_key(&entry.source))
            .or_default()
            .push(index);
        let name = name_key(&entry.target);
        if let Some(previous) = names.insert(name, index)
            && (entry.source != entry.target
                || plan.entries[previous].source != plan.entries[previous].target)
        {
            return Err(Error::new(&entry.target, "rename-conflict"));
        }
        let stamp = file_stamp(&entry.source).map_err(|e| Error::io(&entry.source, e))?;
        if !stamp.metadata.is_file() {
            return Err(Error::new(&entry.source, "rename-invalid-source"));
        }
        if let Some(before) = baseline
            && (before
                .plan
                .entries
                .get(index)
                .is_none_or(|e| e.source != entry.source)
                || before
                    .metadata
                    .get(index)
                    .is_none_or(|m| !same_file(m, &stamp)))
        {
            return Err(Error::new(&entry.source, "rename-source-changed"));
        }
        metadata.push(stamp);
    }
    let mut occupants = vec![None; plan.entries.len()];
    for (index, entry) in plan
        .entries
        .iter()
        .enumerate()
        .filter(|(_, e)| e.source != e.target)
    {
        match file_stamp(&entry.target) {
            Ok(stamp) => {
                let owner = sources.get(&entry.target).copied().or_else(|| {
                    source_names
                        .get(&name_key(&entry.target))?
                        .iter()
                        .copied()
                        .find(|&i| same_file(&metadata[i], &stamp))
                });
                if let Some(owner) = owner
                    && plan.entries[owner].source != plan.entries[owner].target
                {
                    occupants[index] = Some(owner);
                } else {
                    return Err(Error::new(&entry.target, "rename-conflict"));
                }
            }
            Err(e) if e.kind() == io::ErrorKind::NotFound => {}
            Err(e) => return Err(Error::io(&entry.target, e)),
        }
    }
    Ok(CheckedPlan {
        plan,
        metadata,
        occupants,
    })
}

#[derive(Default)]
pub(crate) struct RenameResult {
    pub renamed: Vec<(PathBuf, PathBuf)>,
    pub errors: Vec<Error>,
}

pub(crate) fn rename(checked: CheckedPlan, progress: impl FnMut(usize)) -> RenameResult {
    rename_with(checked, rename_noclobber, progress)
}

fn rename_with(
    checked: CheckedPlan,
    mut move_file: impl FnMut(&Path, &Path) -> io::Result<()>,
    mut progress: impl FnMut(usize),
) -> RenameResult {
    let mut result = RenameResult::default();
    let checked = match check(checked.plan.clone(), Some(&checked)) {
        Ok(value) => value,
        Err(error) => {
            result.errors.push(error);
            return result;
        }
    };
    let entries = &checked.plan.entries;
    let mut ready = std::collections::VecDeque::new();
    let mut waiting = vec![None; entries.len()];
    let mut pending = vec![false; entries.len()];
    for (i, entry) in entries.iter().enumerate() {
        if entry.source == entry.target {
            continue;
        }
        pending[i] = true;
        if let Some(owner) = checked.occupants[i] {
            waiting[owner] = Some(i);
        } else {
            ready.push_back(i);
        }
    }
    let mut current: Vec<_> = entries.iter().map(|e| e.source.clone()).collect();
    let mut journal = Vec::new();
    let mut staging = None;
    let mut relocate = |i: usize, target: &Path| -> Result<(), Error> {
        let path = &current[i];
        let stamp = file_stamp(path).map_err(|e| Error::io(path, e))?;
        if !same_file(&checked.metadata[i], &stamp) {
            return Err(Error::new(path, "rename-source-changed"));
        }
        move_file(path, target).map_err(|e| Error::io(target, e))?;
        journal.push((i, std::mem::replace(&mut current[i], target.to_owned())));
        Ok(())
    };
    let operation = (|| -> Result<(), Error> {
        while let Some(i) = ready.pop_front() {
            relocate(i, &entries[i].target)?;
            pending[i] = false;
            progress(i);
            if let Some(next) = waiting[i] {
                ready.push_back(next);
            }
        }
        let cycles: Vec<_> = (0..entries.len()).filter(|&i| pending[i]).collect();
        if let Some(&first) = cycles.first() {
            let parent = entries[first].source.parent().unwrap();
            let dir = tempfile::Builder::new()
                .prefix(".nabi-rename-")
                .tempdir_in(parent)
                .map_err(|e| Error::io(parent, e))?
                .keep();
            let dir = staging.insert(dir);
            for &i in &cycles {
                relocate(i, &dir.join(i.to_string()))?;
            }
            for i in cycles {
                relocate(i, &entries[i].target)?;
                progress(i);
            }
        }
        Ok(())
    })();
    if let Err(error) = operation {
        result.errors.push(error);
        for (i, previous) in journal.into_iter().rev() {
            let path = &current[i];
            let restore = file_stamp(path).and_then(|stamp| {
                if same_file(&checked.metadata[i], &stamp) {
                    move_file(path, &previous)
                } else {
                    Err(io::Error::other("File changed during rename"))
                }
            });
            match restore {
                Ok(()) => current[i] = previous,
                Err(e) => result.errors.push(Error::io(path, e)),
            }
        }
    }
    for (entry, path) in entries.iter().zip(current) {
        if path != entry.source {
            result.renamed.push((entry.source.clone(), path));
        }
    }
    if let Some(dir) = staging
        && let Err(error) = fs::remove_dir(&dir)
    {
        result.errors.push(Error::io(&dir, error));
    }
    result
}

#[cfg(target_os = "macos")]
fn rename_noclobber(source: &Path, target: &Path) -> io::Result<()> {
    use std::{ffi::CString, os::unix::ffi::OsStrExt};
    unsafe extern "C" {
        fn renamex_np(
            from: *const std::ffi::c_char,
            to: *const std::ffi::c_char,
            flags: u32,
        ) -> i32;
    }
    let source = CString::new(source.as_os_str().as_bytes())?;
    let target = CString::new(target.as_os_str().as_bytes())?;
    if unsafe { renamex_np(source.as_ptr(), target.as_ptr(), 0x00000004) } == 0 {
        Ok(())
    } else {
        Err(io::Error::last_os_error())
    }
}
#[cfg(target_os = "linux")]
fn rename_noclobber(source: &Path, target: &Path) -> io::Result<()> {
    use std::{ffi::CString, os::unix::ffi::OsStrExt};
    let source = CString::new(source.as_os_str().as_bytes())?;
    let target = CString::new(target.as_os_str().as_bytes())?;
    if unsafe {
        libc::renameat2(
            libc::AT_FDCWD,
            source.as_ptr(),
            libc::AT_FDCWD,
            target.as_ptr(),
            libc::RENAME_NOREPLACE,
        )
    } == 0
    {
        Ok(())
    } else {
        Err(io::Error::last_os_error())
    }
}
#[cfg(windows)]
fn rename_noclobber(source: &Path, target: &Path) -> io::Result<()> {
    use std::os::windows::ffi::OsStrExt;
    use windows::{
        Win32::Storage::FileSystem::{MOVE_FILE_FLAGS, MoveFileExW},
        core::PCWSTR,
    };
    let source: Vec<_> = source.as_os_str().encode_wide().chain(Some(0)).collect();
    let target: Vec<_> = target.as_os_str().encode_wide().chain(Some(0)).collect();
    unsafe {
        MoveFileExW(
            PCWSTR(source.as_ptr()),
            PCWSTR(target.as_ptr()),
            MOVE_FILE_FLAGS(0),
        )
    }
    .map_err(|error| io::Error::from_raw_os_error((error.code().0 & 0xffff) as i32))
}
#[cfg(not(any(target_os = "macos", target_os = "linux", windows)))]
fn rename_noclobber(_: &Path, _: &Path) -> io::Result<()> {
    Err(io::Error::new(
        io::ErrorKind::Unsupported,
        "Renaming original files is unavailable on this platform.",
    ))
}

#[cfg(test)]
mod tests;
