# Design

## Context

Current State Analysis, measured at commit `39f574a` (`feat/device-lifecycle`):

- `setup_driver` and `set_driver_user_data` fall through to "unsupported request" and are
  answered with 501 (`engine/core.rs`, the `Ok(_) | Err(_)` arm of `Core::request`); the
  `abort_driver_setup` event is ignored (`Core::event`).
- A session knows the Remote's API version and language (`RemoteInfo`, `engine/core.rs:91-99`);
  neither is read outside tests.
- Driver code runs outside the engine in lanes (`entity/worker.rs`), started by the handles; the
  engine reaches it through bounded queues and never awaits it (ADR 0002).
- `DriverMetadata` keeps `setup_data_schema` among the unknown keys (`metadata.rs:58-60`).
- 105 unit tests, 55 end-to-end tests.

`uc_api` has the wire types: `SetupDriver`, `IntegrationSetup` (`input_values` | `confirm`),
`DriverSetupChange`, `RequireUserAction`, `SettingsPage`, `ConfirmationPage` and the field types.

## Goals / Non-Goals

**Goals:**

- A setup reads top to bottom as one function; the compiler keeps the state.
- A driver cannot get the protocol wrong: no message ids, no event ordering, no version checks.
- Aborts reach driver code as an ordinary error at its next question.

**Non-Goals:**

- A prescribed sequence of steps (discovery, selection, …): `device-helpers` builds one on top.
- A timeout for the whole setup: the Remote aborts a setup it gives up on.

## Decisions

### Public API (`ucr_integration::setup`)

```rust
pub trait SetupFlow: Send + Sync + 'static {
    fn run(&self, ctx: SetupContext) -> impl Future<Output = Result<(), SetupError>> + Send;
}
// Also implemented for `Fn(SetupContext) -> impl Future<Output = Result<(), SetupError>> + Send`.

pub struct SetupContext { /* the request, the way to the engine, the answers */ }
impl SetupContext {
    pub fn reconfigure(&self) -> bool;
    pub fn language(&self) -> Option<&str>;
    pub fn values(&self) -> &InputValues;                 // of the first page (driver metadata)
    pub async fn ask(&mut self, form: Form) -> Result<InputValues, SetupError>;
    pub async fn ask_again(&mut self, form: Form, message: impl Into<Text>) -> Result<InputValues, SetupError>;
    pub async fn confirm(&mut self, confirmation: Confirmation) -> Result<(), SetupError>;
}

pub struct Form;            // Form::new(title).field(Field::text("address", "IP address"))
pub struct Field;           // Field::text / password / textarea -> TextField;  Field::number -> NumberField;
                            // Field::dropdown -> DropdownField;  Field::checkbox / label -> Field
pub struct TextField;       // .value(..), .pattern(regex)
pub struct NumberField;     // .min(..), .max(..), .steps(..), .decimals(..), .unit(..)
pub struct DropdownField;   // .selected(id)
pub struct Confirmation;    // Confirmation::new(title).message(..).image(base64).footer(..)

pub struct InputValues;     // .get(id) -> Option<&str>, .text(id) -> Result<&str, SetupError>,
                            // .parse::<T>(id) -> Result<T, SetupError>, .checked(id) -> bool, .iter()

pub struct SetupError;      // SetupError::not_found(msg), ::connection_refused(msg), ::authorization(msg),
                            // ::timeout(msg), ::invalid_input(msg), ::already_configured(), ::not_supported(),
                            // ::aborted(), ::other(msg); .kind() -> SetupErrorKind; .message()
#[non_exhaustive] pub enum SetupErrorKind { NotFound, ConnectionRefused, AuthorizationError, Timeout,
    InvalidInput, AlreadyConfigured, NotSupported, Aborted, Other }

impl IntegrationBuilder { pub fn setup(self, flow: impl SetupFlow) -> Self; }
impl DriverMetadata { pub fn with_setup_form(self, form: Form) -> Self; }
```

```rust
async fn setup(mut ctx: SetupContext) -> Result<(), SetupError> {
    let address = ctx.values().text("address")?.to_owned();
    let hub = Hub::connect(&address).await.map_err(|e| SetupError::connection_refused(e.to_string()))?;

    let mut form = Form::new("Pairing").field(Field::number("pin", "PIN shown on the hub", 0));
    let mut input = ctx.ask(form.clone()).await?;
    while !hub.pair(input.parse::<u16>("pin")?).await {
        input = ctx.ask_again(form.clone(), "Wrong PIN").await?;
    }
    ctx.confirm(Confirmation::new("Press the button on the hub")).await?;
    Ok(())
}
```

Additive. `SetupError` is a struct with a kind and an optional message in several languages,
because every code can carry a message (`error_message`) and the list of codes grows.
`From<crate::Error>` lets a flow use `?` on handle calls.

Alternatives considered: a `Step` trait with one implementation per page and a runner (rejected:
it is the hand-written state machine again, with the state spread over types; branches and loops
need a graph description); a builder of declarative steps (rejected: cannot express a loop until
the PIN is right without callbacks). An async function is the state machine, written by the
compiler.

### Who does what

```
Remote ─setup_driver─▶ Core ─Effect::StartSetup─▶ engine ─spawns─▶ flow task (driver code)
Remote ◀─result 200, progress─┘                                      │ ctx.ask(form)
Remote ◀─driver_setup_change(WAIT_USER_ACTION)── Core ◀─Input::SetupPage── engine queue ◀┘
Remote ─set_driver_user_data─▶ Core ─Effect::SetupReply─▶ engine ─reply queue (1)─▶ ctx.ask returns
                              Core ◀─Input::SetupFinished(result)── flow task ends
Remote ◀─driver_setup_change(STOP, OK | ERROR)─┘
```

- `Core` holds `setup: Option<{ id, conn, waiting: Option<Input | Confirmation> }>`: one setup
  per driver. Each setup has an id, carried by every input and effect, so that messages of a
  flow that was replaced are ignored.
- `Core` decides everything about the wire: acknowledgements, the version gate (`api_version`
  parsed as major.minor; unknown counts as old), whether user data is expected and of the right
  kind, and that nothing is sent for a setup that is not the current one.
- The engine keeps the flow's reply queue and a cancellation token. `Effect::AbortSetup`
  drops the queue (the pending question returns `Aborted`) and cancels the token.
- The flow task wraps the driver's function: it catches a panic, sends
  `Input::SetupProgress` every 10 seconds (the core drops it while a page is shown), and after
  the token is cancelled gives the function 5 seconds to return before it drops it.

### Asking again on older Remotes

The message becomes a label field (`id` `ucr_setup_message`) at the top of the form. The
alternative, failing the setup with the message, loses the user's progress, which is what
`INVALID_INPUT` was added to the API to avoid.

### Bounds

| Bound | Default | When exceeded |
|---|---|---|
| Setups at a time | 1 | `setup_driver` of another Remote is answered with 503 |
| Progress interval | 10 s | — |
| Time for an aborted flow to return | 5 s | the flow's future is dropped |
| Answers waiting for a flow | 1 | cannot be exceeded: the core accepts user data only while a page is shown |

## Risks / Trade-offs

Failure Mode Analysis (message dispatch and ordering, task lifecycle):

- [The flow never returns after an abort] → dropped after 5 seconds; destructors of the flow's
  locals run, code after an `await` does not. Documented on `SetupFlow`.
- [The flow ignores the abort error and asks again] → every later question fails at once.
- [The flow panics] → caught; `STOP`/`ERROR`/`OTHER`; the next setup starts normally.
- [A flow that was replaced sends a page or its result] → ignored by id.
- [The Remote sends user data twice] → the second is answered with 400: no page is shown.
- [A Remote of unknown version gets a code it cannot parse] → unknown counts as old.
- [Setup values are logged] → message tracing redacts `setup_data` and `input_values`
  (ws-server-core); `InputValues` has a `Debug` implementation that prints the ids only.
- [The driver blocks in the flow] → it stalls the flow's task and one runtime thread; the Remote
  eventually aborts. Not detectable by the library.

Trade-offs:

- One setup per driver, not per Remote: a second Remote waits. Setup changes the driver's
  configuration, which is one per driver.
- No `START` event: the specification lists it, the existing drivers and wrappers never send
  it, and the Remote shows progress from the first `SETUP` event.

## Migration Plan

Nothing to migrate: `setup_driver` was answered as unsupported. Verification target: unit
tests of the core (input → effects, including the version gate) and of the builders' JSON
against the examples of the specification; end-to-end tests with the Remote simulator, which
gets a setting for the API version it reports. Default features.

## Open Questions

None.
