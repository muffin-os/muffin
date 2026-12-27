//! This test runs `//tools/design_lint` on the sources of the two demos.

use std::fs;
use std::path::Path;
use std::process::{Command, Output};

fn lint_directory_of(source: &str) -> Output {
    let directory = Path::new(source).parent().unwrap();
    Command::new(env!("DESIGN_LINT"))
        .arg(directory)
        .output()
        .unwrap()
}

fn findings(lint: Output) -> Vec<String> {
    let text = String::from_utf8(lint.stdout).unwrap();
    text.lines().map(str::to_owned).collect()
}

fn findings_announced_in_comments(source_path: &str) -> Vec<String> {
    let source = fs::read_to_string(source_path).unwrap();
    let number_of_next_line = 2..;
    source
        .lines()
        .zip(number_of_next_line)
        .filter_map(|(line, next)| {
            let rule = line
                .trim()
                .strip_prefix("// Breaks `")?
                .strip_suffix("`.")?;
            Some(format!("{source_path}:{next}: {rule}"))
        })
        .collect()
}

#[test]
fn given_good_demo_when_examined_then_no_finding() {
    let lint = lint_directory_of(env!("GOOD_SOURCE"));

    assert_eq!(lint.status.code(), Some(0));
    assert_eq!(findings(lint), Vec::<String>::new());
}

#[test]
fn given_bad_demo_when_examined_then_each_rule_at_the_line_of_its_error() {
    let lint = lint_directory_of(env!("BAD_SOURCE"));

    assert_eq!(lint.status.code(), Some(1));
    let findings = findings(lint);
    assert_eq!(findings, findings_announced_in_comments(env!("BAD_SOURCE")));

    let mut rules: Vec<&str> = findings
        .iter()
        .map(|finding| finding.rsplit(": ").next().unwrap())
        .collect();
    rules.sort_unstable();
    assert_eq!(
        rules,
        [
            "color-from-numbers",
            "corner-radius",
            "egui-widget",
            "hex-color",
            "italic-text",
            "shadow",
        ]
    );
}
