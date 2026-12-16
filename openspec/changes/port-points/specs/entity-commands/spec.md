## ADDED Requirements

### Requirement: A typed command names its command id
Each typed command SHALL return the command id of the Integration API that it is read from; a
simple command SHALL return its name.

#### Scenario: The name of a media player command
- **WHEN** a handler gets the command `play_pause` of a media player
- **THEN** the name of the typed command is `play_pause`
