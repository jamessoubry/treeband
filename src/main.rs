use serde::Deserialize;
use serde_json::json;
use std::io::{self, Read};
use streaming_iterator::StreamingIterator;
use tree_sitter::{Language, Parser, Query, QueryCursor};

/// Claude Code's PreToolUse hook input — the subset treeband reads.
#[derive(Deserialize)]
struct HookInput {
    tool_name: String,
    tool_input: ToolInput,
}

#[derive(Deserialize)]
struct ToolInput {
    file_path: Option<String>,
    content: Option<String>,   // Write
    new_string: Option<String>, // Edit
}

struct Finding {
    rule: &'static str,
    reason: &'static str,
}

fn main() {
    let mut input = String::new();
    if io::stdin().read_to_string(&mut input).is_err() {
        // Fail closed: can't read stdin, don't silently allow.
        emit_ask("treeband: failed to read stdin");
        return;
    }

    let hook: HookInput = match serde_json::from_str(&input) {
        Ok(h) => h,
        Err(_) => {
            emit_ask("treeband: malformed hook input JSON");
            return;
        }
    };

    if !matches!(hook.tool_name.as_str(), "Write" | "Edit" | "MultiEdit") {
        emit_allow();
        return;
    }

    let content = match hook.tool_input.content.or(hook.tool_input.new_string) {
        Some(c) => c,
        None => {
            emit_allow();
            return;
        }
    };

    let path = hook.tool_input.file_path.unwrap_or_default();
    let language = match detect_language(&path) {
        Some(l) => l,
        None => {
            // Unsupported language: no structural check available yet.
            // Fail open here deliberately — treeband augments clawband's
            // regex/text protections, it doesn't replace them.
            emit_allow();
            return;
        }
    };

    let findings = scan(&content, language);
    if findings.is_empty() {
        emit_allow();
        return;
    }

    let reasons: Vec<String> = findings
        .iter()
        .map(|f| format!("[{}] {}", f.rule, f.reason))
        .collect();
    emit_ask(&format!(
        "treeband: structural check flagged this write:\n{}",
        reasons.join("\n")
    ));
}

enum Lang {
    Rust,
    Python,
    JavaScript,
    TypeScript,
}

fn detect_language(path: &str) -> Option<Lang> {
    let ext = path.rsplit('.').next()?;
    match ext {
        "rs" => Some(Lang::Rust),
        "py" => Some(Lang::Python),
        "js" | "mjs" | "cjs" | "jsx" => Some(Lang::JavaScript),
        "ts" | "tsx" => Some(Lang::TypeScript),
        _ => None,
    }
}

fn ts_language(lang: &Lang) -> Language {
    match lang {
        Lang::Rust => tree_sitter_rust::LANGUAGE.into(),
        Lang::Python => tree_sitter_python::LANGUAGE.into(),
        Lang::JavaScript => tree_sitter_javascript::LANGUAGE.into(),
        Lang::TypeScript => tree_sitter_typescript::LANGUAGE_TYPESCRIPT.into(),
    }
}

/// v0.1 rule set. Each rule is a tree-sitter query, not a regex — it
/// matches AST structure, so `// eval(x)` in a comment or `"eval(x)"` in a
/// string literal never matches, unlike a naive text search.
fn rules_for(lang: &Lang) -> Vec<(&'static str, &'static str, &'static str)> {
    // (rule_name, query, reason)
    match lang {
        Lang::JavaScript | Lang::TypeScript => vec![(
            "dynamic-eval",
            r#"(call_expression function: (identifier) @fn (#match? @fn "^(eval|Function)$"))"#,
            "dynamic code execution (eval/Function constructor) — can run attacker-controlled strings as code",
        )],
        Lang::Python => vec![(
            "dynamic-eval",
            r#"(call function: (identifier) @fn (#match? @fn "^(eval|exec)$"))"#,
            "dynamic code execution (eval/exec) — can run attacker-controlled strings as code",
        )],
        Lang::Rust => vec![],
    }
}

fn scan(content: &str, lang: Lang) -> Vec<Finding> {
    let mut parser = Parser::new();
    let ts_lang = ts_language(&lang);
    if parser.set_language(&ts_lang).is_err() {
        return vec![];
    }
    let tree = match parser.parse(content, None) {
        Some(t) => t,
        None => return vec![],
    };

    let mut findings = Vec::new();
    for (rule, query_src, reason) in rules_for(&lang) {
        let query = match Query::new(&ts_lang, query_src) {
            Ok(q) => q,
            Err(_) => continue,
        };
        let mut cursor = QueryCursor::new();
        let mut matches = cursor.matches(&query, tree.root_node(), content.as_bytes());
        if matches.next().is_some() {
            findings.push(Finding { rule, reason });
        }
    }
    findings
}

fn emit_allow() {
    println!(
        "{}",
        json!({
            "hookSpecificOutput": {
                "hookEventName": "PreToolUse",
                "permissionDecision": "allow"
            }
        })
    );
}

fn emit_ask(reason: &str) {
    println!(
        "{}",
        json!({
            "hookSpecificOutput": {
                "hookEventName": "PreToolUse",
                "permissionDecision": "ask",
                "permissionDecisionReason": reason
            }
        })
    );
}
