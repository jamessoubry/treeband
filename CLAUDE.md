# treeband — Claude Code Context

## What this is

A `PreToolUse` hook for `Write`/`Edit`/`MultiEdit` that parses the content being written with tree-sitter and matches AST *structure*, not text — [clawband](https://github.com/jamessoubry/clawband)'s sibling for file content, since clawband only scans shell commands. See `docs/prior-art.md` for why this exists alongside ast-grep, code-graph-mcp, LiuHe, and clawband itself — none of them combine mandatory enforcement with real AST parsing for file content.

James is direct, pragmatic, cost-conscious. UK-based. No filler.

---

## Architecture

- Rust, `tree-sitter` linked as a crate dependency directly in the binary — **not** routed through an external MCP server. Every `Write`/`Edit`/`MultiEdit` call is synchronous and blocking, so it has to stay fast: ~14ms per invocation measured on the Rock 5C.
- Reads Claude Code's `PreToolUse` hook JSON on stdin, writes an `allow`/`ask` decision as JSON on stdout — same contract clawband uses.
- **Fails open** on unsupported languages (clawband's regex protection still applies).
- **Fails closed** (`ask`, never silent `allow`) on malformed input or unreadable stdin.

## Cross-project dependency: clawband

clawband and treeband share a receipt format so clawband's "write-then-execute" check (`echo "..." > run.sh && bash run.sh`) can skip its own redundant ask when treeband already scanned that exact, unmodified file:

- treeband writes `~/.clawband/treeband-receipts.jsonl` — one JSON line per scan: `{path, hash, decision, timestamp}` (`path` canonicalized, `hash` is FNV-1a of the content, **not** cryptographic — good enough for "has this file changed since we scanned it", not a security boundary on its own).
- The FNV-1a implementation is intentionally duplicated in both repos rather than shared as a crate dependency, to keep each binary dependency-light. If you change the hash function in one, change it in the other — they must compute identical output for identical bytes.
- Coordinate any format change with the `claude-clawband` session — check `~/clawband-work` for its side of the integration before assuming this repo owns the contract alone.

## Testing

`tests/cli.rs` spawns the built binary and feeds it real hook JSON on stdin — same pattern as clawband's own `tests/cli.rs`. Receipt-writing tests use a `tempfile::tempdir()` as a controlled `HOME` so they never touch the real `~/.clawband/treeband-receipts.jsonl` on the dev machine — always use `run_with_home`, not `run`, for anything that writes a receipt.

```bash
cargo test --release
```

## Rule set

`rules_for()` in `src/main.rs` is the whole rule catalog — currently one rule (`dynamic-eval`) across 4 languages (Rust has none yet). Each rule is a tree-sitter query string, not a regex. When adding a rule, add the matching false-positive-avoidance test (comment/string-literal case) alongside the true-positive test — that contrast is the entire reason this project exists over a regex approach.

## Persistent memory (ICM)

This project uses [ICM](https://github.com/rtk-ai/icm) for persistent memory across sessions. Recall before starting work (`icm recall "query"`), store on: error resolved, architecture decision, user preference discovered, significant task completed. See `~/.claude/memory.md` for full ICM conventions (ported to every project on this host).

@~/.claude/memory.md
