use std::io::Write;
use std::process::{Command, Stdio};

fn run(input: &str) -> serde_json::Value {
    run_with_home(input, "/nonexistent-treeband-test-home")
}

/// Like `run`, but with a controlled HOME so receipt-writing tests don't
/// touch the real `~/.clawband/treeband-receipts.jsonl` on the dev machine.
fn run_with_home(input: &str, home: &str) -> serde_json::Value {
    let mut child = Command::new(env!("CARGO_BIN_EXE_treeband"))
        .env("HOME", home)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .expect("spawn treeband");
    child
        .stdin
        .as_mut()
        .unwrap()
        .write_all(input.as_bytes())
        .unwrap();
    let output = child.wait_with_output().expect("wait for treeband");
    serde_json::from_slice(&output.stdout).expect("valid JSON output")
}

fn decision(v: &serde_json::Value) -> &str {
    v["hookSpecificOutput"]["permissionDecision"]
        .as_str()
        .unwrap()
}

#[test]
fn flags_real_eval_call_in_js() {
    let out =
        run(r#"{"tool_name":"Write","tool_input":{"file_path":"a.js","content":"eval(x);"}}"#);
    assert_eq!(decision(&out), "ask");
}

#[test]
fn ignores_eval_in_comment() {
    let out = run(
        r#"{"tool_name":"Write","tool_input":{"file_path":"a.js","content":"// eval(x) is bad\nfunction f(){return 1;}"}}"#,
    );
    assert_eq!(decision(&out), "allow");
}

#[test]
fn ignores_eval_in_string_literal() {
    let out = run(
        r#"{"tool_name":"Write","tool_input":{"file_path":"a.js","content":"const s = \"call eval(x) here\";"}}"#,
    );
    assert_eq!(decision(&out), "allow");
}

#[test]
fn flags_real_eval_call_in_python() {
    let out = run(
        r#"{"tool_name":"Write","tool_input":{"file_path":"a.py","content":"eval(user_input)"}}"#,
    );
    assert_eq!(decision(&out), "ask");
}

#[test]
fn flags_exec_in_python() {
    let out = run(
        r#"{"tool_name":"Write","tool_input":{"file_path":"a.py","content":"exec(user_input)"}}"#,
    );
    assert_eq!(decision(&out), "ask");
}

#[test]
fn allows_unsupported_language_fail_open() {
    // .go has no rules yet — must fail open, not fail closed.
    let out = run(r#"{"tool_name":"Write","tool_input":{"file_path":"a.go","content":"eval(x)"}}"#);
    assert_eq!(decision(&out), "allow");
}

#[test]
fn allows_non_write_tools() {
    let out = run(r#"{"tool_name":"Bash","tool_input":{"file_path":"","content":"eval(x)"}}"#);
    assert_eq!(decision(&out), "allow");
}

#[test]
fn fails_ask_not_allow_on_malformed_json() {
    let out = run("not json");
    // Must fail closed (ask), never silently allow on malformed input.
    assert_eq!(decision(&out), "ask");
}

#[test]
fn allows_edit_with_no_eval() {
    let out = run(
        r#"{"tool_name":"Edit","tool_input":{"file_path":"a.js","new_string":"const x = 1 + 1;"}}"#,
    );
    assert_eq!(decision(&out), "allow");
}

// ── Shared receipt for clawband's chained-script check ──────────────────────

#[test]
fn writes_allow_receipt_for_clean_supported_file() {
    let home = tempfile::tempdir().unwrap();
    let target = home.path().join("clean.py");
    std::fs::write(&target, "print('hi')").unwrap();
    let input = format!(
        r#"{{"tool_name":"Write","tool_input":{{"file_path":"{}","content":"print('hi')"}}}}"#,
        target.display()
    );
    let out = run_with_home(&input, home.path().to_str().unwrap());
    assert_eq!(decision(&out), "allow");

    let receipts = std::fs::read_to_string(home.path().join(".clawband/treeband-receipts.jsonl"))
        .expect("receipt file should exist");
    let last: serde_json::Value =
        serde_json::from_str(receipts.trim().lines().last().unwrap()).unwrap();
    assert_eq!(last["decision"], "allow");
    let canonical = std::fs::canonicalize(&target).unwrap();
    assert_eq!(last["path"], canonical.to_string_lossy().to_string());
}

#[test]
fn writes_ask_receipt_for_flagged_file() {
    let home = tempfile::tempdir().unwrap();
    let target = home.path().join("bad.py");
    std::fs::write(&target, "eval(user_input)").unwrap();
    let input = format!(
        r#"{{"tool_name":"Write","tool_input":{{"file_path":"{}","content":"eval(user_input)"}}}}"#,
        target.display()
    );
    let out = run_with_home(&input, home.path().to_str().unwrap());
    assert_eq!(decision(&out), "ask");

    let receipts = std::fs::read_to_string(home.path().join(".clawband/treeband-receipts.jsonl"))
        .expect("receipt file should exist");
    let last: serde_json::Value =
        serde_json::from_str(receipts.trim().lines().last().unwrap()).unwrap();
    assert_eq!(last["decision"], "ask");
}

#[test]
fn writes_matching_receipt_for_brand_new_file() {
    // Regression: Write creates the target file *after* PreToolUse runs, so
    // the file does not exist on disk yet at scan time. The receipt's path
    // must still match what a caller (clawband) canonicalizes once the file
    // has actually been created — it must not fall back to a raw/relative
    // path just because `fs::canonicalize(path)` fails on a nonexistent file.
    let home = tempfile::tempdir().unwrap();
    let target = home.path().join("brand_new.py");
    assert!(!target.exists());
    let input = format!(
        r#"{{"tool_name":"Write","tool_input":{{"file_path":"{}","content":"print('hi')"}}}}"#,
        target.display()
    );
    let out = run_with_home(&input, home.path().to_str().unwrap());
    assert_eq!(decision(&out), "allow");

    // Now simulate the Write tool actually creating the file.
    std::fs::write(&target, "print('hi')").unwrap();
    let canonical_after_write = std::fs::canonicalize(&target).unwrap();

    let receipts = std::fs::read_to_string(home.path().join(".clawband/treeband-receipts.jsonl"))
        .expect("receipt file should exist");
    let last: serde_json::Value =
        serde_json::from_str(receipts.trim().lines().last().unwrap()).unwrap();
    assert_eq!(
        last["path"],
        canonical_after_write.to_string_lossy().to_string()
    );
}

#[test]
fn no_receipt_written_for_unsupported_language() {
    let home = tempfile::tempdir().unwrap();
    let input = r#"{"tool_name":"Write","tool_input":{"file_path":"a.go","content":"eval(x)"}}"#;
    let out = run_with_home(input, home.path().to_str().unwrap());
    assert_eq!(decision(&out), "allow");
    assert!(!home
        .path()
        .join(".clawband/treeband-receipts.jsonl")
        .exists());
}
