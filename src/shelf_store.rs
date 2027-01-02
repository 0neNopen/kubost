use crate::config::atomic_write;
use std::{
    collections::HashSet,
    fs, io,
    path::{Path, PathBuf},
};

pub const LIMIT: usize = 64;
#[derive(Clone, Debug)]
pub struct Entry {
    pub path: PathBuf,
    pub label: String,
    pub size: String,
}
#[derive(Default)]
pub struct Shelf {
    pub entries: Vec<Entry>,
    pub first: usize,
    pub armed_until: Option<u64>,
    selected: HashSet<PathBuf>,
}

pub fn size_label(n: u64) -> String {
    let mut size = n as f64;
    for unit in ["B", "KB", "MB", "GB", "TB"] {
        if size < 1024. || unit == "TB" {
            return if unit == "B" {
                format!("{n} B")
            } else {
                format!("{size:.1} {unit}")
            };
        }
        size /= 1024.;
    }
    unreachable!()
}
impl Shelf {
    // A selection belongs to this session only. Identity survives scrolling and reindexing.
    pub fn selection_count(&self) -> usize {
        self.selected.len()
    }
    pub fn all_selected(&self) -> bool {
        !self.entries.is_empty() && self.selected.len() == self.entries.len()
    }
    pub fn selected(&self, index: usize) -> bool {
        self.entries
            .get(index)
            .is_some_and(|e| self.selected.contains(&e.path))
    }
    pub fn select_all(&mut self) {
        self.armed_until = None;
        self.selected = self.entries.iter().map(|e| e.path.clone()).collect();
    }
    pub fn deselect_all(&mut self) {
        self.armed_until = None;
        self.selected.clear();
    }
    pub fn toggle_select_all(&mut self) {
        if self.all_selected() {
            self.deselect_all()
        } else {
            self.select_all()
        }
    }
    pub fn toggle_select(&mut self, index: usize) {
        if let Some(entry) = self.entries.get(index) {
            self.armed_until = None;
            if !self.selected.remove(&entry.path) {
                self.selected.insert(entry.path.clone());
            }
        }
    }
    /// Preserve visual order in the native file list, including off-screen cards.
    pub fn selected_paths(&self) -> Vec<PathBuf> {
        self.entries
            .iter()
            .filter(|entry| self.selected.contains(&entry.path))
            .map(|e| e.path.clone())
            .collect()
    }
    pub fn drag_paths(&self, index: usize) -> Vec<PathBuf> {
        if self.selected(index) {
            self.selected_paths()
        } else {
            self.entries
                .get(index)
                .map(|e| vec![e.path.clone()])
                .unwrap_or_default()
        }
    }
    pub fn remove_selected(&mut self) {
        self.entries
            .retain(|entry| !self.selected.contains(&entry.path));
        self.deselect_all();
        self.scroll(0);
    }
    /// Confirm the current set only. Any membership change disarms this action.
    pub fn remove_or_clear(&mut self, now: u64) -> bool {
        if self.selected.is_empty() {
            return self.clear(now);
        }
        if !self.confirm(self.selected.len(), now) {
            return false;
        }
        self.remove_selected();
        true
    }
    fn confirm(&mut self, count: usize, now: u64) -> bool {
        if count > 1 && !self.armed_until.is_some_and(|end| now < end) {
            self.armed_until = Some(now + 3000);
            return false;
        }
        true
    }
    /// Disabling disk storage forgets the saved list, never the live references.
    pub fn restore(dir: &Path, persist: bool) -> io::Result<Self> {
        if persist {
            Ok(Self::load(dir))
        } else {
            let shelf = Self::default();
            shelf.sync_storage(dir, false)?;
            Ok(shelf)
        }
    }
    pub fn sync_storage(&self, dir: &Path, persist: bool) -> io::Result<()> {
        if persist {
            self.save(dir)
        } else {
            match fs::remove_file(dir.join("shelf.json")) {
                Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
                result => result,
            }
        }
    }
    pub fn load(dir: &Path) -> Self {
        let mut shelf = Self::default();
        let file = dir.join("shelf.json");
        if let Ok(bytes) = fs::read(file) {
            if let Ok(paths) = serde_json::from_slice::<Vec<PathBuf>>(&bytes) {
                let len = paths.len();
                shelf.add(paths);
                if len != shelf.entries.len() {
                    let _ = shelf.save(dir);
                }
            }
        }
        shelf
    }
    pub fn save(&self, dir: &Path) -> io::Result<()> {
        let paths: Vec<_> = self.entries.iter().map(|e| &e.path).collect();
        atomic_write(&dir.join("shelf.json"), &serde_json::to_vec_pretty(&paths)?)
    }
    pub fn add(&mut self, paths: Vec<PathBuf>) {
        self.armed_until = None;
        for path in paths {
            if self.entries.len() >= LIMIT {
                break;
            }
            if !path.is_absolute()
                || path.to_str().is_none()
                || self.entries.iter().any(|e| {
                    e.path == path || e.path.as_os_str().eq_ignore_ascii_case(path.as_os_str())
                })
            {
                continue;
            }
            let Some(name) = path.file_name() else {
                continue;
            };
            let Ok(meta) = fs::metadata(&path) else {
                continue;
            };
            let size = if meta.is_dir() {
                "Folder".into()
            } else {
                size_label(meta.len())
            };
            self.entries.push(Entry {
                label: name.to_string_lossy().into_owned(),
                path,
                size,
            });
        }
    }
    pub fn prune(&mut self) -> bool {
        let before = self.entries.len();
        self.entries
            .retain(|e| !matches!(e.path.try_exists(), Ok(false)));
        self.scroll(0);
        let changed = before != self.entries.len();
        if changed {
            self.armed_until = None;
            self.selected
                .retain(|path| self.entries.iter().any(|e| &e.path == path));
        }
        changed
    }
    pub fn scroll(&mut self, delta: isize) {
        self.first = self
            .first
            .saturating_add_signed(delta)
            .min(self.entries.len().saturating_sub(4));
    }
    pub fn remove(&mut self, i: usize) {
        if i < self.entries.len() {
            let removed = self.entries.remove(i);
            self.selected.remove(&removed.path);
        }
        self.scroll(0);
        self.armed_until = None
    }
    pub fn clear(&mut self, now: u64) -> bool {
        if !self.confirm(self.entries.len(), now) {
            return false;
        }
        *self = Self::default();
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn paths_only_pruned_across_restarts() {
        let d = tempfile::tempdir().unwrap();
        let dir = d.path();
        let a = dir.join("résumé.pdf");
        let b = dir.join("音.wav");
        for f in [&a, &b] {
            fs::write(f, "payload").unwrap()
        }
        let mut s = Shelf::default();
        s.add(vec![a.clone(), b.clone(), a.clone()]);
        assert_eq!(s.entries.len(), 2);
        s.save(dir).unwrap();
        assert!(!fs::read_to_string(dir.join("shelf.json"))
            .unwrap()
            .contains("payload"));
        fs::remove_file(b).unwrap();
        let mut s = Shelf::load(dir);
        assert_eq!(s.entries.len(), 1);
        assert!(s.clear(0));
        s.save(dir).unwrap();
        assert_eq!(fs::read_to_string(a).unwrap(), "payload");
        assert!(Shelf::load(dir).entries.is_empty());
    }
    #[test]
    fn step_by_page_clamps_both_ends() {
        let mut s = Shelf::default();
        for i in 0..6 {
            s.entries.push(Entry {
                path: format!("item{i}").into(),
                label: String::new(),
                size: String::new(),
            });
        }
        for (delta, first) in [(4, 2), (4, 2), (-4, 0), (-4, 0)] {
            s.scroll(delta);
            assert_eq!(s.first, first)
        }
    }
    #[test]
    fn bounded_scroll_and_timed_confirmation() {
        let d = tempfile::tempdir().unwrap();
        let mut s = Shelf::default();
        s.add(
            (0..80)
                .map(|i| {
                    let p = d.path().join(i.to_string());
                    fs::write(&p, "").unwrap();
                    p
                })
                .collect(),
        );
        assert_eq!(s.entries.len(), LIMIT);
        s.scroll(isize::MAX);
        assert_eq!(s.first, LIMIT - 4);
        s.remove(usize::MAX);
        s.remove(0);
        assert_eq!(s.first, LIMIT - 5);
        assert!(!s.clear(10));
        assert!(!s.clear(3011));
        assert!(s.clear(3200));
        assert_eq!(s.first, 0);
        assert_eq!(size_label(1887437), "1.8 MB");
    }
    #[test]
    fn selection_has_stable_paths_and_batch_drag_in_shelf_order() {
        let dir = tempfile::tempdir().unwrap();
        let paths: Vec<_> = (0..7)
            .map(|i| {
                let p = dir.path().join(format!("{i}.txt"));
                fs::write(&p, b"test").unwrap();
                p
            })
            .collect();
        let mut s = Shelf::default();
        s.add(paths.clone());
        s.toggle_select(5);
        s.toggle_select(1);
        s.toggle_select(999);
        assert_eq!(s.drag_paths(1), vec![paths[1].clone(), paths[5].clone()]);
        assert_eq!(s.drag_paths(2), vec![paths[2].clone()]);
        assert!(s.drag_paths(99).is_empty());
        s.scroll(3);
        s.remove(0);
        assert!(s.selected(0) && s.selected(4));
        s.toggle_select_all();
        assert!(s.all_selected());
        assert_eq!(s.drag_paths(3), paths[1..]);
        s.save(dir.path()).unwrap();
        assert_eq!(Shelf::load(dir.path()).selection_count(), 0);
        s.toggle_select_all();
        assert!(s.selected_paths().is_empty());
        s.select_all();
        fs::remove_file(&paths[4]).unwrap();
        assert!(s.prune());
        assert_eq!(s.selection_count(), 5);
        assert!(!s.selected_paths().contains(&paths[4]));
        s.remove(1);
        assert_eq!(s.selection_count(), 4);
        assert!(!s.clear(10));
        assert!(s.clear(11));
        assert_eq!(s.selection_count(), 0);
    }
    #[test]
    fn batch_confirmation_expires_and_cannot_transfer_to_another_set() {
        let d = tempfile::tempdir().unwrap();
        let paths = ["one", "two", "three"].map(|n| {
            let p = d.path().join(n);
            fs::write(&p, "safe").unwrap();
            p
        });
        let mut s = Shelf::default();
        s.add(paths.to_vec());
        s.select_all();
        assert!(!s.remove_or_clear(0));
        s.toggle_select(0);
        assert!(!s.remove_or_clear(100));
        assert!(!s.remove_or_clear(3100));
        assert!(s.remove_or_clear(3150));
        assert_eq!(s.entries.len(), 1);
        assert_eq!(s.entries[0].path, paths[0]);
        assert_eq!(s.selection_count(), 0);
        s.toggle_select(0);
        assert!(s.remove_or_clear(3200));
        assert!(s.entries.is_empty());
        assert!(paths.iter().all(|p| p.exists()));
    }
    #[test]
    fn session_only_mode_purges_old_storage_and_retains_live_paths() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let file = root.join("payload.txt");
        fs::write(&file, "content").unwrap();
        let mut shelf = Shelf::default();
        shelf.add(vec![file.clone()]);
        shelf.select_all();
        shelf.sync_storage(root, true).unwrap();
        assert_eq!(Shelf::restore(root, true).unwrap().entries.len(), 1);
        shelf.sync_storage(root, false).unwrap();
        assert_eq!(shelf.selection_count(), 1);
        assert!(!root.join("shelf.json").exists());
        assert!(Shelf::restore(root, false).unwrap().entries.is_empty());
        shelf.sync_storage(root, true).unwrap();
        assert_eq!(Shelf::restore(root, true).unwrap().entries.len(), 1);
        assert!(Shelf::restore(root, false).unwrap().entries.is_empty());
        assert!(!root.join("shelf.json").exists());
        assert_eq!(fs::read_to_string(file).unwrap(), "content");
    }
    #[test]
    fn bad_json_preserved() {
        let d = tempfile::tempdir().unwrap();
        let f = d.path().join("shelf.json");
        fs::write(&f, "?").unwrap();
        assert!(Shelf::load(d.path()).entries.is_empty());
        assert_eq!(fs::read(f).unwrap(), b"?");
    }
}
