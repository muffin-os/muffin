use std::collections::VecDeque;
use std::fs::{self, DirEntry};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, Sender, TryRecvError, channel};
use std::thread;

#[derive(Debug)]
pub struct FileSearch {
    found_paths: Vec<String>,
    paths_from_thread: Option<Receiver<Vec<String>>>,
}

impl FileSearch {
    /// Starts a thread that reads `root` and the directories below it, without the directory `dev`
    /// in `root`. The directories near `root` come first. The thread ends when it has read all
    /// directories, or when it finds a file after the drop of this value.
    pub fn start(root: PathBuf) -> Self {
        let (sender, search) = Self::with_sender();
        thread::spawn(move || send_files_below(&root, &sender));
        search
    }

    /// Gives a search that finds the paths of the sender. It is complete when the sender
    /// drops.
    #[cfg(test)]
    pub(crate) fn waiting() -> (Sender<Vec<String>>, Self) {
        let (sender, paths) = channel();
        (sender, Self { paths })
    }

    pub fn found_paths(&self) -> &[String] {
        &self.found_paths
    }

    pub const fn is_complete(&self) -> bool {
        self.paths_from_thread.is_none()
    }

    pub fn receive_new_paths(&mut self) -> &[String] {
        let old_count = self.found_paths.len();
        while let Some(receiver) = &self.paths_from_thread {
            match receiver.try_recv() {
                Ok(paths) => self.found_paths.extend(paths),
                Err(TryRecvError::Empty) => break,
                Err(TryRecvError::Disconnected) => self.paths_from_thread = None,
            }
        }
        &self.found_paths[old_count..]
    }
}

fn send_files_below(root: &Path, sender: &Sender<Vec<String>>) {
    let devices = root.join("dev");
    let mut directories = VecDeque::from([root.to_owned()]);
    while let Some(directory) = directories.pop_front() {
        let mut files = Vec::new();
        for entry in sorted_entries(&directory) {
            // `DirEntry::file_type` does not follow a link. If we follow a link to a directory
            // above it, we read the same directories again and again.
            let Ok(file_type) = entry.file_type() else {
                continue;
            };
            let path = entry.path();
            if file_type.is_file() {
                files.push(path.to_string_lossy().into_owned());
            } else if file_type.is_dir() && path != devices {
                directories.push_back(path);
            }
        }
        if !files.is_empty() && sender.send(files).is_err() {
            return;
        }
    }
}

// The file system gives the entries in any order, but the user sees the order of the files in the
// results.
fn sorted_entries(directory: &Path) -> Vec<DirEntry> {
    let mut entries: Vec<_> = fs::read_dir(directory)
        .into_iter()
        .flatten()
        .flatten()
        .collect();
    entries.sort_by_cached_key(DirEntry::file_name);
    entries
}

#[cfg(test)]
pub(crate) mod tests {
    use std::time::{Duration, Instant};
    use std::{env, process};

    use super::*;

    pub(crate) struct TemporaryDirectory(PathBuf);

    impl TemporaryDirectory {
        pub(crate) fn new(name: &str) -> Self {
            let base = env::var_os("TEST_TMPDIR").map_or_else(env::temp_dir, PathBuf::from);
            let path = base.join(format!("launcher-{name}-{}", process::id()));
            fs::create_dir_all(&path).unwrap();
            Self(path)
        }

        pub(crate) fn path(&self) -> &Path {
            &self.0
        }

        pub(crate) fn write_file(&self, name: &str, text: &str) -> PathBuf {
            let path = self.0.join(name);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(&path, text).unwrap();
            path
        }
    }

    impl Drop for TemporaryDirectory {
        fn drop(&mut self) {
            // A panic during the panic of a failed test ends the process, and the other tests get
            // no result.
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn given_disk_when_searched_then_files_by_depth_and_name_without_the_devices() {
        let root = TemporaryDirectory::new("files");
        root.write_file("dev/disk", "");
        fs::create_dir_all(root.path().join("empty")).unwrap();
        let expected = [
            "b.txt",
            "z.txt",
            "etc/a.txt",
            "home/a.txt",
            "etc/dev/c.txt",
            "etc/services/a.yaml",
        ]
        .map(|name| root.path().join(name).display().to_string());
        for path in expected.iter().rev() {
            root.write_file(path, "");
        }

        let mut search = FileSearch::start(root.path().to_owned());
        let start = Instant::now();
        while !search.is_complete() {
            assert!(start.elapsed() < Duration::from_secs(10), "the search ends");
            search.receive_new_paths();
            thread::yield_now();
        }

        assert_eq!(search.found_paths(), expected);
    }
}
