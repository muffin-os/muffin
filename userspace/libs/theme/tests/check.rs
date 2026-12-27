use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::{env, fs};

fn check(theme: &Path) -> Output {
    Command::new(env::var_os("CHECK").unwrap())
        .arg(theme)
        .output()
        .unwrap()
}

fn write_theme(file_name: &str, yaml: &str) -> PathBuf {
    let path = Path::new(&env::var_os("TEST_TMPDIR").unwrap()).join(file_name);
    fs::write(&path, yaml).unwrap();
    path
}

#[test]
fn given_example_theme_of_the_main_disk_when_checked_then_valid() {
    let output = check(Path::new(&env::var_os("SAGE_THEME").unwrap()));

    assert_eq!(String::from_utf8_lossy(&output.stdout), "valid\n");
    assert_eq!(output.status.code(), Some(0));
}

#[test]
fn given_two_violations_when_checked_then_one_line_each_and_status_1() {
    let theme = write_theme(
        "refused.yaml",
        "name: bad\nbase: light\ntokens:\n  size.row: 20\n  time.caret-blink: 100\n",
    );

    let output = check(&theme);

    assert_eq!(
        String::from_utf8_lossy(&output.stdout),
        "size.row: the value is 20 px, the limit is 24 px or more\n\
         time.caret-blink: the value is 100 ms, the limit is 0 ms, or 500 ms or more\n"
    );
    assert_eq!(output.status.code(), Some(1));
}

#[test]
fn given_strong_border_too_weak_on_fill_when_checked_then_names_the_pair_and_status_1() {
    let theme = write_theme(
        "weak-border.yaml",
        "name: bad\nbase: dark\ntokens:\n  color.fill: slate-600\n",
    );

    let output = check(&theme);

    assert_eq!(
        String::from_utf8_lossy(&output.stdout),
        "border-strong on fill: the ratio is 2.930:1, the minimum is 3:1\n"
    );
    assert_eq!(output.status.code(), Some(1));
}

#[test]
fn given_malformed_file_when_checked_then_reason_on_stderr_and_status_2() {
    let theme = write_theme("malformed.yaml", "name: bad\nbase: blue\n");

    let output = check(&theme);

    assert!(String::from_utf8_lossy(&output.stderr).contains("base: "));
    assert!(output.stdout.is_empty());
    assert_eq!(output.status.code(), Some(2));
}
