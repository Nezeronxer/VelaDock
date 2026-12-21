use std::{
    fs, io,
    path::{Path, PathBuf},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc::{self, Receiver},
    },
};

#[derive(Debug)]
pub struct Item {
    pub path: PathBuf,
    pub bytes: u64,
    pub folder: bool,
    pub incomplete: bool,
}

pub(crate) fn linked(meta: &fs::Metadata) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        meta.file_attributes() & 0x400 != 0
    }
    #[cfg(not(windows))]
    {
        meta.is_symlink()
    }
}

#[derive(Clone, Copy, PartialEq)]
pub enum Recent {
    Downloads,
    Screenshots,
    Captured,
}

#[derive(Ord, PartialOrd, Eq, PartialEq)]
pub struct File {
    pub modified: std::time::SystemTime,
    pub path: PathBuf,
    pub bytes: u64,
}

pub fn newest(dir: &Path, kind: Recent) -> io::Result<Vec<File>> {
    use std::{cmp::Reverse, collections::BinaryHeap};
    let mut files = BinaryHeap::new();
    let limit = if kind == Recent::Downloads { 12 } else { 3 };
    for entry in fs::read_dir(dir)?.flatten() {
        let path = entry.path();
        let Some(name) = path.file_name().and_then(|s| s.to_str()) else {
            continue;
        };
        if name.starts_with('.') || name.eq_ignore_ascii_case("desktop.ini") {
            continue;
        }
        let ext = path
            .extension()
            .unwrap_or_default()
            .to_string_lossy()
            .to_ascii_lowercase();
        if kind == Recent::Downloads {
            if matches!(
                ext.as_str(),
                "tmp" | "crdownload" | "part" | "partial" | "download"
            ) {
                continue;
            }
        } else if !matches!(ext.as_str(), "png" | "jpg" | "jpeg")
            || kind == Recent::Captured && !name.starts_with("VelaDock-")
        {
            continue;
        }
        let Ok(info) = entry.metadata() else { continue };
        if !info.is_file() || linked(&info) {
            continue;
        }
        let Ok(modified) = info.modified() else {
            continue;
        };
        files.push(Reverse(File {
            modified,
            path,
            bytes: info.len(),
        }));
        if files.len() > limit {
            files.pop();
        }
    }
    Ok(files
        .into_sorted_vec()
        .into_iter()
        .map(|Reverse(f)| f)
        .collect())
}

fn size(path: &Path, cancel: &AtomicBool, depth: usize) -> io::Result<Item> {
    if cancel.load(Ordering::Relaxed) {
        return Err(io::ErrorKind::Interrupted.into());
    }
    let meta = path.symlink_metadata()?;
    if linked(&meta) || depth >= 64 {
        return Err(io::ErrorKind::Unsupported.into());
    }
    let mut item = Item {
        path: path.to_owned(),
        bytes: 0,
        folder: meta.is_dir(),
        incomplete: false,
    };
    if meta.is_file() {
        item.bytes = meta.len();
    }
    if meta.is_dir() {
        for entry in fs::read_dir(path)? {
            if cancel.load(Ordering::Relaxed) {
                return Err(io::ErrorKind::Interrupted.into());
            }
            // Windows returns the file length together with each directory entry.
            let child = entry.and_then(|e| {
                let m = e.metadata()?;
                if linked(&m) {
                    return Err(io::ErrorKind::Unsupported.into());
                }
                if m.is_file() {
                    return Ok((m.len(), false));
                }
                size(&e.path(), cancel, depth + 1).map(|dir| (dir.bytes, dir.incomplete))
            });
            match child {
                Ok((bytes, incomplete)) => {
                    item.bytes = item.bytes.saturating_add(bytes);
                    item.incomplete |= incomplete;
                }
                Err(_) => item.incomplete = true,
            }
        }
    }
    Ok(item)
}

pub struct Scan {
    cancel: Arc<AtomicBool>,
    rx: Receiver<io::Result<Item>>,
    pub largest: Vec<Item>,
    pub skipped: usize,
    pub count: usize,
    root: PathBuf,
    started: std::time::Instant,
    finished: Option<std::time::Instant>,
}
impl Scan {
    pub fn start(path: PathBuf) -> Self {
        let cancel = Arc::new(AtomicBool::new(false));
        let stop = cancel.clone();
        let root = path.clone();
        let (tx, rx) = mpsc::sync_channel(64);
        std::thread::spawn(move || {
            if !path
                .symlink_metadata()
                .is_ok_and(|m| m.is_dir() && !linked(&m))
            {
                let _ = tx.send(Err(io::ErrorKind::InvalidInput.into()));
                return;
            }
            let entries = match fs::read_dir(path) {
                Ok(entries) => entries,
                Err(e) => {
                    let _ = tx.send(Err(e));
                    return;
                }
            };
            for entry in entries {
                if stop.load(Ordering::Relaxed) {
                    break;
                }
                if tx
                    .send(entry.and_then(|e| size(&e.path(), &stop, 0)))
                    .is_err()
                {
                    break;
                }
            }
        });
        Self {
            cancel,
            rx,
            largest: Vec::new(),
            skipped: 0,
            count: 0,
            root,
            started: std::time::Instant::now(),
            finished: None,
        }
    }
    pub fn done(&self) -> bool {
        self.finished.is_some()
    }
    pub fn elapsed(&self) -> f32 {
        self.finished
            .unwrap_or_else(std::time::Instant::now)
            .duration_since(self.started)
            .as_secs_f32()
    }
    pub fn valid(&self, root: &Path) -> bool {
        self.root == root
            && self
                .finished
                .is_none_or(|time| time.elapsed().as_secs() < 300)
    }
    pub fn update(&mut self) {
        if self.done() {
            return;
        }
        for _ in 0..64 {
            match self.rx.try_recv() {
                Ok(Ok(item)) => {
                    self.count += 1;
                    let i = self.largest.partition_point(|old| old.bytes >= item.bytes);
                    if i < 20 {
                        self.largest.insert(i, item);
                        self.largest.truncate(20);
                    }
                }
                Ok(Err(_)) => self.skipped += 1,
                Err(mpsc::TryRecvError::Empty) => break,
                Err(mpsc::TryRecvError::Disconnected) => {
                    self.finished = Some(std::time::Instant::now());
                    break;
                }
            }
        }
    }
}
impl Drop for Scan {
    fn drop(&mut self) {
        self.cancel.store(true, Ordering::Relaxed);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn newest_files_are_bounded_and_skip_incomplete_downloads() {
        let dir = std::env::temp_dir().join(format!("vela-recent-{}", std::process::id()));
        fs::create_dir(&dir).unwrap();
        for n in 0..20 {
            let file = fs::File::create(dir.join(format!("VelaDock-{n}.png"))).unwrap();
            file.set_modified(
                std::time::SystemTime::UNIX_EPOCH + std::time::Duration::from_secs(1000 + n),
            )
            .unwrap();
        }
        for name in [
            "other.JPG",
            "desktop.ini",
            ".hidden",
            "still.PART",
            "one.crdownload",
        ] {
            fs::write(dir.join(name), [4; 3]).unwrap();
        }
        #[cfg(unix)]
        std::os::unix::fs::symlink(dir.join("other.JPG"), dir.join("link.png")).unwrap();
        let downloads = newest(&dir, Recent::Downloads).unwrap();
        assert_eq!(downloads.len(), 12);
        assert!(downloads[0].path.ends_with("other.JPG"));
        assert!(downloads[1].path.ends_with("VelaDock-19.png"));
        assert!(downloads[11].path.ends_with("VelaDock-9.png"));
        let shots = newest(&dir, Recent::Screenshots).unwrap();
        assert_eq!(shots.len(), 3);
        assert_eq!(shots[0].bytes, 3);
        assert!(
            newest(&dir, Recent::Captured).unwrap()[0]
                .path
                .ends_with("VelaDock-19.png")
        );
        fs::remove_dir_all(dir).unwrap();
    }
    #[test]
    fn folder_sizes_and_cancellation() {
        let dir = std::env::temp_dir().join(format!("velascan-{}", std::process::id()));
        fs::create_dir(&dir).unwrap();
        fs::create_dir(dir.join("sub")).unwrap();
        fs::write(dir.join("sub/file"), [1; 12]).unwrap();
        fs::write(dir.join("small"), [1; 4]).unwrap();
        #[cfg(unix)]
        std::os::unix::fs::symlink(&dir, dir.join("sub/loop")).unwrap();
        let cancel = AtomicBool::new(false);
        let total = size(&dir, &cancel, 0).unwrap();
        assert_eq!(total.bytes, 16);
        #[cfg(unix)]
        assert!(total.incomplete);
        cancel.store(true, Ordering::Relaxed);
        assert_eq!(
            size(&dir, &cancel, 0).unwrap_err().kind(),
            io::ErrorKind::Interrupted
        );
        let mut scan = Scan::start(dir.clone());
        for _ in 0..100 {
            scan.update();
            if scan.done() {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        assert!(scan.done());
        assert_eq!(scan.count, 2);
        assert!(scan.valid(&dir));
        assert!(!scan.valid(&dir.join("sub")));
        scan.finished = Some(std::time::Instant::now() - std::time::Duration::from_secs(301));
        assert!(!scan.valid(&dir));
        assert_eq!(scan.largest[0].bytes, 12);
        assert_eq!(scan.largest[1].bytes, 4);
        fs::remove_dir_all(dir).unwrap();
    }
}
