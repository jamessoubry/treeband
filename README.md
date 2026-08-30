<p align="center">
  <img src="assets/logo.png" alt="treeband" width="420">
</p>

# treeband

A tree-sitter AST guard for Claude Code's `Write`/`Edit`/`MultiEdit` hooks — [clawband](https://github.com/jamessoubry/clawband)'s sibling for *what gets written into files*, not *what commands get run*.

## Why

clawband scans shell commands via regex before they run. That works well for commands — but it has no coverage at all for the content of a file being written, and a regex-only approach to code content specifically has a real weakness: it can't tell `eval(x)` the function call from `eval(x)` inside a comment or a string literal, so it either misses real cases or false-positives on harmless ones.

treeband parses the actual content being written with [tree-sitter](https://tree-sitter.github.io/) and matches *structure*, not text — a rule for "a real call to `eval`" only matches an actual call expression in the AST, never a comment or a string that happens to contain the same characters.

```
// treeband: ignored — this is a comment, not code
const msg = "eval(x) is dangerous"; // treeband: ignored — this is a string literal
result = eval(userInput); // treeband: flagged — this is a real call expression
```

## How it works

Registered as a `PreToolUse` hook on `Write|Edit|MultiEdit`, same event clawband already listens to. Reads the hook's JSON on stdin, detects the target language from the file extension, parses the content being written, runs a set of tree-sitter queries against the AST, and returns an `allow`/`ask` decision as JSON on stdout — the same contract Claude Code hooks already use.

Unsupported languages **fail open** — treeband augments clawband's existing text-based protections, it doesn't replace them. If treeband doesn't understand a language yet, clawband's own checks still apply.

## Performance

~14ms per invocation (release build, warm), measured on a Rock 5C (ARM64 SBC) — faster than existing Node.js-based Claude Code hooks in this space (~34–38ms median, per [karanb192/claude-code-hooks](https://github.com/karanb192/claude-code-hooks)'s own published benchmarks). Fast enough to sit on every single edit without being noticeable.

See [docs/prior-art.md](docs/prior-art.md) for the actual competitive check — ast-grep, code-graph-mcp, budget-aware-mcp, LiuHe, grit, karanb192/claude-code-hooks — and why treeband exists anyway.

## Status

Early — v0.1 ships one real rule (`dynamic-eval`: flags `eval()`/`Function()` in JS/TS, `eval()`/`exec()` in Python) across 4 languages (Rust, Python, JavaScript, TypeScript) as a proof of the mechanism, not a complete rule set yet.

## Install

```bash
cargo build --release
```

Wire into `.claude/settings.json` or a project's `.mcp.json`-adjacent hooks block:

```json
{
  "hooks": {
    "PreToolUse": [
      {
        "matcher": "Write|Edit|MultiEdit",
        "hooks": [{ "type": "command", "command": "/path/to/target/release/treeband" }]
      }
    ]
  }
}
```

## License

Apache-2.0
