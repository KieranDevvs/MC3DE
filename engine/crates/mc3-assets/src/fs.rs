//! The files the engine reads and writes: `std::fs` on the desktop, and in the browser build (PC-09, PC-only) what the
//! engine's worker finds for them (`web/files.js`): files kept in the browser's private storage, sound read in place from
//! the user's disc image, and models the disc tool makes from it when they are opened. Every call answers at once.

#[cfg(not(target_arch = "wasm32"))]
pub use std::fs::*;

#[cfg(target_arch = "wasm32")]
pub use web::*;

/// `Path::exists`, `is_file` and `is_dir` by names that also work in the browser, where the standard ones find nothing.
pub trait OnDisk {
    fn on_disk(&self) -> bool;
    fn file_on_disk(&self) -> bool;
    fn dir_on_disk(&self) -> bool;
}

#[cfg(not(target_arch = "wasm32"))]
impl OnDisk for std::path::Path {
    fn on_disk(&self) -> bool {
        self.exists()
    }
    fn file_on_disk(&self) -> bool {
        self.is_file()
    }
    fn dir_on_disk(&self) -> bool {
        self.is_dir()
    }
}

#[cfg(target_arch = "wasm32")]
mod web {
    use std::io::{Error, ErrorKind, Read, Result, Seek, SeekFrom};
    use std::path::{Component, Path, PathBuf};
    use wasm_bindgen::prelude::*;

    #[wasm_bindgen(js_namespace = mc3files)]
    extern "C" {
        /// 0 nothing, 1 a file, 2 a folder. A file may not have been made from the disc yet.
        fn kind(path: &str) -> u32;
        /// The size of a file about to be read, made from the disc first if need be; -1 without one.
        fn open(path: &str) -> f64;
        /// Fills `out` from `offset`; false when it could not, or when the file has to be opened again.
        fn read_at(path: &str, offset: f64, out: &mut [u8]) -> bool;
        /// The folder's names, a folder's with a `/` at its end.
        fn list(path: &str) -> Vec<String>;
        fn store(path: &str, data: &[u8]) -> bool;
        fn remove(path: &str) -> bool;
        fn move_to(from: &str, to: &str) -> bool;
        /// When the file was written, in ms since 1970; 0 when that is not known.
        fn modified_ms(path: &str) -> f64;
    }

    /// The path as the page's files name it: `/` between the parts, `.` and `..` worked out, from the root.
    fn name(path: &Path) -> String {
        let mut parts: Vec<String> = Vec::new();
        for c in path.to_string_lossy().replace('\\', "/").split('/') {
            match c {
                "" | "." => {}
                ".." => {
                    parts.pop();
                }
                p => parts.push(p.to_owned()),
            }
        }
        parts.join("/")
    }

    fn missing(path: &Path) -> Error {
        Error::new(ErrorKind::NotFound, format!("no file {}", path.display()))
    }

    fn fill(name: &str, at: u64, out: &mut [u8]) -> Result<()> {
        let ok = read_at(name, at as f64, out) || (open(name) >= 0.0 && read_at(name, at as f64, out));
        done(ok, Path::new(name))
    }

    fn done(ok: bool, path: &Path) -> Result<()> {
        ok.then_some(()).ok_or_else(|| Error::other(format!("browser storage refused {}", path.display())))
    }

    pub fn read(path: impl AsRef<Path>) -> Result<Vec<u8>> {
        let path = path.as_ref();
        let mut out = vec![0; File::open(path)?.size as usize];
        fill(&name(path), 0, &mut out)?;
        Ok(out)
    }

    pub fn read_to_string(path: impl AsRef<Path>) -> Result<String> {
        String::from_utf8(read(path)?).map_err(|e| Error::new(ErrorKind::InvalidData, e))
    }

    pub fn write(path: impl AsRef<Path>, data: impl AsRef<[u8]>) -> Result<()> {
        done(store(&name(path.as_ref()), data.as_ref()), path.as_ref())
    }

    /// Folders are only the beginnings of file names here.
    pub fn create_dir_all(_: impl AsRef<Path>) -> Result<()> {
        Ok(())
    }

    pub fn remove_file(path: impl AsRef<Path>) -> Result<()> {
        done(remove(&name(path.as_ref())), path.as_ref())
    }

    pub fn remove_dir_all(path: impl AsRef<Path>) -> Result<()> {
        done(remove(&name(path.as_ref())), path.as_ref())
    }

    pub fn rename(from: impl AsRef<Path>, to: impl AsRef<Path>) -> Result<()> {
        done(move_to(&name(from.as_ref()), &name(to.as_ref())), from.as_ref())
    }

    pub struct Metadata {
        ms: f64,
    }

    impl Metadata {
        pub fn modified(&self) -> Result<crate::time::SystemTime> {
            if self.ms <= 0.0 {
                return Err(Error::other("no time kept"));
            }
            Ok(crate::time::UNIX_EPOCH + std::time::Duration::from_millis(self.ms as u64))
        }
    }

    pub fn metadata(path: impl AsRef<Path>) -> Result<Metadata> {
        let path = path.as_ref();
        if kind(&name(path)) == 0 {
            return Err(missing(path));
        }
        Ok(Metadata { ms: modified_ms(&name(path)) })
    }

    pub struct DirEntry {
        path: PathBuf,
    }

    impl DirEntry {
        pub fn path(&self) -> PathBuf {
            self.path.clone()
        }

        pub fn file_name(&self) -> std::ffi::OsString {
            self.path.components().next_back().map(Component::as_os_str).unwrap_or_default().to_owned()
        }

        pub fn metadata(&self) -> Result<Metadata> {
            metadata(&self.path)
        }
    }

    pub fn read_dir(path: impl AsRef<Path>) -> Result<std::vec::IntoIter<Result<DirEntry>>> {
        let path = path.as_ref();
        if kind(&name(path)) != 2 {
            return Err(missing(path));
        }
        let all: Vec<_> = list(&name(path)).iter().map(|n| Ok(DirEntry { path: path.join(n.trim_end_matches('/')) })).collect();
        Ok(all.into_iter())
    }

    pub struct File {
        name: String,
        size: u64,
        at: u64,
    }

    impl File {
        pub fn open(path: impl AsRef<Path>) -> Result<File> {
            let path = path.as_ref();
            let name = name(path);
            match open(&name) {
                n if n >= 0.0 => Ok(File { name, size: n as u64, at: 0 }),
                _ => Err(missing(path)),
            }
        }
    }

    impl Read for File {
        fn read(&mut self, out: &mut [u8]) -> Result<usize> {
            let n = (self.size.saturating_sub(self.at)).min(out.len() as u64) as usize;
            if n > 0 {
                fill(&self.name, self.at, &mut out[..n])?;
            }
            self.at += n as u64;
            Ok(n)
        }
    }

    impl Seek for File {
        fn seek(&mut self, to: SeekFrom) -> Result<u64> {
            let at = match to {
                SeekFrom::Start(n) => Some(n),
                SeekFrom::End(n) => self.size.checked_add_signed(n),
                SeekFrom::Current(n) => self.at.checked_add_signed(n),
            };
            self.at = at.ok_or_else(|| Error::new(ErrorKind::InvalidInput, "seek before the start"))?;
            Ok(self.at)
        }
    }

    impl super::OnDisk for Path {
        fn on_disk(&self) -> bool {
            kind(&name(self)) != 0
        }
        fn file_on_disk(&self) -> bool {
            kind(&name(self)) == 1
        }
        fn dir_on_disk(&self) -> bool {
            kind(&name(self)) == 2
        }
    }
}
