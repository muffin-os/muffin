//! The exit status is 1 for a finding and 2 for an error of the tool, so a script
//! can see the difference.

mod file_scope;
mod lexer;
mod rules;
mod source_file;

use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::{fmt, fs, io};

use clap::Parser;
use rules::Finding;

// `theme` and `ui` define the design, `egui_muffin` handles the raw colors of egui,
// and `egui-demo` and `egui-smoke` show plain egui. Thus they need the values and
// the widgets that the rules refuse.
const EXEMPT_DIRECTORIES: &[&str] = &[
    "userspace/libs/theme",
    "userspace/libs/ui",
    "userspace/libs/egui_muffin",
    "userspace/egui-demo",
    "userspace/egui-smoke",
];

#[derive(Parser)]
#[command(about = "Find errors against the design rules in the Rust files of directories")]
struct Args {
    #[arg(required = true, help = "The directories with the Rust files")]
    directories: Vec<PathBuf>,
}

struct FileFinding<'p> {
    path: &'p Path,
    finding: Finding,
}

impl fmt::Display for FileFinding<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}:{}", self.path.display(), self.finding)
    }
}

fn main() -> ExitCode {
    let mut has_finding = false;
    for directory in Args::parse().directories {
        let result = examine(&bazel_run::resolve_user_path(&directory), |finding| {
            has_finding = true;
            println!("{finding}");
        });
        if let Err(e) = result {
            eprintln!("design_lint: FAIL {e}");
            return ExitCode::from(2);
        }
    }
    if has_finding {
        ExitCode::FAILURE
    } else {
        ExitCode::SUCCESS
    }
}

fn examine(directory: &Path, mut report: impl FnMut(FileFinding<'_>)) -> Result<(), String> {
    let full_path = directory
        .canonicalize()
        .map_err(|e| format!("open {}: {e}", directory.display()))?;
    if full_path.ancestors().any(is_exempt) {
        return Ok(());
    }
    let paths = rust_files_outside_exempt_directories(directory)
        .map_err(|e| format!("read {}: {e}", directory.display()))?;
    for path in paths {
        let source =
            fs::read_to_string(&path).map_err(|e| format!("read {}: {e}", path.display()))?;
        for finding in rules::findings(&source) {
            report(FileFinding {
                path: &path,
                finding,
            });
        }
    }
    Ok(())
}

fn is_exempt(directory: &Path) -> bool {
    EXEMPT_DIRECTORIES
        .iter()
        .any(|exempt| directory.ends_with(exempt))
}

fn rust_files_outside_exempt_directories(directory: &Path) -> io::Result<Vec<PathBuf>> {
    let mut entries = fs::read_dir(directory)?.collect::<io::Result<Vec<_>>>()?;
    entries.sort_by_key(fs::DirEntry::file_name);
    let mut files = Vec::new();
    for entry in entries {
        let path = entry.path();
        // `file_type` does not follow a symbolic link. Thus we do not examine the
        // build outputs, to which the link `bazel-out` leads.
        if entry.file_type()?.is_dir() {
            if !is_exempt(&path) {
                files.extend(rust_files_outside_exempt_directories(&path)?);
            }
        } else if path.extension().is_some_and(|extension| extension == "rs") && path.is_file() {
            files.push(path);
        }
    }
    Ok(files)
}

#[cfg(test)]
mod tests {
    use std::env;
    use std::os::unix::fs::symlink;

    use super::*;

    const SOURCE_WITH_COLOR_IN_LINE_2: &str = "fn f() {\n    egui::Color32::RED;\n}\n";

    fn directory_with_color_in_line_2_of(files: &[&str], name: &str) -> PathBuf {
        let directory = Path::new(&env::var_os("TEST_TMPDIR").unwrap()).join(name);
        for file in files {
            let path = directory.join(file);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, SOURCE_WITH_COLOR_IN_LINE_2).unwrap();
        }
        directory
    }

    fn printed_findings(directory: &Path) -> Vec<String> {
        let mut findings = Vec::new();
        examine(directory, |finding| findings.push(finding.to_string())).unwrap();
        findings
    }

    #[test]
    fn given_directories_when_examined_then_path_line_and_rule_of_each_rust_file() {
        let directory = directory_with_color_in_line_2_of(
            &["b.rs", "a/main.rs", "a/notes.txt", "a.rs", "a/deep/er/x.rs"],
            "all",
        );
        symlink(&directory, directory.join("bazel-out")).unwrap();
        symlink(directory.join("a.rs"), directory.join("link.rs")).unwrap();

        let expected = ["a/deep/er/x.rs", "a/main.rs", "a.rs", "b.rs", "link.rs"]
            .map(|file| format!("{}:2: color-from-numbers", directory.join(file).display()));
        assert_eq!(printed_findings(&directory), expected);
    }

    #[test]
    fn given_exempt_directories_when_examined_then_findings_only_in_other_directories() {
        let others = ["userspace/libs/ui_other", "userspace/shell"];
        let source_in = |directory: &&str| format!("{directory}/src/main.rs");
        let files: Vec<String> = EXEMPT_DIRECTORIES
            .iter()
            .chain(&others)
            .map(source_in)
            .collect();
        let files: Vec<&str> = files.iter().map(String::as_str).collect();
        let root = directory_with_color_in_line_2_of(&files, "exempt");

        let expected = others.map(|other| {
            let path = root.join(source_in(&other));
            format!("{}:2: color-from-numbers", path.display())
        });
        assert_eq!(printed_findings(&root), expected);
        for exempt in EXEMPT_DIRECTORIES {
            let inner = root.join(exempt).join("src");
            assert_eq!(printed_findings(&inner), Vec::<String>::new(), "{exempt}");
        }
    }

    #[test]
    fn given_absent_directory_when_examined_then_error() {
        assert!(examine(Path::new("/absent"), |_| {}).is_err());
    }
}
