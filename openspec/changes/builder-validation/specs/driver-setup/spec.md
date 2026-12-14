## MODIFIED Requirements

### Requirement: A setup page is sent even with values it cannot carry
A setup page SHALL be sent even when a value of the flow cannot be carried, and the driver SHALL
log a warning for each such value: a number of a number field that is not finite is left out,
its value then being 0, or the nearest limit when 0 is outside the range; a whole number beyond
the 32-bit range is limited to it; an image of a confirmation page over 32768 characters is
left out.

#### Scenario: An image that is too large
- **WHEN** a flow asks for confirmation with an image of 40000 characters
- **THEN** the page is sent without the image and a warning is logged

#### Scenario: A value that is not finite, with 0 out of the range
- **WHEN** a flow asks for a number from 5 to 10 with a value that is not finite
- **THEN** the field is sent with the value 5
