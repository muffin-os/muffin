use std::path::PathBuf;
use std::{env, fs};

#[must_use]
pub fn make_test_directory(name: &str) -> PathBuf {
    let base = env::var_os("TEST_TMPDIR").map_or_else(env::temp_dir, PathBuf::from);
    let directory = base.join(name);
    let _ = fs::remove_dir_all(&directory);
    fs::create_dir_all(directory.join("a")).unwrap();
    fs::create_dir(directory.join("c")).unwrap();
    fs::write(directory.join("a/x"), "").unwrap();
    fs::write(directory.join("b"), "").unwrap();
    directory
}
