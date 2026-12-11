# Design

## Context

Current State Analysis, measured at commit `6844e57` (`feat/voice-streaming`):

- `entity/mod.rs` defines the sealed `EntityKind` with `Command`, `Update`, `parse_command` and
  `attributes`, and `Entity<K>` with the common setters.
- Three typed kinds exist: `switch.rs` (197 lines with tests), `button.rs`, `voice_assistant.rs`;
  `raw.rs` covers the rest. Each kind maps its own enums to the `uc_api` name enums by hand.
- `parse_command` gets the command id and the parameters as a JSON map; no kind reads
  parameters yet.
- `VoiceAssistant` has `Command = Infallible`; `IntegrationHandle::add_entity` requires a
  `CommandHandler<K>` for every kind.
- 182 unit tests, 84 end-to-end tests.

## Goals / Non-Goals

**Goals:**

- The six kinds follow one pattern, the one of `Switch`, so that the next kinds are routine.
- Parameter checks in one place.

**Non-Goals:**

- A derive macro or generated code for kinds: six hand-written files are easier to read and to
  document than a macro that covers their differences.
- Features the Integration API marks as not available yet.

## Decisions

### Public API (per kind, in `ucr_integration::entity`)

```rust
pub struct Light;                    // Light::entity(id, name) -> Entity<Light>
impl Entity<Light> { with_features(..), with_color_temperature_steps(u8) }
pub enum LightFeature { OnOff, Toggle, Dim, Color, ColorTemperature }
pub enum LightState { On, Off, Unavailable, Unknown }
pub struct LightUpdate;              // .state(..).brightness(u8).hue(u16).saturation(u8).color_temperature(u8)
pub enum LightCommand { On { brightness: Option<u8>, hue: Option<u16>, saturation: Option<u8>,
                             color_temperature: Option<u8> }, Off, Toggle }

pub struct Sensor;                   // no commands; device class, unit and decimals as options
pub struct SensorUpdate;             // .state(..).value(21.5 | "text").no_value().unit("°C")
pub struct Cover;                    // CoverCommand { Open, Close, Stop, Position(u8) }
pub struct Climate;                  // ClimateCommand { On, Off, HvacMode(HvacMode), TargetTemperature(f64) }
pub struct Select;                   // SelectCommand { Option(String), First, Last, Next { cycle }, Previous { cycle } }
pub struct Number;                   // NumberCommand { SetValue { value, duration }, Increment { step }, Decrement { step } }

pub struct NoCommands;               // impl CommandHandler<K> for every K whose Command is Infallible
```

```rust
handle.add_entity(
    Sensor::entity("sensor.outside", "Outside")
        .with_device_class(SensorDeviceClass::Temperature)
        .with_attributes(SensorUpdate::new().state(SensorState::On).value(21.5)),
    NoCommands,
).await?;
```

Additive. Command enums and their struct variants are `#[non_exhaustive]`, so that a parameter
the Integration API adds later does not break drivers.

`NoCommands` is a type of the library and not `()`: an implementation for `()` next to the one
for closures depends on a coherence rule about `()` and `Fn`, and reads worse at the call site.

### Parameters

`entity/params.rs`: a wrapper around the parameter map with `integer(name, range)`,
`number(name)`, `text(name)`, `flag(name)` and their `required_` forms. A wrong type, a value
out of range or a missing required parameter becomes `CommandError::BadRequest` with the name of
the parameter. Parameters a kind does not know are ignored, as a newer Remote may send more.

### Names

Feature, command, attribute and option names come from the `uc_api` name enums; state values
and device classes that `uc_api` does not have as enums are literals next to the type they
belong to.

## Risks / Trade-offs

- [The names drift from the Integration API] → one unit test per kind compares the definition,
  every update and every command with the documented JSON.
- [A Remote sends a number as a float where an integer is documented, e.g. `brightness: 128.0`]
  → accepted if it is a whole number in range.
- [A new command of a kind is added by a Remote] → answered with 501 until the kind knows it;
  the `Raw` kind remains for a driver that cannot wait.

## Migration Plan

Nothing to migrate; `Raw` entities keep working. Verification target: unit tests per kind and
for the parameter helper; one end-to-end test with a light and a sensor through the Remote
simulator. Default features.

## Open Questions

None.
