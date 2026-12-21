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

struct Node {
    path: PathBuf,
    folder: bool,
    bytes: u64,
    id: u64,
}
type Visitor<'a> = dyn FnMut(io::Result<Node>) -> io::Result<()> + 'a;
#[cfg(windows)]
mod win_dir;
#[cfg(not(windows))]
use basic as entries;
#[cfg(windows)]
use win_dir::entries;

fn basic(path: &Path, visit: &mut Visitor<'_>) -> io::Result<()> {
    for entry in fs::read_dir(path)? {
        visit(entry.and_then(|e| {
            let m = e.metadata()?;
            if linked(&m) {
                return Err(io::ErrorKind::Unsupported.into());
            }
            #[cfg(unix)]
            let id = std::os::unix::fs::MetadataExt::ino(&m);
            #[cfg(not(unix))]
            let id = 0;
            Ok(Node {
                path: e.path(),
                folder: m.is_dir(),
                bytes: m.len(),
                id,
            })
        }))?;
    }
    Ok(())
}

fn size(
    node: Node,
    cancel: &AtomicBool,
    seen: &mut std::collections::HashSet<u64>,
    depth: usize,
) -> io::Result<Item> {
    if cancel.load(Ordering::Relaxed) {
        return Err(io::ErrorKind::Interrupted.into());
    }
    if depth >= 64 {
        return Err(io::ErrorKind::Unsupported.into());
    }
    let mut bytes = 0u64;
    let mut incomplete = false;
    if node.folder {
        entries(&node.path, &mut |entry| {
            match entry.and_then(|e| size(e, cancel, seen, depth + 1)) {
                Ok(child) => {
                    bytes = bytes.saturating_add(child.bytes);
                    incomplete |= child.incomplete;
                }
                Err(e) if e.kind() == io::ErrorKind::Interrupted => return Err(e),
                Err(_) => incomplete = true,
            }
            Ok(())
        })?;
    } else if node.id == 0 || seen.insert(node.id) {
        bytes = node.bytes;
    }
    Ok(Item {
        path: node.path,
        bytes,
        folder: node.folder,
        incomplete,
    })
}

pub struct Scan {
    cancel: Arc<AtomicBool>,
    rx: Receiver<io::Result<Item>>,
    pub largest: Vec<Item>,
    pub skipped: usize,
    pub count: usize,
    pub measured: u64,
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
            let mut seen = std::collections::HashSet::new();
            let result = entries(&path, &mut |entry| {
                if stop.load(Ordering::Relaxed) {
                    return Err(io::ErrorKind::Interrupted.into());
                }
                tx.send(entry.and_then(|e| size(e, &stop, &mut seen, 0)))
                    .map_err(|_| io::ErrorKind::Interrupted.into())
            });
            if let Err(e) = result {
                let _ = tx.send(Err(e));
            }
        });
        Self {
            cancel,
            rx,
            largest: Vec::new(),
            skipped: 0,
            count: 0,
            measured: 0,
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
                    self.measured = self.measured.saturating_add(item.bytes);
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
    #[cfg(windows)]
    #[test]
    fn skip_windows_compatibility_junction() {
        let Some(public) = std::env::var_os("PUBLIC") else {
            return;
        };
        let Some(users) = Path::new(&public).parent() else {
            return;
        };
        let path = users.join("All Users");
        // Windows creates this junction on standard installations.
        if path.symlink_metadata().is_ok_and(|m| linked(&m)) {
            assert!(entries(&path, &mut |_| panic!("followed a junction")).is_err());
        }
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
        fs::hard_link(dir.join("sub/file"), dir.join("sub/alias")).unwrap();
        let root = || Node {
            path: dir.clone(),
            folder: true,
            bytes: 0,
            id: 0,
        };
        let total = size(root(), &cancel, &mut Default::default(), 0).unwrap();
        assert_eq!(total.bytes, 16);
        #[cfg(unix)]
        assert!(total.incomplete);
        cancel.store(true, Ordering::Relaxed);
        assert_eq!(
            size(root(), &cancel, &mut Default::default(), 0)
                .unwrap_err()
                .kind(),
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
        assert_eq!(scan.measured, 16);
        assert!(scan.valid(&dir));
        assert!(!scan.valid(&dir.join("sub")));
        scan.finished = Some(std::time::Instant::now() - std::time::Duration::from_secs(301));
        assert!(!scan.valid(&dir));
        assert_eq!(scan.largest[0].bytes, 12);
        assert_eq!(scan.largest[1].bytes, 4);
        fs::remove_dir_all(dir).unwrap();
    }
}
