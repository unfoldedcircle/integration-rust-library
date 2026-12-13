## ADDED Requirements

### Requirement: An older Remote gets the next page after a pause
For a Remote that reports neither core 0.88.2 or newer nor firmware 2.15.0 or newer, the
library SHALL send a setup page no sooner than 100 ms after the user's last answer or the
start of the setup. A suffix of a version such as `-bt` SHALL be ignored, and a Remote that
reports no version SHALL count as older. A newer Remote SHALL get the page at once.

#### Scenario: An older Remote
- **WHEN** a Remote with core `0.88.1-bt` and firmware `2.14.3` answers a page and the flow asks the next question at once
- **THEN** the next page is sent 100 ms after the answer

#### Scenario: A newer core
- **WHEN** a Remote with core `0.88.2-bt` answers a page and the flow asks the next question at once
- **THEN** the next page is sent at once
