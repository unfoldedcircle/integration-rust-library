# Design

## Context

Current State Analysis, measured at commit `06239a8` (`main`), paths relative to
`crates/ucr-integration/`:

- `transport::accept` (`src/transport.rs:92-133`) spawns a task for each accepted connection;
  nothing limits how many. A handshake has 10 seconds (`HANDSHAKE_TIMEOUT`, `:35`).
- `Core::handle` resets `Session::malformed` for a text message (`src/engine/core.rs:616`); a voice
  frame (`:742-745`) does not.
- `trace::redacted` (`src/protocol/trace.rs:32-89`) hides the secret keys, the setup values, the
  text fields of a setup page and cookie values. Its property tests (`:236-296`) take their
  secrets from a short list.
- `avahi::Services::line`, `unescape_bytes` and `txt_record` (`src/discovery/avahi.rs:160-275`)
  have example tests only.

## Goals / Non-Goals

**Goals:** a bounded number of connections; the malformed count as the spec says; property tests
that cover every secret and the network parser.

**Non-Goals:** `cargo-fuzz` targets, a round-trip property and a broader `Core::handle` property
(later, once the engine is stable, in a scheduled job, not in pull request CI); a close code 1007
for invalid UTF-8; counting unknown binary frames as malformed (a newer Remote's messages).

## Decisions

### One limit for all connections

A semaphore shared by all listeners has one permit per connection. The accept loop takes a permit
before it spawns the connection task, and the task holds it until it ends, so a connection in its
handshake counts. Without a permit the stream is dropped at once. A flag logs a warning when the
driver starts to refuse and an info line when it accepts again, so a flood does not flood the log.

The default of 10 leaves room for several Remotes and reconnects whose old connection is not
detected as gone yet, and is far below the descriptor limit. A client that holds 10 handshakes
blocks new connections for at most the 10 seconds of a handshake, unless it keeps opening new
ones; preferring authenticated connections was considered and left out as more complex for
little gain.

### Reset on a voice frame

A voice frame the transport passes to the engine is a well-formed message, whatever session it
names. A frame of a newer Remote that the transport ignores is not passed on and changes nothing.

### Property tests with their own lists

The tests name the secret keys, the setup keys and the text fields themselves instead of using
the constants of the redaction, so a key missing in the redaction is not missing in the test as
well. A check walks the redacted output and requires `***` at every secret place.

## Verification

- An integration test with a limit of 2: a Remote and a pending handshake fill it, a third
  connection fails, the Remote is still served, a freed place is taken. `bind` rejects 0.
- A core test: 9 malformed messages, a voice frame, 9 malformed messages: no close.
- The redaction properties fail when `textarea` is taken out of the redaction's text fields.
- The avahi property with free and structured lines.
