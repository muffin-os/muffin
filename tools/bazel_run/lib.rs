use std::env;
use std::path::{Path, PathBuf};

/// `bazel run` starts a tool in its runfiles directory, so a relative path from
/// the command line of the user leads to the wrong place. The result for such a
/// path starts at the directory in which the user started Bazel. For an absolute
/// path, and for a tool that the user started without `bazel run`, the result is
/// `path`.
#[must_use]
pub fn resolve_user_path(path: &Path) -> PathBuf {
    env::var_os("BUILD_WORKING_DIRECTORY").map_or_else(
        || path.to_owned(),
        |directory| Path::new(&directory).join(path),
    )
}
