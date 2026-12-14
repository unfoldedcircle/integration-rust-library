# ADR 0006 — The standard setup flow is a state machine of named steps; an own flow is one asynchronous function

|                |                                                                  |
| -------------- | ---------------------------------------------------------------- |
| **Status**     | Accepted                                                         |
| **Supersedes** | — (none)                                                         |
| **Date**       | 2026-12-14 (first 2026-12-11; changed in place before the first release) |
| **Deciders**   | integration-rust-library maintainers                             |
| **Related**    | changes `setup-flow`, `setup-flow-redesign`                      |

## Context

The setup of a driver is a conversation with the user that spans several messages: a request,
pages the driver sends, answers of the user. The Node.js and Python libraries call one handler
per message. The driver has to remember where in the conversation it is, so every driver has a
step variable, usually in a global, and a chain of `if` or `switch` statements over the step and
the type of the message. Loops ("ask again until the PIN is right") and branches ("discovered
devices or manual entry") are encoded in that state by hand.

Most drivers with devices have the same setup: search or enter an address, choose a device, pair
it, maybe settings, store it; later a menu to add, configure, remove, reset and back up. The
first version of this decision built that standard setup as one asynchronous function with hooks
(`discover`, `pair`, `reconfigure`) that each got the whole setup context. It was hard to tell
which pages came from the library and which from the driver, a hook could show any page, and a
driver could not add one page without writing the whole setup again.

## Decision

**The standard setup flow is a state machine of named steps that the library owns.** Its route
(menu, search, discover, choice, pair, settings pages, action, backup, expert, store) is one
transition function on the `rust-fsm` crate. Every page in it is one of three kinds:

- **Library pages** (menu, search, choice, backup, expert): the library builds, shows and
  checks them; a driver adds fields with builder options.
- **Declared pages** (the driver's settings pages, one or more by name): the driver returns a
  form and applies its values; the library shows it, shows it again on invalid values, and owns
  abort and navigation. The driver has no access to the conversation there.
- **Conversations** (pairing, the driver's own menu actions): an asynchronous function that may
  show pages, because a session with the device spans them. It gets a narrow view of the setup
  that shows pages and nothing else.

The library stores the result, after the last step and only if the setup was not aborted.

**An own setup flow, for a setup that fits no outline, stays one asynchronous function** that
receives a context and returns a result. A question to the user is a call on the context that
is awaited and returns the answer; sequence, branches and loops are ordinary Rust control flow.

In both, the library carries the conversation over the Integration API: it acknowledges
requests, sends pages and progress, turns the result into the final event, and turns an abort
into an error at the next question.

Alternatives considered:

- **A handler per message, as the existing libraries.** Rejected: the driver keeps the step
  state by hand.
- **The standard flow as one asynchronous function with hooks** (the first version of this
  ADR). Rejected: every hook can show any page, so the line between library and driver pages is
  a convention, and an extra page means writing the whole flow.
- **Every page as a step, pairing included.** Rejected: a pairing session with the device lives
  across pages and would have to be moved through the step state by hand.
- **A state machine written by hand or with the `rust-fsm` DSL macro.** Rejected: the crate's
  `StateMachineImpl` trait is enough, and guards such as "settings pages only go forward" read
  better as a `match` than in the macro.

## Consequences

**Positive**

- The route of the standard flow is one function, tested without a socket; every step is named
  in the log and gives its page an id.
- A driver writes only what differs: how a device is found, paired and configured. An extra
  settings page is a name in a list and a form.
- A driver cannot store, skip steps or show pages outside pairing and its own actions.
- Back navigation can be added later as transitions, without changing drivers.
- An own flow still reads top to bottom.

**Negative / costs**

- Two models: declared pages and conversations. The driver author has to know which methods
  are which; the documentation lists the pages of each kind.
- A setup lives in a task for as long as the user takes; a conversation's local variables are
  held that long.
- A setup cannot be resumed after the driver restarts. The Remote starts it again.
- An abort is seen only at the next question or `await`; a conversation that does long work
  between questions is dropped if it does not return within the grace period.
- One more dependency: `rust-fsm` (MIT), without its default features.
