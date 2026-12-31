//! Opening and creating the user's files. Android hands out `content://`
//! addresses instead of paths; everything above this module treats them alike.

use cryptainer_core::vault::Sink;
use cryptainer_core::{Result, Source};
use std::fs::File;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct Picked {
    pub path: String,
    pub name: String,
    /// Missing when the system can't tell.
    pub size: Option<u64>,
}

/// Details of chosen or dropped files. Folders and unreadable files are reported by name.
#[cfg(not(target_os = "android"))]
pub fn describe(paths: Vec<String>) -> Result<(Vec<Picked>, Vec<String>)> {
    let (mut files, mut refused) = (Vec::new(), Vec::new());
    for path in paths {
        let name = name_of(Path::new(&path));
        match std::fs::metadata(&path) {
            Ok(m) if m.is_file() => files.push(Picked {
                path,
                name,
                size: Some(m.len()),
            }),
            _ => refused.push(name),
        }
    }
    Ok((files, refused))
}

#[cfg(target_os = "android")]
pub fn describe(paths: Vec<String>) -> Result<(Vec<Picked>, Vec<String>)> {
    crate::android::describe(paths)
}

fn name_of(path: &Path) -> String {
    path.file_name().map_or_else(
        || path.to_string_lossy().into_owned(),
        |n| n.to_string_lossy().into_owned(),
    )
}

/// Opens on first use, so thousands of files don't need to be open at once.
struct Lazy {
    path: PathBuf,
    file: Option<File>,
    ended: bool,
}

impl Read for Lazy {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        if self.ended {
            return Ok(0);
        }
        let file = match &mut self.file {
            Some(f) => f,
            none => none.insert(File::open(&self.path)?),
        };
        let n = file.read(buf)?;
        if n == 0 && !buf.is_empty() {
            self.ended = true;
            self.file = None;
        }
        Ok(n)
    }
}

/// Android permission to read a file can end with the window, so open those now.
pub fn source(f: Picked) -> Result<Source> {
    let data: Box<dyn Read + Send> = if f.path.starts_with("content://") {
        Box::new(open_uri(&f.path, "r")?)
    } else {
        Box::new(Lazy {
            path: f.path.into(),
            file: None,
            ended: false,
        })
    };
    Ok(Source {
        mime: crate::mime::of(&f.name).into(),
        name: f.name,
        size: f.size,
        data,
    })
}

pub fn open(path: &str) -> Result<File> {
    if path.starts_with("content://") {
        open_uri(path, "r")
    } else {
        Ok(File::open(path)?)
    }
}

#[cfg(target_os = "android")]
fn open_uri(uri: &str, mode: &str) -> Result<File> {
    crate::android::open(uri, mode)
}

#[cfg(not(target_os = "android"))]
fn open_uri(_uri: &str, _mode: &str) -> Result<File> {
    Err(cryptainer_core::Error::invalid(
        "This kind of address only works on Android.",
    ))
}

/// Where an export is written. A partial file never takes the final name, except on
/// Android, whose file providers can't all rename: being killed there can leave one.
pub struct Output {
    pub file: File,
    target: Target,
}

enum Target {
    Path {
        part: PathBuf,
        to: PathBuf,
    },
    #[cfg_attr(not(target_os = "android"), allow(dead_code))]
    Uri(String),
}

pub fn create(to: &str) -> Result<Output> {
    if to.starts_with("content://") {
        let file = open_uri(to, "w")?;
        return Ok(Output {
            file,
            target: Target::Uri(to.into()),
        });
    }
    create_path(to)
}

fn create_path(to: &str) -> Result<Output> {
    let to = PathBuf::from(to);
    // A crash can leave a partial file behind, so take the next free name.
    let mut n = 0;
    let (file, part) = loop {
        let part = to.with_file_name(match n {
            0 => format!("{}.part", name_of(&to)),
            n => format!("{}.{n}.part", name_of(&to)),
        });
        match File::options().write(true).create_new(true).open(&part) {
            Ok(file) => break (file, part),
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists && n < 100 => n += 1,
            Err(e) => return Err(e.into()),
        }
    };
    Ok(Output {
        file,
        target: Target::Path { part, to },
    })
}

impl Output {
    /// The save dialog already asked before choosing an existing file.
    pub fn finish(self) -> Result<String> {
        // Some write errors, such as a full disk, only show up here.
        if let Err(e) = self.file.sync_all() {
            // Android's cloud providers hand out pipes, which can't be flushed to a disk.
            let pipe = matches!(
                e.kind(),
                std::io::ErrorKind::InvalidInput | std::io::ErrorKind::Unsupported
            );
            if !pipe {
                self.discard();
                return Err(e.into());
            }
        }
        drop(self.file);
        match self.target {
            Target::Path { part, to } => std::fs::rename(&part, &to)
                .map(|()| to.to_string_lossy().into_owned())
                .map_err(|e| {
                    remove(&part);
                    e.into()
                }),
            Target::Uri(uri) => Ok(uri),
        }
    }

    pub fn discard(self) {
        drop(self.file);
        match self.target {
            Target::Path { part, .. } => remove(&part),
            #[cfg(target_os = "android")]
            Target::Uri(uri) => crate::android::remove(&uri),
            #[cfg(not(target_os = "android"))]
            Target::Uri(..) => {}
        }
    }
}

fn remove(path: &Path) {
    if let Err(e) = std::fs::remove_file(path) {
        eprintln!("could not remove a partial file: {e}");
    }
}

/// A copy being saved in a folder picked on Android.
impl Sink for Output {
    fn writer(&mut self) -> &mut dyn Write {
        &mut self.file
    }

    fn finish(self) -> Result<String> {
        Output::finish(self)
    }

    fn discard(self) {
        Output::discard(self);
    }
}

#[cfg(target_os = "android")]
pub fn create_in(tree: &str, name: &str) -> Result<Output> {
    let (file, uri) = crate::android::create_in(tree, name, crate::mime::of(name))?;
    Ok(Output {
        file,
        target: Target::Uri(uri),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    #[test]
    fn a_partial_file_left_by_a_crash_does_not_block_the_next_export() {
        let dir = tempfile::tempdir().unwrap();
        let to = dir.path().join("a.ctnr");
        let to = to.to_str().unwrap();
        std::mem::forget(create_path(to).unwrap()); // killed: neither finished nor discarded
        let mut again = create_path(to).unwrap();
        again.file.write_all(b"whole").unwrap();
        again.finish().unwrap();
        assert_eq!(std::fs::read(to).unwrap(), b"whole");
    }
}
