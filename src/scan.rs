use crate::drives::cluster_size;
use std::collections::{HashMap, VecDeque};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::thread;
use std::time::Instant;
use windows::core::PCWSTR;
use windows::Win32::Foundation::ERROR_NO_MORE_FILES;
use windows::Win32::Storage::FileSystem::{
    FindClose, FindExInfoBasic, FindExSearchNameMatch, FindFirstFileExW, FindNextFileW,
    FIND_FIRST_EX_LARGE_FETCH, WIN32_FIND_DATAW,
};

const ATTR_DIRECTORY: u32 = 0x10;
const ATTR_HIDDEN: u32 = 0x2;
const ATTR_SYSTEM: u32 = 0x4;
const ATTR_REPARSE: u32 = 0x400;

#[derive(Clone, Copy)]
pub struct ScanOptions {
    pub workers: u32,
    pub skip_hidden: bool,
    pub skip_system: bool,
}

impl Default for ScanOptions {
    fn default() -> Self {
        Self {
            workers: 0,
            skip_hidden: false,
            skip_system: false,
        }
    }
}

#[derive(Clone)]
pub struct Node {
    pub name: String,
    pub parent: u32,
    pub children: Vec<u32>,
    pub size: u64,
    pub files: u32,
    pub dirs: u32,
    pub is_dir: bool,
}

#[derive(Clone)]
pub struct TypeStat {
    pub ext: String,
    pub size: u64,
    pub count: u64,
}

#[derive(Clone)]
pub struct Tree {
    pub root_path: String,
    pub nodes: Vec<Node>,
    pub types: Vec<TypeStat>,
}

impl Tree {
    pub fn new(root_path: String) -> Self {
        let name = display_name(&root_path);
        Self {
            root_path,
            nodes: vec![Node {
                name,
                parent: u32::MAX,
                children: Vec::new(),
                size: 0,
                files: 0,
                dirs: 0,
                is_dir: true,
            }],
            types: Vec::new(),
        }
    }

    pub fn node(&self, id: u32) -> &Node {
        &self.nodes[id as usize]
    }

    pub fn path_of(&self, id: u32) -> String {
        if id == 0 {
            return self.root_path.clone();
        }
        let mut parts = Vec::new();
        let mut cur = id;
        while cur != 0 && cur != u32::MAX {
            parts.push(self.nodes[cur as usize].name.clone());
            cur = self.nodes[cur as usize].parent;
        }
        parts.reverse();
        join_path(&self.root_path, &parts)
    }

    pub fn find_path(&self, path: &str) -> Option<u32> {
        let want = normalize_key(path);
        let root = normalize_key(&self.root_path);
        if want == root {
            return Some(0);
        }
        let prefix = if root.ends_with('\\') {
            root.clone()
        } else {
            format!("{root}\\")
        };
        if !want.starts_with(&prefix) {
            return None;
        }
        let mut current = 0u32;
        for part in want[prefix.len()..].split('\\').filter(|p| !p.is_empty()) {
            let next = self.nodes[current as usize].children.iter().copied().find(|&id| {
                self.nodes[id as usize].is_dir
                    && self.nodes[id as usize].name.eq_ignore_ascii_case(part)
            })?;
            current = next;
        }
        Some(current)
    }

    pub fn children_sorted(&self, id: u32) -> Vec<u32> {
        let mut ids = self.nodes[id as usize].children.clone();
        ids.sort_by(|&a, &b| {
            let na = &self.nodes[a as usize];
            let nb = &self.nodes[b as usize];
            nb.size
                .cmp(&na.size)
                .then_with(|| na.name.to_lowercase().cmp(&nb.name.to_lowercase()))
        });
        ids
    }

    fn ensure_dir(&mut self, map: &mut HashMap<String, u32>, path: &str) -> u32 {
        let key = normalize_key(path);
        if let Some(&id) = map.get(&key) {
            return id;
        }
        if key == normalize_key(&self.root_path) {
            map.insert(key, 0);
            return 0;
        }
        let parent_path = parent_path(path);
        let parent = self.ensure_dir(map, &parent_path);
        let name = file_name(path);
        let id = self.nodes.len() as u32;
        self.nodes.push(Node {
            name,
            parent,
            children: Vec::new(),
            size: 0,
            files: 0,
            dirs: 0,
            is_dir: true,
        });
        self.nodes[parent as usize].children.push(id);
        self.bubble(parent, 0, 0, 1);
        map.insert(key, id);
        id
    }

    fn add_file(&mut self, parent: u32, name: String, size: u64) {
        let id = self.nodes.len() as u32;
        self.nodes.push(Node {
            name,
            parent,
            children: Vec::new(),
            size,
            files: 1,
            dirs: 0,
            is_dir: false,
        });
        self.nodes[parent as usize].children.push(id);
        self.bubble(parent, size, 1, 0);
    }

    fn bubble(&mut self, mut id: u32, size: u64, files: u32, dirs: u32) {
        loop {
            let node = &mut self.nodes[id as usize];
            node.size = node.size.saturating_add(size);
            node.files = node.files.saturating_add(files);
            node.dirs = node.dirs.saturating_add(dirs);
            if node.parent == u32::MAX {
                break;
            }
            id = node.parent;
        }
    }
}

pub struct Progress {
    pub files: AtomicU64,
    pub dirs: AtomicU64,
    pub bytes: AtomicU64,
    pub errors: AtomicU64,
    pub skipped: AtomicU64,
    pub current: Mutex<String>,
    pub cancel: AtomicBool,
    pub done: AtomicBool,
    pub started: Instant,
}

impl Progress {
    fn new() -> Self {
        Self {
            files: AtomicU64::new(0),
            dirs: AtomicU64::new(0),
            bytes: AtomicU64::new(0),
            errors: AtomicU64::new(0),
            skipped: AtomicU64::new(0),
            current: Mutex::new(String::new()),
            cancel: AtomicBool::new(false),
            done: AtomicBool::new(false),
            started: Instant::now(),
        }
    }
}

pub struct ScanHandle {
    pub progress: Arc<Progress>,
    pub tree: Arc<Mutex<Tree>>,
}

pub fn start_scan(root: String) -> ScanHandle {
    start_scan_with(root, ScanOptions::default())
}

pub fn start_scan_with(root: String, options: ScanOptions) -> ScanHandle {
    let progress = Arc::new(Progress::new());
    let tree = Arc::new(Mutex::new(Tree::new(root.clone())));
    let handle = ScanHandle {
        progress: progress.clone(),
        tree: tree.clone(),
    };

    thread::Builder::new()
        .name("scan".into())
        .spawn(move || run_scan(root, progress, tree, options))
        .expect("scan thread");

    handle
}

fn run_scan(root: String, progress: Arc<Progress>, tree: Arc<Mutex<Tree>>, options: ScanOptions) {
    let cluster = cluster_size(&drive_root(&root));
    let workers = if options.workers == 0 {
        thread::available_parallelism()
            .map(|n| n.get())
            .unwrap_or(4)
            .clamp(2, 12)
    } else {
        options.workers.clamp(1, 16) as usize
    };

    let (tx, rx) = std::sync::mpsc::sync_channel::<DirListing>(workers * 4);
    let aggregator = {
        let progress = progress.clone();
        let tree = tree.clone();
        thread::Builder::new()
            .name("scan-agg".into())
            .spawn(move || aggregate(rx, tree, progress))
            .expect("agg thread")
    };

    let queue = Arc::new(WorkQueue::new());
    queue.push(root.clone());

    let mut joins = Vec::new();
    for i in 0..workers {
        let queue = queue.clone();
        let progress = progress.clone();
        let tx = tx.clone();
        joins.push(
            thread::Builder::new()
                .name(format!("scan-{i}"))
                .spawn(move || worker(queue, progress, tx, cluster, options))
                .expect("worker"),
        );
    }
    drop(tx);

    for join in joins {
        let _ = join.join();
    }
    let _ = aggregator.join();

    if let Ok(mut tree) = tree.lock() {
        tree.types.sort_by(|a, b| b.size.cmp(&a.size));
        if tree.types.len() > 24 {
            let rest = tree.types.split_off(24);
            let size = rest.iter().map(|t| t.size).sum();
            let count = rest.iter().map(|t| t.count).sum();
            tree.types.push(TypeStat {
                ext: "otros".into(),
                size,
                count,
            });
        }
    }

    progress.done.store(true, Ordering::Release);
}

struct DirListing {
    path: String,
    files: Vec<(String, u64, String)>,
    dirs: Vec<String>,
}

fn aggregate(
    rx: std::sync::mpsc::Receiver<DirListing>,
    tree: Arc<Mutex<Tree>>,
    progress: Arc<Progress>,
) {
    let mut map = HashMap::new();
    let mut types: HashMap<String, (u64, u64)> = HashMap::new();
    let mut since_publish = 0u32;
    {
        let guard = tree.lock().unwrap();
        map.insert(normalize_key(&guard.root_path), 0);
    }

    while let Ok(listing) = rx.recv() {
        if progress.cancel.load(Ordering::Relaxed) {
            continue;
        }
        let mut guard = tree.lock().unwrap();
        let parent = guard.ensure_dir(&mut map, &listing.path);
        for dir in listing.dirs {
            let child_path = join_one(&listing.path, &dir);
            let _ = guard.ensure_dir(&mut map, &child_path);
        }
        for (name, size, ext) in listing.files {
            guard.add_file(parent, name, size);
            let entry = types.entry(ext).or_insert((0, 0));
            entry.0 += size;
            entry.1 += 1;
        }
        since_publish += 1;
        if since_publish >= 48 {
            publish_types(&mut guard, &types);
            since_publish = 0;
        }
    }

    if let Ok(mut guard) = tree.lock() {
        publish_types(&mut guard, &types);
    }
}

fn publish_types(tree: &mut Tree, types: &HashMap<String, (u64, u64)>) {
    tree.types = types
        .iter()
        .map(|(ext, (size, count))| TypeStat {
            ext: ext.clone(),
            size: *size,
            count: *count,
        })
        .collect();
    tree.types.sort_by(|a, b| b.size.cmp(&a.size));
    if tree.types.len() > 24 {
        tree.types.truncate(24);
    }
}

struct WorkQueue {
    inner: Mutex<QueueInner>,
    cv: Condvar,
}

struct QueueInner {
    jobs: VecDeque<String>,
    pending: usize,
    closed: bool,
}

impl WorkQueue {
    fn new() -> Self {
        Self {
            inner: Mutex::new(QueueInner {
                jobs: VecDeque::new(),
                pending: 0,
                closed: false,
            }),
            cv: Condvar::new(),
        }
    }

    fn push(&self, path: String) {
        let mut inner = self.inner.lock().unwrap();
        inner.jobs.push_back(path);
        inner.pending += 1;
        self.cv.notify_one();
    }

    fn pop(&self, cancel: &AtomicBool) -> Option<String> {
        let mut inner = self.inner.lock().unwrap();
        loop {
            if cancel.load(Ordering::Relaxed) {
                inner.closed = true;
                inner.jobs.clear();
                self.cv.notify_all();
                return None;
            }
            if let Some(job) = inner.jobs.pop_front() {
                return Some(job);
            }
            if inner.closed || inner.pending == 0 {
                inner.closed = true;
                self.cv.notify_all();
                return None;
            }
            inner = self.cv.wait(inner).unwrap();
        }
    }

    fn finish_one(&self) {
        let mut inner = self.inner.lock().unwrap();
        inner.pending = inner.pending.saturating_sub(1);
        if inner.pending == 0 {
            inner.closed = true;
            self.cv.notify_all();
        }
    }
}

fn worker(
    queue: Arc<WorkQueue>,
    progress: Arc<Progress>,
    tx: std::sync::mpsc::SyncSender<DirListing>,
    cluster: u64,
    options: ScanOptions,
) {
    while let Some(path) = queue.pop(&progress.cancel) {
        if let Ok(mut cur) = progress.current.lock() {
            *cur = path.clone();
        }
        match list_dir(&path, cluster, options) {
            Ok((files, dirs, skipped)) => {
                progress.dirs.fetch_add(1, Ordering::Relaxed);
                progress
                    .files
                    .fetch_add(files.len() as u64, Ordering::Relaxed);
                progress.skipped.fetch_add(skipped, Ordering::Relaxed);
                let bytes: u64 = files.iter().map(|f| f.1).sum();
                progress.bytes.fetch_add(bytes, Ordering::Relaxed);
                for dir in &dirs {
                    queue.push(join_one(&path, dir));
                }
                let _ = tx.send(DirListing { path, files, dirs });
            }
            Err(_) => {
                progress.errors.fetch_add(1, Ordering::Relaxed);
                progress.dirs.fetch_add(1, Ordering::Relaxed);
                let _ = tx.send(DirListing {
                    path,
                    files: Vec::new(),
                    dirs: Vec::new(),
                });
            }
        }
        queue.finish_one();
    }
}

fn list_dir(
    path: &str,
    cluster: u64,
    options: ScanOptions,
) -> Result<(Vec<(String, u64, String)>, Vec<String>, u64), ()> {
    let pattern = search_pattern(path);
    let mut data = WIN32_FIND_DATAW::default();
    let handle = unsafe {
        FindFirstFileExW(
            PCWSTR(pattern.as_ptr()),
            FindExInfoBasic,
            &mut data as *mut _ as *mut _,
            FindExSearchNameMatch,
            None,
            FIND_FIRST_EX_LARGE_FETCH,
        )
    };
    let handle = match handle {
        Ok(h) => h,
        Err(_) => return Err(()),
    };

    let mut files = Vec::new();
    let mut dirs = Vec::new();
    let mut skipped = 0u64;

    loop {
        let name_len = data
            .cFileName
            .iter()
            .position(|&c| c == 0)
            .unwrap_or(data.cFileName.len());
        let name_wide = &data.cFileName[..name_len];
        if !is_dot(name_wide) {
            let name = String::from_utf16_lossy(name_wide);
            let attrs = data.dwFileAttributes;
            let is_dir = attrs & ATTR_DIRECTORY != 0;
            let is_reparse = attrs & ATTR_REPARSE != 0;
            let hidden = attrs & ATTR_HIDDEN != 0;
            let system = attrs & ATTR_SYSTEM != 0;
            if is_reparse || (options.skip_hidden && hidden) || (options.skip_system && system) {
                skipped += 1;
            } else if is_dir {
                dirs.push(name);
            } else {
                let logical = ((data.nFileSizeHigh as u64) << 32) | data.nFileSizeLow as u64;
                let size = allocated(logical, cluster);
                let ext = extension_of(&name);
                files.push((name, size, ext));
            }
        }
        let next = unsafe { FindNextFileW(handle, &mut data) };
        if next.is_err() {
            let code = unsafe { windows::Win32::Foundation::GetLastError() };
            let _ = unsafe { FindClose(handle) };
            if code != ERROR_NO_MORE_FILES {
                return Err(());
            }
            return Ok((files, dirs, skipped));
        }
    }
}

fn allocated(logical: u64, cluster: u64) -> u64 {
    if logical == 0 || cluster == 0 {
        0
    } else {
        logical.div_ceil(cluster) * cluster
    }
}

fn search_pattern(path: &str) -> Vec<u16> {
    let mut wide: Vec<u16> = path.encode_utf16().collect();
    if wide.len() >= 248 && !path.starts_with(r"\\?\") {
        let mut prefixed: Vec<u16> = r"\\?\".encode_utf16().collect();
        prefixed.extend_from_slice(&wide);
        wide = prefixed;
    }
    if wide.last() != Some(&(b'\\' as u16)) {
        wide.push(b'\\' as u16);
    }
    wide.push(b'*' as u16);
    wide.push(0);
    wide
}

fn is_dot(name: &[u16]) -> bool {
    name == [b'.' as u16] || name == [b'.' as u16, b'.' as u16]
}

fn extension_of(name: &str) -> String {
    match name.rsplit_once('.') {
        Some((stem, ext)) if !stem.is_empty() && !ext.is_empty() && ext.len() <= 12 => {
            ext.to_ascii_lowercase()
        }
        _ => "(sin extensión)".into(),
    }
}

fn display_name(path: &str) -> String {
    let trimmed = path.trim_end_matches(['\\', '/']);
    if trimmed.len() == 2 && trimmed.as_bytes()[1] == b':' {
        format!("{trimmed}\\")
    } else {
        file_name(trimmed)
    }
}

fn file_name(path: &str) -> String {
    let trimmed = path.trim_end_matches(['\\', '/']);
    trimmed
        .rsplit(['\\', '/'])
        .next()
        .unwrap_or(trimmed)
        .to_string()
}

fn parent_path(path: &str) -> String {
    let trimmed = path.trim_end_matches(['\\', '/']);
    if trimmed.len() == 2 && trimmed.as_bytes().get(1) == Some(&b':') {
        return format!("{trimmed}\\");
    }
    match trimmed.rfind(['\\', '/']) {
        Some(2) if trimmed.as_bytes().get(1) == Some(&b':') => trimmed[..3].to_string(),
        Some(i) => trimmed[..i].to_string(),
        None => trimmed.to_string(),
    }
}

fn join_one(base: &str, name: &str) -> String {
    if base.ends_with('\\') || base.ends_with('/') {
        format!("{base}{name}")
    } else {
        format!("{base}\\{name}")
    }
}

fn join_path(root: &str, parts: &[String]) -> String {
    let mut path = root.trim_end_matches(['\\', '/']).to_string();
    if path.len() == 2 && path.as_bytes()[1] == b':' {
        path.push('\\');
    }
    for part in parts {
        if !path.ends_with('\\') {
            path.push('\\');
        }
        path.push_str(part);
    }
    path
}

fn normalize_key(path: &str) -> String {
    let mut s = path.replace('/', "\\");
    while s.ends_with('\\') && s.len() > 3 {
        s.pop();
    }
    s.to_lowercase()
}

fn drive_root(path: &str) -> String {
    if path.len() >= 2 && path.as_bytes()[1] == b':' {
        format!("{}:\\", path.chars().next().unwrap())
    } else {
        path.to_string()
    }
}

pub fn largest_files(tree: &Tree, root: u32, limit: usize) -> Vec<u32> {
    let mut heap: Vec<(u64, u32)> = Vec::new();
    let mut stack = vec![root];
    while let Some(id) = stack.pop() {
        let node = tree.node(id);
        if node.is_dir {
            stack.extend(node.children.iter().copied());
        } else if heap.len() < limit {
            heap.push((node.size, id));
            if heap.len() == limit {
                heap.sort_by(|a, b| a.0.cmp(&b.0));
            }
        } else if node.size > heap[0].0 {
            heap[0] = (node.size, id);
            heap.sort_by(|a, b| a.0.cmp(&b.0));
        }
    }
    heap.sort_by(|a, b| b.0.cmp(&a.0));
    heap.into_iter().map(|(_, id)| id).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parent_of_drive_child() {
        assert_eq!(parent_path(r"C:\Users"), r"C:\");
        assert_eq!(parent_path(r"C:\Users\danif"), r"C:\Users");
    }

    #[test]
    fn allocated_rounds_up() {
        assert_eq!(allocated(1, 4096), 4096);
        assert_eq!(allocated(4096, 4096), 4096);
        assert_eq!(allocated(4097, 4096), 8192);
        assert_eq!(allocated(0, 4096), 0);
    }
}
