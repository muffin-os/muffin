use std::path::{Path, PathBuf};
use std::{error, fmt, fs, io};

use muffin_ui::icons::Icon;
use rust_yaml::{Value, Yaml};

/// The file `<app_id>.yaml` in this directory describes one application with the keys `name`,
/// `exec`, `icon`, and `keywords`. `exec` is the path of the program, without arguments.
pub const APPLICATIONS_DIR: &str = "/usr/share/applications";

pub(crate) const SETTINGS_APP_ID: &str = "settings";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Application {
    pub app_id: String,
    pub name: String,
    pub program: String,
    pub icon: Icon,
    pub keywords: Vec<String>,
    pub is_installed: bool,
}

#[derive(Debug, Default, PartialEq, Eq)]
pub struct LoadedApplications {
    /// The applications are in the order of their names.
    pub applications: Vec<Application>,
    /// The errors are in the order of their paths.
    pub errors: Vec<LoadError>,
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct LoadError {
    pub path: PathBuf,
    pub reason: String,
}

impl LoadError {
    fn new(path: &Path, reason: impl fmt::Display) -> Self {
        Self {
            path: path.to_owned(),
            reason: reason.to_string(),
        }
    }
}

impl fmt::Display for LoadError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}: {}", self.path.display(), self.reason)
    }
}

impl error::Error for LoadError {}

/// A directory that does not exist gives no application and no error.
#[must_use]
pub fn load(directory: &Path) -> LoadedApplications {
    let mut loaded = LoadedApplications::default();
    let entries = match fs::read_dir(directory) {
        Ok(entries) => entries,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return loaded,
        Err(error) => {
            loaded.errors.push(LoadError::new(directory, error));
            return loaded;
        }
    };
    for entry in entries.flatten() {
        let file = entry.path();
        if file.extension().is_none_or(|extension| extension != "yaml") {
            continue;
        }
        let Some(app_id) = file.file_stem().and_then(|stem| stem.to_str()) else {
            continue;
        };
        let application = fs::read_to_string(&file)
            .map_err(|error| error.to_string())
            .and_then(|yaml| Application::from_yaml(app_id, &yaml));
        match application {
            Ok(application) => loaded.applications.push(application),
            Err(reason) => loaded.errors.push(LoadError::new(&file, reason)),
        }
    }
    loaded
        .applications
        .sort_by(|a, b| (&a.name, &a.app_id).cmp(&(&b.name, &b.app_id)));
    loaded.errors.sort();
    loaded
}

impl Application {
    fn from_yaml(app_id: &str, yaml: &str) -> Result<Self, String> {
        let value = Yaml::new().load_str(yaml).map_err(|error| {
            // An error of the parser can have more than one line, but the launcher prints one line
            // for each file.
            let error = error.to_string();
            error.split_whitespace().collect::<Vec<_>>().join(" ")
        })?;
        let Value::Mapping(fields) = value else {
            return Err("the file is not a list of keys".to_owned());
        };
        let field = |key: &str| fields.get(&Value::String(key.to_owned()));
        let text = |key: &str| match field(key) {
            Some(Value::String(text)) if !text.trim().is_empty() => Ok(text.clone()),
            Some(_) => Err(format!("the value of {key} is not a text")),
            None => Err(format!("the key {key} is absent")),
        };
        let program = text("exec")?;
        let keywords = match field("keywords") {
            Some(Value::Sequence(keywords)) => keywords
                .iter()
                .map(|keyword| match keyword {
                    Value::String(keyword) => Ok(keyword.clone()),
                    _ => Err("a value of keywords is not a text".to_owned()),
                })
                .collect::<Result<_, _>>()?,
            Some(_) => return Err("the value of keywords is not a list".to_owned()),
            None => Vec::new(),
        };
        let icon = text("icon")?;
        Ok(Self {
            app_id: app_id.to_owned(),
            name: text("name")?,
            icon: Icon::from_name(&icon).ok_or_else(|| format!("no icon has the name {icon}"))?,
            keywords,
            is_installed: Path::new(&program).is_file(),
            program,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::files::tests::TemporaryDirectory;

    #[test]
    fn given_files_when_loaded_then_applications_by_name_and_errors_by_path() {
        let directory = TemporaryDirectory::new("applications");
        let program = directory.write_file("bin/terminal", "");
        directory.write_file(
            "terminal.yaml",
            &format!(
                "name: Terminal\nexec: {}\nicon: terminal\nkeywords: [shell, console]\n",
                program.display()
            ),
        );
        directory.write_file(
            "notes.yaml",
            "name: Notes\nexec: /absent/notes\nicon: note\n",
        );
        directory.write_file("notes.txt", "name: Text\n");
        directory.write_file("broken.yaml", "name: Broken\nicon: note\n");
        directory.write_file("icon.yaml", "name: Icon\nexec: /bin/icon\nicon: cat\n");
        directory.write_file("list.yaml", "- Broken\n");

        let loaded = load(directory.path());

        let expected = [
            Application {
                app_id: "notes".to_owned(),
                name: "Notes".to_owned(),
                program: "/absent/notes".to_owned(),
                icon: Icon::Note,
                keywords: Vec::new(),
                is_installed: false,
            },
            Application {
                app_id: "terminal".to_owned(),
                name: "Terminal".to_owned(),
                program: program.display().to_string(),
                icon: Icon::Terminal,
                keywords: vec!["shell".to_owned(), "console".to_owned()],
                is_installed: true,
            },
        ];
        assert_eq!(loaded.applications, expected);
        let errors = [
            ("broken.yaml", "the key exec is absent"),
            ("icon.yaml", "no icon has the name cat"),
            ("list.yaml", "the file is not a list of keys"),
        ]
        .map(|(name, reason)| LoadError::new(&directory.path().join(name), reason));
        assert_eq!(loaded.errors, errors);
    }

    #[test]
    fn given_no_directory_when_loaded_then_no_application_and_no_error() {
        assert_eq!(
            load(Path::new("/absent/applications")),
            LoadedApplications::default()
        );
    }
}
