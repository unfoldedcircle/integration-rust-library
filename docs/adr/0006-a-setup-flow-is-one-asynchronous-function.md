# ADR 0006 — A setup flow is one asynchronous function

|                |                                                                  |
| -------------- | ---------------------------------------------------------------- |
| **Status**     | Accepted                                                         |
| **Supersedes** | — (none)                                                         |
| **Date**       | 2026-12-11                                                       |
| **Deciders**   | integration-rust-library maintainers                             |
| **Related**    | change `setup-flow`                                              |

## Context

The setup of a driver is a conversation with the user that spans several messages: a request,
pages the driver sends, answers of the user. The Node.js and Python libraries call one handler
per message. The driver has to remember where in the conversation it is, so every driver has a
step variable, usually in a global, and a chain of `if` or `switch` statements over the step and
the type of the message. Loops ("ask again until the PIN is right") and branches ("discovered
devices or manual entry") are encoded in that state by hand.

## Decision

A setup flow is **one asynchronous function** that receives a context and returns a result.
A question to the user is a call on the context that is awaited and returns the answer.
Sequence, branches and loops are ordinary Rust control flow; the position in the conversation is
the position in the function, kept by the compiler.

The library carries the conversation over the Integration API: it acknowledges requests, sends
pages and progress, turns the function's result into the final event, and turns an abort into an
error at the function's next question.

Standard sequences of steps are built on top of this as ordinary functions, not as a second
mechanism.

Alternatives considered:

- **A handler per message, as the existing libraries.** Rejected for the reasons above.
- **A `Step` trait and a runner.** Rejected: the state machine is still written by hand, with
  its state spread over types.
- **Declarative steps configured with a builder.** Rejected: loops and data-dependent branches
  need callbacks, which brings back the handler per message.

## Consequences

**Positive**

- A setup reads top to bottom and can be reviewed without reconstructing a state machine.
- No step state to keep, reset or get out of sync after an abort.
- Helpers for common sequences are plain functions that take the context.

**Negative / costs**

- A setup lives in a task for as long as the user takes; its local variables are held that
  long.
- A flow cannot be resumed after the driver restarts. The Remote starts the setup again.
- An abort is seen only at the next question or `await`; a flow that does long work between
  questions is dropped if it does not return within the grace period.
