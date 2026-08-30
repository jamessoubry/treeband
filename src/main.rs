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
    content: Option<String>,    // Write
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
        write_receipt(&path, &content, "allow");
        emit_allow();
        return;
    }

    write_receipt(&path, &content, "ask");
    let reasons: Vec<String> = findings
        .iter()
        .map(|f| format!("[{}] {}", f.rule, f.reason))
        .collect();
    emit_ask(&format!(
        "treeband: structural check flagged this write:\n{}",
        reasons.join("\n")
    ));
}

/// Fast, non-cryptographic content fingerprint (FNV-1a, 64-bit) — good enough
/// to detect "has this file changed since we scanned it", not a security
/// boundary on its own. Kept dependency-free to match clawband/treeband's
/// minimal-deps philosophy; the identical function is duplicated in clawband
/// so both sides compute the same fingerprint for the same bytes.
fn fnv1a_hex(data: &[u8]) -> String {
    let mut hash: u64 = 0xcbf29ce484222325;
    for &b in data {
        hash ^= b as u64;
        hash = hash.wrapping_mul(0x100000001b3);
    }
    format!("{:016x}", hash)
}

/// Resolves `path` to an absolute, symlink-free string by canonicalizing its
/// parent directory and rejoining the file name — unlike
/// `fs::canonicalize(path)`, this works even when `path` itself doesn't
/// exist yet (the normal case for a `Write` creating a new file).
fn canonicalize_target(path: &str) -> Option<String> {
    let p = std::path::Path::new(path);
    let file_name = p.file_name()?;
    let parent = match p.parent() {
        Some(parent) if !parent.as_os_str().is_empty() => parent.to_path_buf(),
        _ => std::env::current_dir().ok()?,
    };
    let canonical_parent = std::fs::canonicalize(parent).ok()?;
    Some(canonical_parent.join(file_name).to_string_lossy().into_owned())
}

/// Records a scan decision so clawband's chained-script check can skip its
/// own "contents not scanned" ask when it later encounters this exact,
/// unmodified file being executed — see clawband issue tracking the shared
/// receipt format. Best-effort: any I/O failure here must never affect the
/// permission decision already computed above.
fn write_receipt(path: &str, content: &str, decision: &str) {
    let Ok(home) = std::env::var("HOME") else {
        return;
    };
    let dir = format!("{home}/.clawband");
    if std::fs::create_dir_all(&dir).is_err() {
        return;
    }
    // Canonicalize so clawband can compare against its own resolved path
    // without needing to guess treeband's cwd at scan time. The target file
    // itself usually doesn't exist yet at PreToolUse time (Write creates it
    // after we've already decided) — fs::canonicalize requires the full path
    // to exist, so canonicalize the parent dir instead and rejoin the file
    // name. That still resolves any symlinked/relative parent, which is what
    // clawband compares against once the file exists on disk.
    let Some(canonical_path) = canonicalize_target(path) else {
        return;
    };
    let timestamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let receipt = json!({
        "path": canonical_path,
        "hash": fnv1a_hex(content.as_bytes()),
        "decision": decision,
        "timestamp": timestamp
    });
    let receipt_path = format!("{dir}/treeband-receipts.jsonl");
    if let Ok(mut f) = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(&receipt_path)
    {
        use std::io::Write as _;
        let _ = writeln!(f, "{receipt}");
    }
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
