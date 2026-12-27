use std::collections::VecDeque;
use std::path::{Component, Path, PathBuf};
use std::{env, fmt, fs, io, vec};

use crate::command::Command;
use crate::path::resolve;
use crate::tree::{Entry, TreeLines};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Prompt {
    directory: String,
}

impl Prompt {
    fn new(directory: &Path) -> Self {
        Self {
            directory: directory.display().to_string(),
        }
    }

    #[must_use]
    pub fn directory_and_sign(&self) -> [&str; 2] {
        [&self.directory, "> "]
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Line {
    pub prompt: Option<Prompt>,
    pub text: String,
}

impl Line {
    #[must_use]
    pub const fn command(prompt: Prompt, input: String) -> Self {
        Self {
            prompt: Some(prompt),
            text: input,
        }
    }

    #[must_use]
    pub fn output(text: impl Into<String>) -> Self {
        Self {
            prompt: None,
            text: text.into(),
        }
    }

    fn prompt_parts(&self) -> impl Iterator<Item = &str> {
        self.prompt.iter().flat_map(Prompt::directory_and_sign)
    }

    #[must_use]
    pub fn prompt_char_count(&self) -> usize {
        self.prompt_parts().flat_map(str::chars).count()
    }

    pub fn chars(&self) -> impl Iterator<Item = char> {
        self.prompt_parts()
            .flat_map(str::chars)
            .chain(self.text.chars())
    }

    #[must_use]
    pub fn char_count(&self) -> usize {
        self.chars().count()
    }

    /// A column in the prompt gives 0, and a column after the end gives the number of
    /// characters of `text`.
    #[must_use]
    pub fn text_char_index_at(&self, column: usize) -> usize {
        let index = column.saturating_sub(self.prompt_char_count());
        index.min(self.text.chars().count())
    }
}

impl fmt::Display for Line {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.prompt_parts().try_for_each(|part| f.write_str(part))?;
        f.write_str(&self.text)
    }
}

type ListDir = fn(&Path) -> io::Result<Vec<Entry>>;

enum RunningCommand {
    Ls(vec::IntoIter<Entry>),
    Tree(TreeLines<ListDir>),
}

impl RunningCommand {
    const fn name(&self) -> &'static str {
        match self {
            Self::Ls(_) => "ls",
            Self::Tree(_) => "tree",
        }
    }

    fn next_output(&mut self) -> Option<String> {
        match self {
            Self::Ls(entries) => entries
                .next()
                .map(|entry| entry.name_with_directory_slash()),
            Self::Tree(lines) => lines.next(),
        }
    }
}

enum State {
    Idle,
    Running(RunningCommand),
    PoweringOff,
}

pub struct Session {
    cwd: PathBuf,
    waiting_command_lines: VecDeque<String>,
    state: State,
}

impl Session {
    #[must_use]
    pub fn new(cwd: &Path) -> Self {
        Self {
            cwd: absolute_without_dots(cwd),
            waiting_command_lines: VecDeque::new(),
            state: State::Idle,
        }
    }

    #[must_use]
    pub fn cwd(&self) -> &Path {
        &self.cwd
    }

    #[must_use]
    pub fn prompt(&self) -> Prompt {
        Prompt::new(&self.cwd)
    }

    pub fn queue_command_line(&mut self, line: String) {
        self.waiting_command_lines.push_back(line);
    }

    #[must_use]
    pub fn has_pending_work(&self) -> bool {
        match self.state {
            State::Idle => !self.waiting_command_lines.is_empty(),
            State::Running(_) => true,
            State::PoweringOff => false,
        }
    }

    #[must_use]
    pub const fn has_running_command(&self) -> bool {
        matches!(self.state, State::Running(_))
    }

    #[must_use]
    pub const fn is_powering_off(&self) -> bool {
        matches!(self.state, State::PoweringOff)
    }

    /// Does one step of the pending work, and then more steps while `has_time` returns
    /// `true`. A step reads at most one directory, so it can take longer than the caller
    /// has time.
    pub fn run(&mut self, mut has_time: impl FnMut() -> bool, mut print: impl FnMut(Line)) {
        while self.has_pending_work() {
            self.run_step(&mut print);
            if !has_time() {
                return;
            }
        }
    }

    pub fn stop_running_command(&mut self, print: impl FnOnce(Line)) {
        if let State::Running(command) = &self.state {
            print(Line::output(format!("{}: stopped", command.name())));
            self.state = State::Idle;
        }
    }

    fn run_step(&mut self, print: &mut impl FnMut(Line)) {
        match &mut self.state {
            State::Idle => {
                if let Some(line) = self.waiting_command_lines.pop_front() {
                    self.start(line, print);
                }
            }
            State::Running(command) => match command.next_output() {
                Some(text) => print(Line::output(text)),
                None => self.state = State::Idle,
            },
            State::PoweringOff => {}
        }
    }

    fn start(&mut self, line: String, print: &mut impl FnMut(Line)) {
        print(Line::command(self.prompt(), line.clone()));
        match Command::parse(&line) {
            Command::Empty => {}
            Command::Echo(text) => print(Line::output(text)),
            Command::Cd(path) => {
                let path = path.unwrap_or("/");
                if let Err(error) = self.cd(path) {
                    print(path_error("cd", path, &error));
                }
            }
            Command::Ls(path) => {
                let path = path.unwrap_or(".");
                if let Err(error) = self.ls(path) {
                    print(path_error("ls", path, &error));
                }
            }
            Command::Tree(path) => {
                let path = path.unwrap_or(".");
                if let Err(error) = self.tree(path) {
                    print(path_error("tree", path, &error));
                }
            }
            Command::Poweroff => {
                self.state = State::PoweringOff;
                print(Line::output("powering off"));
            }
            Command::Unknown(name) => print(Line::output(format!("unknown command: {name}"))),
        }
    }

    fn cd(&mut self, path: &str) -> io::Result<()> {
        let target = resolve(&self.cwd, path);
        if !fs::metadata(&target)?.is_dir() {
            return Err(io::ErrorKind::NotADirectory.into());
        }
        match env::set_current_dir(&target) {
            // `chdir` is a stub on muffin, so the session keeps the current directory itself.
            Err(error) if error.kind() == io::ErrorKind::Unsupported => {}
            result => result?,
        }
        self.cwd = target;
        Ok(())
    }

    fn ls(&mut self, path: &str) -> io::Result<()> {
        let entries = entries_by_name(&resolve(&self.cwd, path))?;
        self.state = State::Running(RunningCommand::Ls(entries.into_iter()));
        Ok(())
    }

    fn tree(&mut self, path: &str) -> io::Result<()> {
        let root = resolve(&self.cwd, path);
        fs::read_dir(&root)?;
        self.state = State::Running(RunningCommand::Tree(TreeLines::new(root, entries_by_name)));
        Ok(())
    }
}

fn absolute_without_dots(path: &Path) -> PathBuf {
    let mut absolute = PathBuf::from("/");
    for component in path.components() {
        match component {
            Component::Normal(name) => absolute.push(name),
            Component::ParentDir => {
                absolute.pop();
            }
            Component::RootDir | Component::CurDir | Component::Prefix(_) => {}
        }
    }
    absolute
}

fn path_error(command_name: &str, path: &str, error: &io::Error) -> Line {
    Line::output(format!("{command_name}: {path}: {error}"))
}

fn entries_by_name(dir: &Path) -> io::Result<Vec<Entry>> {
    let mut entries = fs::read_dir(dir)?
        .map(|entry| {
            let entry = entry?;
            Ok(Entry {
                name: entry.file_name().to_string_lossy().into_owned(),
                is_dir: entry.file_type().is_ok_and(|kind| kind.is_dir()),
            })
        })
        .collect::<io::Result<Vec<_>>>()?;
    entries.sort_by(|a, b| a.name.cmp(&b.name));
    Ok(entries)
}

#[cfg(test)]
mod tests {
    use std::ffi::OsStr;
    use std::os::unix::ffi::OsStrExt;

    use test_directory::make_test_directory;

    use super::*;

    fn run_and_collect(session: &mut Session, has_time: impl FnMut() -> bool) -> Vec<String> {
        let mut lines = Vec::new();
        session.run(has_time, |line| lines.push(line.to_string()));
        lines
    }

    fn run_command_lines(session: &mut Session, lines: &[&str]) -> Vec<String> {
        for line in lines {
            session.queue_command_line((*line).to_owned());
        }
        run_and_collect(session, || true)
    }

    #[test]
    fn given_relative_directory_with_dots_when_session_created_then_absolute_directory() {
        let session = Session::new(Path::new("etc/./services/.."));

        assert_eq!(session.cwd(), Path::new("/etc"));
    }

    #[test]
    fn given_directory_name_without_utf8_when_ls_run_then_entries_of_that_directory() {
        let directory = make_test_directory("session-name").join(OsStr::from_bytes(b"\xff"));
        fs::create_dir(&directory).unwrap();
        fs::write(directory.join("in-directory"), "").unwrap();
        let mut session = Session::new(&directory);

        let lines = run_command_lines(&mut session, &["ls"]);

        assert_eq!(session.cwd(), directory);
        assert_eq!(lines[1..], ["in-directory"]);
    }

    #[test]
    fn given_commands_when_run_then_each_command_line_before_its_output() {
        let root = make_test_directory("session-commands");
        let base = root.display();
        let mut session = Session::new(&root);

        let lines = run_command_lines(
            &mut session,
            &["echo a  b", "", "ls", "cd a", "ls", "cd", "foo x"],
        );

        assert_eq!(
            lines,
            [
                format!("{base}> echo a  b"),
                "a  b".to_owned(),
                format!("{base}> "),
                format!("{base}> ls"),
                "a/".to_owned(),
                "b".to_owned(),
                "c/".to_owned(),
                format!("{base}> cd a"),
                format!("{base}/a> ls"),
                "x".to_owned(),
                format!("{base}/a> cd"),
                "/> foo x".to_owned(),
                "unknown command: foo".to_owned(),
            ]
        );
        assert_eq!(session.cwd(), Path::new("/"));
        assert!(!session.has_pending_work());
    }

    #[test]
    fn given_wrong_path_when_command_run_then_its_error_and_same_directory() {
        let root = make_test_directory("session-errors");
        let mut session = Session::new(&root);

        let lines = run_command_lines(&mut session, &["cd b", "cd z", "ls z", "tree z"]);

        let errors: Vec<&str> = lines
            .iter()
            .skip(1)
            .step_by(2)
            .map(String::as_str)
            .collect();
        assert_eq!(errors[0], "cd: b: not a directory");
        for (error, start) in errors[1..].iter().zip(["cd: z: ", "ls: z: ", "tree: z: "]) {
            assert!(error.starts_with(start), "{error}");
        }
        assert_eq!(session.cwd(), root);
    }

    #[test]
    fn given_no_time_when_run_then_one_step_and_later_lines_wait() {
        let root = make_test_directory("session-steps");
        let mut session = Session::new(&root);
        session.queue_command_line("tree".to_owned());
        session.queue_command_line("echo end".to_owned());

        let mut steps = Vec::new();
        while session.has_pending_work() {
            steps.push(run_and_collect(&mut session, || false));
        }

        let base = root.display();
        let end_of_tree: &[&str] = &[];
        let expected: [&[&str]; 9] = [
            &[&format!("{base}> tree")],
            &[&base.to_string()],
            &["|-- a"],
            &["|   `-- x"],
            &["|-- b"],
            &["`-- c"],
            &["2 directories, 2 files"],
            end_of_tree,
            &[&format!("{base}> echo end"), "end"],
        ];
        assert_eq!(steps, expected);
    }

    #[test]
    fn given_running_command_when_stopped_then_message_and_next_line_starts() {
        let mut session = Session::new(&make_test_directory("session-stop"));
        session.queue_command_line("tree".to_owned());
        session.queue_command_line("echo end".to_owned());
        run_and_collect(&mut session, || false);
        assert!(session.has_running_command());

        let mut stopped = Vec::new();
        session.stop_running_command(|line| stopped.push(line.text));
        let lines = run_and_collect(&mut session, || true);
        session.stop_running_command(|line| stopped.push(line.text));

        assert_eq!(stopped, ["tree: stopped"]);
        assert_eq!(lines.last().unwrap(), "end");
        assert_eq!(lines.len(), 2);
    }

    #[test]
    fn given_poweroff_when_run_then_no_later_command_starts() {
        let mut session = Session::new(Path::new("/"));

        let lines = run_command_lines(&mut session, &["poweroff", "echo late"]);

        assert_eq!(lines, ["/> poweroff", "powering off"]);
        assert!(session.is_powering_off());
        assert!(!session.has_pending_work());
    }
}
