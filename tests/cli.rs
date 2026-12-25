//! The subcommands, run as the real binary.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use assert_cmd::cargo::cargo_bin_cmd;

fn run(args: &[&str]) -> (bool, String, String) {
    let output = cargo_bin_cmd!("fileboi").args(args).output().unwrap();
    let text = |bytes: Vec<u8>| String::from_utf8(bytes).unwrap();
    (output.status.success(), text(output.stdout), text(output.stderr))
}

const TABLE: &str = "tests/files/table.md";

#[test]
fn list_json_gives_folders_and_sizes_and_leaves_out_hidden_files() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("a.md"), "hi").unwrap();
    std::fs::write(dir.path().join(".env"), "").unwrap();
    std::fs::create_dir(dir.path().join("docs")).unwrap();
    let path = dir.path().to_str().unwrap();
    let (ok, out, _) = run(&["list", "--json", path]);
    assert!(ok);
    let entries: serde_json::Value = serde_json::from_str(&out).unwrap();
    assert_eq!(entries.as_array().unwrap().len(), 2);
    assert_eq!(entries[0]["is_dir"], true);
    assert_eq!(entries[1]["bytes"], 2);
    assert!(run(&["list", "--all", path]).1.contains(".env"));
}

#[test]
fn cat_draws_a_table_without_colour_in_a_pipe() {
    let (ok, out, _) = run(&["cat", TABLE, "--width", "60"]);
    assert!(ok);
    assert!(out.contains("┌──────┬──────┬"));
    assert!(out.contains('…'));
    assert!(!out.contains('\x1b'));
    let (_, wrapped, _) = run(&["cat", TABLE, "--width", "60", "--wrap-tables"]);
    assert!(wrapped.contains("words") && !wrapped.contains('…'));
    assert!(run(&["cat", TABLE, "--color", "always"]).1.contains("\x1b["));
}

#[test]
fn cat_json_says_when_cells_were_cut() {
    let (_, out, _) = run(&["cat", TABLE, "--json"]);
    let value: serde_json::Value = serde_json::from_str(&out).unwrap();
    assert_eq!(value["kind"], "markdown");
    assert_eq!(value["cells_cut"], true);
}

#[test]
fn a_missing_file_fails_and_names_it() {
    for args in [["cat", "/no/such"], ["list", "/no/such"]] {
        let (ok, _, error) = run(&args);
        assert!(!ok && error.contains("/no/such"));
    }
}

#[test]
fn the_explorer_refuses_a_pipe() {
    let (ok, _, error) = run(&["."]);
    assert!(!ok && error.contains("needs a terminal"));
}
