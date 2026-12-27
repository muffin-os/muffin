use std::path::{Path, PathBuf};

use rust_yaml::{Value, Yaml};

const APPLICATIONS_DIR: &str = "/usr/share/applications";

/// Returns `None` for an id that is not a file name, because the file must be in the directory of
/// the applications.
#[must_use]
pub fn application_file(app_id: &str) -> Option<PathBuf> {
    let is_file_name = !app_id.is_empty() && !app_id.contains('/');
    is_file_name.then(|| Path::new(APPLICATIONS_DIR).join(format!("{app_id}.yaml")))
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LaunchCommand {
    pub program: PathBuf,
    pub arguments: Vec<String>,
}

impl LaunchCommand {
    /// Returns `None` when the file has no valid value for the key `exec`.
    #[must_use]
    pub fn from_application_file(yaml: &str) -> Option<Self> {
        let Ok(Value::Mapping(values)) = Yaml::new().load_str(yaml) else {
            return None;
        };
        let Some(Value::String(exec)) = values.get(&Value::String("exec".to_owned())) else {
            return None;
        };
        let mut words = exec.split_whitespace();
        Some(Self {
            program: words.next()?.into(),
            arguments: words.map(str::to_owned).collect(),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn given_application_file_when_read_then_program_and_arguments() {
        let yaml = "name: Notes\nexec: /bin/notes --new\nkeywords: [text]\n";
        let expected = LaunchCommand {
            program: "/bin/notes".into(),
            arguments: vec!["--new".to_owned()],
        };
        assert_eq!(LaunchCommand::from_application_file(yaml), Some(expected));

        for yaml in ["name: Notes\n", "exec: ''\n", "[\n", "exec: [a]\n"] {
            let command = LaunchCommand::from_application_file(yaml);
            assert_eq!(command, None, "{yaml:?}");
        }
    }

    #[test]
    fn given_id_with_a_path_when_file_searched_then_none() {
        let file = application_file("notes").unwrap();
        assert_eq!(file, Path::new("/usr/share/applications/notes.yaml"));
        assert_eq!(application_file("../notes"), None);
        assert_eq!(application_file(""), None);
    }
}
