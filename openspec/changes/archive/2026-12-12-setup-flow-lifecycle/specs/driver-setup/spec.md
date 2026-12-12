# Spec Delta

## MODIFIED Requirements

### Requirement: One setup runs at a time
While a setup of one Remote runs, the driver SHALL answer `setup_driver` of another Remote
with `result` code 503. `setup_driver` from the Remote whose setup runs SHALL abort that setup
and start a new one. The flow of a new setup SHALL start only after the flow of the setup
before it has returned or was stopped; the Remote SHALL receive the answer to `setup_driver`
and the progress at once.

#### Scenario: A second Remote starts a setup
- **WHEN** a setup of one Remote is waiting for input and another Remote sends `setup_driver`
- **THEN** the second Remote receives `result` with code 503 and the first setup continues

#### Scenario: A setup started over while the old flow ends
- **WHEN** a Remote aborts a setup whose flow keeps working, and sends `setup_driver` again
- **THEN** the new flow starts after the old flow returned, and never while it runs

## ADDED Requirements

### Requirement: A setup ends after a timeout
The driver SHALL end a setup that has not ended within the setup timeout, 300 seconds unless
the driver or the environment sets another. It SHALL send the Remote state `ERROR` with error
`TIMEOUT` and end the flow as on an abort. A timeout of zero SHALL mean no timeout.

#### Scenario: The user walks away
- **WHEN** a setup waits for input longer than the setup timeout
- **THEN** the Remote receives `driver_setup_change` with state `ERROR` and error `TIMEOUT`, and the flow's question fails as aborted

#### Scenario: No timeout
- **WHEN** the setup timeout is zero
- **THEN** a setup is never ended by the driver for its duration
