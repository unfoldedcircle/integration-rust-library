# ADR 0001 — Adopt OpenSpec (`spec-driven-with-adr`) as the spec-driven workflow

|                |                                                        |
| -------------- | ------------------------------------------------------ |
| **Status**     | Accepted                                               |
| **Supersedes** | — (none)                                               |
| **Date**       | 2026-12-11                                             |
| **Deciders**   | integration-rust-library maintainers                   |
| **Related**    | [docs/workflow.md](../workflow.md), [openspec/README.md](../../openspec/README.md) |

## Context

This library is written from scratch, largely with coding agents, and its public API is what
driver developers and their agents build on. Two things have to survive the conversation in which
they were worked out: what the library is specified to do, and why it is built the way it is.
Without a fixed place for either, behaviour is only described by the code, and a decision is lost
once the change that made it has merged.

remote-ui already plans its work with OpenSpec and the `spec-driven-with-adr` schema, so
maintainers and agents know the workflow.

## Decision

Adopt **OpenSpec** with the community **`spec-driven-with-adr`** schema, as remote-ui does.

1. **Behaviour lives in `openspec/`.** A unit of work is a _change_,
   `openspec/changes/<kebab-slug>/`, with `proposal.md`, `specs/<capability>/spec.md`, `design.md`,
   `adr.md` and `tasks.md`. Once its pull request has merged, the change is archived, which merges
   its requirements into the living specs under `openspec/specs/`.
2. **The schema is a copy in the repository**, `openspec/schemas/spec-driven-with-adr/`, so the
   workflow is pinned and reviewable. One local edit: ADRs are written to `docs/adr/`, where the
   community schema writes `<repo>/adr/`.
3. **The CLI version is pinned**, to 2.3.0 at adoption. Every command names it, a workflow checks
   that, and a new release is adopted on purpose as [openspec/README.md](../../openspec/README.md)
   describes. remote-ui pins 1.14.1 at this time; the workflow and the artifacts are the same,
   the agent skills are installed differently (2.x has no `/opsx:*` commands).
4. **Project conventions are in `openspec/config.yaml`**, which the CLI injects into every
   artifact: the public API as the product, bounds and failure modes, the verification lines CI
   runs, ask-first dependencies.
5. **Durable decisions are ADRs** at `docs/adr/NNNN-kebab-title.md`, immutable once accepted. A
   decision is revisited by a new ADR whose `Supersedes` field names the old one.

Alternatives considered:

- **No written workflow, design notes in pull requests.** Rejected: neither the specified
  behaviour nor the reasons for a decision can be found later, and an agent starting a new session
  has nothing to build against.
- **The built-in `spec-driven` schema.** Rejected: it has no ADR step, so durable decisions would
  stay inside individual changes.
- **OpenSpec 1.14.1, as remote-ui pins.** Rejected for a new repository: it would start
  on a release that is already superseded, and adopting 2.x later costs the same re-sync.

## Consequences

**Positive**

- One home for behaviour (`openspec/specs/`), one for work in flight (`openspec/changes/`), one
  for decisions (`docs/adr/`).
- The same workflow as remote-ui.
- Conventions reach every author, human or agent, through `config.yaml`, and
  `openspec validate --strict` checks the structure in CI.

**Negative / costs**

- Authoring needs Node 22.20 or newer and the OpenSpec CLI. Reading needs nothing.
- Each developer installs the skills for their own coding agent
  (`openspec init --tools <tool>`); they are not tracked.
- The schema copy is re-synced by hand when a new OpenSpec release is adopted.
- This repository is on another OpenSpec major version than remote-ui until it adopts 2.x.
- Five artifacts are more than a trivial fix needs. A trivial fix needs no change, and a small
  change keeps `design.md` and `adr.md` short.
