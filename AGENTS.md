# Repository Guidelines for Agents

This document provides project-specific guidance for AI agents and human developers working on the Rust wrapper for the UC Integration API.
CLAUDE.md symlinks to AGENTS.md; edit AGENTS.md only.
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
- Edit an accepted ADR; supersede it with a new one instead.

---

## Specification workflow

Non-trivial work is planned as an **OpenSpec change** under
[`openspec/changes/<slug>/`](openspec/README.md) before it is implemented. Read
[docs/workflow.md](docs/workflow.md) before creating one.

- **Implementing a change:** read its `proposal.md`, `design.md`, `specs/**/spec.md`, `adr.md` and
  `tasks.md` in full first, and the ADRs in [docs/adr/](docs/adr/README.md). Work through `tasks.md`
  in order and do not exceed its scope. Re-verify every `file:line` reference in `design.md`
  against the current source.
- **Blocked?** If an Open Question in `design.md` blocks you, or an approval a task needs is
  missing, stop and surface it. Fix the change's artifacts in the same pull request instead of
  coding around them.
- **Do not archive a change in its implementation pull request.** Archiving happens after the
  merge to `main`: it merges the requirements into the living specs under `openspec/specs/`.
- **Durable decisions** become new, immutable ADRs in [docs/adr/](docs/adr/README.md). Anything
  narrower belongs in the change's `design.md`.
- **Authoring needs Node 22.20+** and the pinned CLI (`npx @fission-ai/openspec@2.3.0`). The skills
  for a coding agent are installed per developer
  (`npx @fission-ai/openspec@2.3.0 init --tools <tool> --scope project`) and are not tracked.

`openspec/config.yaml` carries the project's conventions and the CLI injects them into every
artifact.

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
