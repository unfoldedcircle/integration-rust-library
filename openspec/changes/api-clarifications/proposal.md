# Proposal

## Why

The maintainers clarified four points of the Integration API that the analysis of the open
issues (#21, #29, #30) found unclear:

- **Climate `hvac_mode`:** a `HEAT` or `COOL` mode is set "optionally to a set target
  temperature", and the example sends `temperature` with the command. The command table did not
  list it, so the SDK dropped it. The entity documentation gains the parameter.
- **Remote command timing:** the API does not limit `repeat`, `delay` and `hold` on purpose, but
  a Remote stores and sends `repeat` from 0 to 100 and `delay` and `hold` from 0 to 10000 ms. The
  entity documentation gains the ranges; the SDK must use the same limits. It used 1000 and
  60000 ms. The Remote's own check refused only values over 10000; it is being fixed.
- **`pagination.limit` of a browse or search response:** the AsyncAPI says "number of returned
  items", and so does the Remote in its other paginated responses; the media player
  documentation said "effective page size". The Remote's UI does not read the value. The
  documentation is corrected; the SDK echoed the requested page size.
- **Sensor `custom_label`:** the Remote reads it as a plain text, as `custom_unit`; the AsyncAPI
  wrongly referenced a language text, and the entity documentation did not list it. Both are
  corrected; the SDK had no setter.

## What Changes

- `ClimateCommand::HvacMode` becomes `HvacMode { mode, temperature: Option<f64> }`.
- The limits of remote commands become 100 repeats and 10000 ms. A command of a Remote with a
  larger value runs with the limit and a warning, since a Remote whose check fails could send it;
  a button or page of the driver with a larger value is refused, as before.
- The `limit` of the pagination of an answer is the number of items it returns.
- `Entity<Sensor>::with_custom_label`.
- `INTEGRATION_API_VERSION` is 0.20.1, the core-api release with these clarifications.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `entity-kinds`: climate HVAC mode with a temperature; remote timing limits; the sensor's
  custom label.
- `media-player`: the pagination counts the returned items.

## Impact

- Public API: `ClimateCommand::HvacMode` is a struct variant (breaking for handlers that match
  it); `with_custom_label` is added.
- No new crates. The entity documentation changes are prepared in core-api.
