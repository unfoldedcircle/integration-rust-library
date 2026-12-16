# Spec Delta

## ADDED Requirements

### Requirement: The size of the artwork cache follows the environment
The maximum size of the artwork cache SHALL be the value of `UC_ARTWORK_CACHE_SIZE_MB`, in units of
1,000,000 bytes, `0` for no cache on disk. It SHALL override a size the driver sets in code, which
overrides the default of 100 MB. A value that is not a whole number SHALL fail the start of the driver
with an error that names the variable.

#### Scenario: Limited by the Remote
- **WHEN** a driver that sets 200 MB in code is started with `UC_ARTWORK_CACHE_SIZE_MB=20`
- **THEN** its cached images take at most 20 MB

#### Scenario: An invalid size
- **WHEN** a driver is started with `UC_ARTWORK_CACHE_SIZE_MB=lots`
- **THEN** starting fails with an error that names `UC_ARTWORK_CACHE_SIZE_MB`

### Requirement: The base of artwork URLs follows the environment
The base of the artwork URLs SHALL be the value of `UC_ARTWORK_BASE_URL`, which SHALL override a base the
driver sets in code. When neither is set, each Remote gets URLs with the address it is connected to. A
value that is not a usable base SHALL fail the start of the driver with an error that names the
variable.

#### Scenario: Set for a container
- **WHEN** a driver that sets no base in code is started with `UC_ARTWORK_BASE_URL=http://192.0.2.10:8080`
- **THEN** Remotes receive artwork URLs that start with `http://192.0.2.10:8080/`

#### Scenario: An invalid base
- **WHEN** a driver is started with `UC_ARTWORK_BASE_URL=ftp://192.0.2.10`
- **THEN** starting fails with an error that names `UC_ARTWORK_BASE_URL`
