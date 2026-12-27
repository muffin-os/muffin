use std::path::{Path, PathBuf};
use std::{fmt, io, vec};

/// One entry of a directory.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    pub name: String,
    pub is_dir: bool,
}

impl Entry {
    #[must_use]
    pub fn name_with_directory_slash(&self) -> String {
        let suffix = if self.is_dir { "/" } else { "" };
        format!("{}{suffix}", self.name)
    }
}

/// Each call of `next` calls `list_dir` at most one time, so the caller can stop between
/// two lines of a large tree. A directory that `list_dir` cannot read has its error as its
/// only child.
pub struct TreeLines<L> {
    list_dir: L,
    next_step: Option<Step>,
    listed_dir_stack: Vec<ListedDir>,
    counts: Counts,
}

enum Step {
    ShowRoot(PathBuf),
    ListDir(Branch),
    ShowEntryOrCounts,
}

struct Branch {
    dir: PathBuf,
    indent: String,
}

struct ListedDir {
    branch: Branch,
    remaining_entries: vec::IntoIter<Entry>,
}

impl ListedDir {
    fn next_entry_line_and_child_branch(&mut self) -> Option<(String, Option<Branch>)> {
        let entry = self.remaining_entries.next()?;
        let (stem, child_indent) = if self.remaining_entries.as_slice().is_empty() {
            ("`-- ", "    ")
        } else {
            ("|-- ", "|   ")
        };
        let Branch { dir, indent } = &self.branch;
        let line = format!("{indent}{stem}{}", entry.name);
        let child = entry.is_dir.then(|| Branch {
            dir: dir.join(&entry.name),
            indent: format!("{indent}{child_indent}"),
        });
        Some((line, child))
    }
}

#[derive(Default)]
struct Counts {
    dirs: usize,
    files: usize,
}

impl fmt::Display for Counts {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} directories, {} files", self.dirs, self.files)
    }
}

impl<L: FnMut(&Path) -> io::Result<Vec<Entry>>> TreeLines<L> {
    pub fn new(root: PathBuf, list_dir: L) -> Self {
        Self {
            list_dir,
            next_step: Some(Step::ShowRoot(root)),
            listed_dir_stack: Vec::new(),
            counts: Counts::default(),
        }
    }

    fn entry_or_counts_line(&mut self) -> String {
        while let Some(listed_dir) = self.listed_dir_stack.last_mut() {
            let Some((line, child)) = listed_dir.next_entry_line_and_child_branch() else {
                self.listed_dir_stack.pop();
                continue;
            };
            self.next_step = Some(match child {
                Some(branch) => {
                    self.counts.dirs += 1;
                    Step::ListDir(branch)
                }
                None => {
                    self.counts.files += 1;
                    Step::ShowEntryOrCounts
                }
            });
            return line;
        }
        self.counts.to_string()
    }
}

impl<L: FnMut(&Path) -> io::Result<Vec<Entry>>> Iterator for TreeLines<L> {
    type Item = String;

    fn next(&mut self) -> Option<String> {
        match self.next_step.take()? {
            Step::ShowRoot(dir) => {
                let line = dir.display().to_string();
                self.next_step = Some(Step::ListDir(Branch {
                    dir,
                    indent: String::new(),
                }));
                Some(line)
            }
            Step::ListDir(branch) => match (self.list_dir)(&branch.dir) {
                Ok(entries) => {
                    self.listed_dir_stack.push(ListedDir {
                        branch,
                        remaining_entries: entries.into_iter(),
                    });
                    Some(self.entry_or_counts_line())
                }
                Err(error) => {
                    self.next_step = Some(Step::ShowEntryOrCounts);
                    Some(format!("{}`-- [{error}]", branch.indent))
                }
            },
            Step::ShowEntryOrCounts => Some(self.entry_or_counts_line()),
        }
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use super::*;

    fn entry(name: &str, is_dir: bool) -> Entry {
        Entry {
            name: name.to_owned(),
            is_dir,
        }
    }

    #[test]
    fn given_nested_dirs_when_tree_then_draws_branches_and_counts() {
        let dirs = BTreeMap::from([
            (
                "/",
                vec![entry("bin", true), entry("etc", true), entry("x", false)],
            ),
            ("/bin", vec![entry("sh", false)]),
            ("/etc", vec![entry("a", false), entry("b", false)]),
        ]);
        let list = |dir: &Path| Ok(dirs[dir.to_str().unwrap()].clone());

        let lines: Vec<String> = TreeLines::new("/".into(), list).collect();

        assert_eq!(
            lines,
            [
                "/",
                "|-- bin",
                "|   `-- sh",
                "|-- etc",
                "|   |-- a",
                "|   `-- b",
                "`-- x",
                "2 directories, 4 files",
            ]
        );
    }

    #[test]
    fn given_unreadable_dir_when_tree_then_shows_error_as_child() {
        let list = |dir: &Path| {
            if dir == Path::new("/") {
                Ok(vec![entry("locked", true)])
            } else {
                Err(io::Error::other("denied"))
            }
        };

        let lines: Vec<String> = TreeLines::new("/".into(), list).collect();

        assert_eq!(
            lines,
            [
                "/",
                "`-- locked",
                "    `-- [denied]",
                "1 directories, 0 files"
            ]
        );
    }
}
