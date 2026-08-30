use std::io::Write;
use std::process::{Command, Stdio};

fn run(input: &str) -> serde_json::Value {
    let mut child = Command::new(env!("CARGO_BIN_EXE_treeband"))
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
    let out = run(r#"{"tool_name":"Write","tool_input":{"file_path":"a.js","content":"eval(x);"}}"#);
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
    let out = run(r#"{"tool_name":"Write","tool_input":{"file_path":"a.py","content":"eval(user_input)"}}"#);
    assert_eq!(decision(&out), "ask");
}

#[test]
fn flags_exec_in_python() {
    let out = run(r#"{"tool_name":"Write","tool_input":{"file_path":"a.py","content":"exec(user_input)"}}"#);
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
