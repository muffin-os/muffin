use std::cell::RefCell;
use std::collections::HashMap;
use std::fs;
use std::path::PathBuf;
use std::rc::Rc;

use serde::Deserialize;

const APPLICATIONS_DIR: &str = "/usr/share/applications";

#[derive(Deserialize)]
struct ApplicationFile {
    name: String,
}

pub struct ApplicationNames {
    directory: PathBuf,
    // Each frame needs the name of each window, so we read the file of an application only one
    // time.
    names_by_app_id: RefCell<HashMap<String, Rc<str>>>,
}

impl ApplicationNames {
    #[must_use]
    pub fn system() -> Self {
        Self::new(APPLICATIONS_DIR)
    }

    #[must_use]
    pub fn new(directory: impl Into<PathBuf>) -> Self {
        Self {
            directory: directory.into(),
            names_by_app_id: RefCell::default(),
        }
    }

    /// The name in the file of the application, or `app_id` if no valid file gives a name.
    /// Returns `None` if `app_id` is empty, because the window then has no application.
    #[must_use]
    pub fn name(&self, app_id: &str) -> Option<Rc<str>> {
        if app_id.is_empty() {
            return None;
        }
        if let Some(name) = self.names_by_app_id.borrow().get(app_id) {
            return Some(Rc::clone(name));
        }
        let name: Rc<str> = self
            .name_in_file(app_id)
            .map_or_else(|| app_id.into(), Into::into);
        self.names_by_app_id
            .borrow_mut()
            .insert(app_id.to_owned(), Rc::clone(&name));
        Some(name)
    }

    fn name_in_file(&self, app_id: &str) -> Option<String> {
        // The client of the window selects the id. With a `/`, it could name a file outside the
        // directory.
        if app_id.contains('/') {
            return None;
        }
        let yaml = fs::read_to_string(self.directory.join(format!("{app_id}.yaml"))).ok()?;
        match rust_yaml::from_str::<ApplicationFile>(&yaml) {
            Ok(file) => Some(file.name).filter(|name| !name.trim().is_empty()),
            Err(error) => {
                println!("bar: the file of the application {app_id} is not valid: {error}");
                None
            }
        }
    }
}
