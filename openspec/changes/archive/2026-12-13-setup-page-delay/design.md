# Design

## Context

Current State Analysis, measured at commit `3006c77` (`main`), paths relative to
`crates/ucr-integration/`:

- The engine asks every Remote for `get_version` at the start of a session and keeps only
  `api` of the answer (`src/engine/core.rs:1497-1506`); `core` is logged, `os` is ignored.
- `api_at_least` (`src/engine/core.rs:703`) compares the API version by major and minor.
- `setup_request` (`src/engine/core.rs:789`) builds the `SetupRequest` that starts the flow.
- `SetupContext::show` (`src/setup/mod.rs:263`) sends a page to the engine at once, and the
  engine sends it to the Remote at once (`src/engine/core.rs:830-870`).
- The simulator reports `core` and `os` as `2.9.0` (`crates/ucr-integration-testing/src/lib.rs:544`).

The Remote reports versions such as `"core": "0.88.1-bt"` and `"os": "2.14.3"`.

## Goals / Non-Goals

**Goals:** an older Remote never gets a page too fast after an answer; a newer one is not
slowed down.

**Non-Goals:** a setting to change the delay; a delay for any other message.

## Decisions

### The engine decides, the flow waits

The engine knows the Remote, so it puts the delay into the `SetupRequest` when the setup
starts: `SETUP_PAGE_DELAY` (100 ms) or zero. The version answer comes at the start of the
session, long before a user starts a setup.

The flow context waits before it sends the page to the engine, until the delay has passed
since it received the last answer or since the setup started. Waiting in the engine instead
would need a timer and would let a page overtake messages the flow sends after it, such as
the end of the setup; in the flow, the order stays as the flow wrote it. Measuring from the
answer, not from the page, means a flow that works longer than 100 ms after an answer sends
its page at once.

### The result waits too, and every answer starts the wait

Added after the review of the first pull request. The result of the setup (state `OK` or
`ERROR`) follows the last answer as a page would; the web configurator of an older Remote
may miss it in the same way, so the task that reports the result waits as well. The time of
the last answer is shared between the context and that task (`Pace`).

An answer to a page the flow gave up is dropped, but the user did answer, and the Remote
moved on: it starts the wait like any answer. For an answer that was waiting in the queue,
the time is when the flow found it, which can only make the wait longer.

### Version comparison

`release_at_least(version, [major, minor, patch])` takes the part before the first `-` or `+`,
reads up to three numbers (a missing one is 0), and compares them. A version that is missing
or cannot be read counts as older, so the Remote gets the delay: waiting is always safe.
"Core 0.88.2 or newer, or firmware 2.15.0 or newer": both releases carry the fix of the web
configurator.

## Risks / Trade-offs

- [A Remote reports neither version, or a format the library does not read] → it gets the
  delay; the setup is 100 ms slower per page, nothing breaks.
- [A flow gives up a question while it waits for the delay] → the page is not sent; the next
  question waits from the same answer and is sent as usual.
- [The setup is aborted during the wait] → the page goes to an engine that no longer shows
  the setup and is dropped, as before.

## Migration Plan

None: no public API change; drivers get the delay with the update.

## Open Questions

None.
