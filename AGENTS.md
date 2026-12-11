# Repository Guidelines for Agents

This document provides project-specific guidance for AI agents and human developers working on the Rust wrapper for the UC Integration API.
AGENTS.md symlinks to CLAUDE.md; edit CLAUDE.md only.
Also read [README.md](README.md) and [CONTRIBUTING.md](CONTRIBUTING.md).

## Rules & Boundaries

### Working with the user

- Do only what was asked; questions get answers, not edits. Be brief (no essays or time estimates). Disagree when wrong; no flattery.
- Commit small logical chunks on a feature branch without asking (never main); push or open a PR only when asked. Once authorized, finish in-scope review fixes and follow-up pushes without per-fix confirmation.
- Keep one feature's work, validation, and preview on one branch/worktree. Flag real risks; once the user decides, act on it.

### Always

- Keep changes small, focused, and traceable to a single feature, bug, or explicit request.
- Match the existing code style and follow Rust best practices.
- Run formatting and unit tests before opening a pull request.

### Ask First

- Introduce new crates and dependencies.
- Large refactors, cross-cutting changes, or introducing new external dependencies.

### Never

- Introduce dependencies using non-compatible licenses.

---

## General Engineering Rules

### Think Before Coding

**Do not assume. Do not hide confusion. Surface tradeoffs.**

Before implementing:

- State your assumptions explicitly. If uncertain, ask.
- If multiple interpretations exist, present them; do not pick silently.
- If a simpler approach exists, say so and propose it.
- If something is unclear, stop, name what is confusing, and ask.

### Simplicity First

**Minimum code that solves the problem. Nothing speculative.**

- No features beyond what was requested.
- No abstractions for single-use code.
- No "flexibility" or "configurability" that was not requested.
- If you wrote 200 lines and it could be 50, rewrite it.

Ask yourself: "Would a senior engineer say this is over-complicated?" If yes, simplify.

### Surgical Changes

**Touch only what you must. Clean up only your own mess.**

When editing existing code:

- Do not "improve" adjacent code, comments, or formatting.
- Do not refactor things that are not broken.
- Match the existing style, even if you would do it differently.
- If you notice unrelated dead code, mention it in the PR; do not delete it unless asked.

When your changes create orphans:

- Remove imports, variables, or functions that **your** changes made unused.
- Do not remove pre-existing dead code unless requested.

The test: every changed line should trace directly to the user's request.
