# setup-testing Specification

## Purpose

Lets a driver test its setup code without a Remote: with scripted answers in a unit test, or
end to end with the setup session of the Remote simulator.

## Requirements

### Requirement: A setup can be scripted without a Remote
With the feature `testing`, a driver's test SHALL be able to run its setup code against a script
instead of a Remote: each page the code shows SHALL be answered by the next answer of the script,
named by the page id or the English title, and recorded with its id, title, fields and error. A
page the script does not expect, or one after its last answer, SHALL fail the test with the page.

#### Scenario: A wrong PIN
- **WHEN** a script answers the PIN page with a wrong and then the right PIN, and `pair` asks again after the wrong one
- **THEN** `pair` returns the device, and the script recorded the page twice, the second time with the error

#### Scenario: An unexpected page
- **WHEN** the code shows a page the script does not expect next
- **THEN** the test fails with the page that was shown

### Requirement: A script can confirm, decline, wait and abort
A script SHALL be able to continue or decline a confirmation page, let a page of `wait_for` wait
for its work, and abort the setup on a page, which SHALL fail the question as aborted and fire the
abort signal.

#### Scenario: An abort
- **WHEN** the script aborts the setup on the pairing page
- **THEN** the question fails as aborted and the abort signal of the setup fires

### Requirement: The simulator runs a setup as a session
The simulator SHALL start a setup of the driver and return a session that gives the next page or
the result, passing over progress reports, checks a page by its English title, and answers,
confirms, declines or aborts.

#### Scenario: A setup to the end
- **WHEN** a test starts a setup, answers the pages it expects and confirms the last one
- **THEN** the session returns the result `Completed`
