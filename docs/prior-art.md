# Prior art

treeband exists because of a specific gap found by actually testing what's already out there, not by assuming one existed. This is the record of that check.

## The question

Does anything already combine (a) real AST parsing of code content with (b) mandatory enforcement on `Write`/`Edit` — something an agent can't just skip by not calling a tool?

## What's already out there

### AST/structural tools (real parsing, no enforcement)

**[ast-grep](https://github.com/ast-grep/ast-grep)** — 15.7k stars, mature, actively maintained (pushed daily). Genuine structural search/lint/rewrite via tree-sitter. [ast-grep-mcp](https://github.com/ast-grep/ast-grep-mcp) (454 stars, same maintainers) exposes it over MCP. Excellent tool — but it's something an agent calls voluntarily to search or rewrite code, not something that stands between the agent and a write it's about to make.

**[code-graph-mcp](https://github.com/sdsrss/code-graph-mcp)** — 70 stars, v0.126.2, 100+ releases since March 2026, real tree-sitter parsing (19 languages), impact analysis, call graphs. treeband's own sibling projects (this session set it up for clawband's codebase) rely on it for exploration. Still an MCP toolset — the agent has to choose to query it.

**[budget-aware-mcp](https://github.com/Doorman11991/budget-aware-mcp)** — MIT, token-budget-aware graph retrieval built on CodeGraphContext/codebase-memory-mcp. Same shape: a tool the agent calls, not a gate it can't avoid.

**[wulun811/LiuHe](https://github.com/wulun811/LiuHe)** — the closest technical match found. A Rust tree-sitter daemon (`malong-parse`) behind 44 MCP tools including `edit_sandbox` (pre-write validation), `guard_patterns`, and `security_review`. Genuinely sophisticated (2231 test assertions, 10 languages) for a project created weeks before this check. But every one of those checks is a tool the agent has to decide to invoke. Nothing stops it from just calling `Write` directly and skipping `edit_sandbox` entirely — by design or by a prompt injection talking it out of bothering.

**[grit](https://github.com/rtk-ai/grit)** — AST-level locking for parallel agents editing the same codebase. Solves a coordination problem (merge conflicts across many concurrent agents), not a safety problem. Different domain entirely.

### Enforcement tools (mandatory hooks, but text/regex-based)

**[karanb192/claude-code-hooks](https://github.com/karanb192/claude-code-hooks)** — 491 stars, MIT, 1570 passing tests, formal OWASP LLM Top 10 2026 mapping, written by ArmorCode's Head of AI. This is real, credible, and the most significant thing found in clawband's own space specifically — clawband has 2 stars by comparison. Its `config-guard` hook does the same "guard the guards" self-tampering protection clawband already has. But every guard in the catalog — `block-dangerous-commands`, `protect-secrets`, `protect-tests` — works by matching patterns against text (regex, string matching), the same class of approach as clawband's own `deny.patterns`. None of it parses the AST of what's being written.

**[clawband](https://github.com/jamessoubry/clawband)** itself — the same story. Genuinely fast (single Rust binary, sub-millisecond), mandatory via `PreToolUse`, prompt-injection-proof by running outside the model. But it's regex against `Bash` commands, and it doesn't look at file *content* being written at all.

## The gap

Every AST-capable tool found is optional — the agent has to call it. Every mandatory-enforcement tool found is text-based, not structural. Nobody combines the two for file content specifically.

That distinction is the entire reason clawband itself exists as a hook instead of an MCP tool the agent is asked nicely to use: hooks run outside the model as a separate process, so an agent (rushed, careless, or actively prompt-injected) can't talk its way past them. The same argument applies to code content. A regex check on written code has the same weakness clawband doesn't have on commands — `eval` inside a comment or a string literal reads identically to a real call to a naive text match. Nobody had built the AST-aware version of "can't be skipped."

## Why treeband, specifically

- **Embedded, not an MCP server.** `PreToolUse` fires on every `Write`/`Edit`/`MultiEdit` call, across every project, synchronously. Routing through an external MCP process (the shape every AST tool above uses) adds IPC and, in CodeGraphContext's case measured this session, real latency (194s to index a 40-file project vs. code-graph-mcp's ~1.9s for a similar-sized repo — Python vs. compiled Rust). treeband links `tree-sitter` as a Rust crate directly into the hook binary: parse the one file being written, decide, done. Measured at ~14ms per invocation, warm — faster than karanb192's own published 34-38ms median for their Node.js hooks.
- **Fails open on unsupported languages.** treeband augments clawband's existing text-based coverage, it doesn't replace it. A language treeband doesn't understand yet still gets clawband's regex protection.
- **Fails closed on malformed input.** Same posture clawband takes — a hook that can't parse its own input asks rather than silently allowing.

None of this is a knock on the tools above — ast-grep, code-graph-mcp, and LiuHe are all doing something genuinely useful in a different lane (exploration, context, refactoring). treeband exists for the one lane none of them cover: a check the agent can't opt out of, that actually understands the syntax tree of what it's about to write.
