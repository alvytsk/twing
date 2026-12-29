# Spec Delta

## ADDED Requirements

### Requirement: DRV-007 Verified mode changes
The driver SHALL report success only after the firmware reports the requested mode. It SHALL send no write if that mode is already set, and at most one write otherwise. If the current mode cannot be read, it MUST NOT write.

#### Scenario: Accepted mode
- **WHEN** root writes `quiet` and the firmware changes to it
- **THEN** the write succeeds and the file reads `quiet`

#### Scenario: Refused mode
- **WHEN** the firmware echoes the requested mode in its reply but keeps the old one
- **THEN** the write fails and the file reads the old mode

#### Scenario: Same mode
- **WHEN** the mode is Auto and root writes `auto`
- **THEN** the write succeeds and no firmware write is sent

#### Scenario: Unreadable mode
- **WHEN** the current mode cannot be read and root writes a mode
- **THEN** the write fails and no firmware write is sent

### Requirement: DRV-017 Mode names
The driver SHALL offer the modes `eco`, `quiet`, `auto`, `turbo` and `full-speed` by name and list them in a separate file. Any other input MUST be rejected without a firmware write. A mode code the driver does not know MUST NOT be presented as a name.

#### Scenario: Unknown name
- **WHEN** root writes `balance` or a number
- **THEN** the write fails and the mode is unchanged

#### Scenario: Unknown code
- **WHEN** the firmware reports a code outside the five modes
- **THEN** reading the mode fails with "no data available" and the diagnostic value shows the code

## MODIFIED Requirements

### Requirement: DRV-002 Command allowlist
The driver SHALL send only these firmware commands: reads of the performance mode (`0x08`), charge limit code (`0x10`, `0x02`) and adapter watts (`0x10`, `0x06`); a write of the charge limit (`0x10`, `0x02`) with code 0, 1, 5, 6, 7 or 8; and a write of the performance mode (`0x08`) with code `0x02`, `0x03`, `0x04`, `0x09` or `0x0A`. It MUST NOT accept a caller-supplied command or buffer.

#### Scenario: Any use of the driver
- **WHEN** every interface the driver exposes is read and written
- **THEN** only the listed commands reach the firmware

#### Scenario: No raw access
- **WHEN** the driver is attached
- **THEN** it provides no device node and no file that accepts a command or buffer

### Requirement: DRV-009 No unrequested changes
Loading, reading and unloading the driver SHALL leave the charge limit and performance mode unchanged. Each SHALL be changed by the driver only when root writes it.

#### Scenario: Load and unload
- **WHEN** the module is loaded, read and unloaded
- **THEN** the limit code and mode match the values from before loading, and all its files are gone

#### Scenario: Unload after a change
- **WHEN** root sets a limit or a mode and unloads the module
- **THEN** the module does not change it back

### Requirement: DRV-010 Restricted interfaces
Only root SHALL be able to write the charge limit and the performance mode. Every other file the driver exposes SHALL reject writes, including from root. Diagnostic values SHALL be readable by root only.

#### Scenario: Root writes a limit
- **WHEN** root writes a supported level to `charge_control_end_threshold`
- **THEN** the write is accepted, while writes to diagnostic files still fail

#### Scenario: User writes a limit
- **WHEN** an unprivileged user writes to `charge_control_end_threshold`
- **THEN** access is denied and the limit is unchanged

#### Scenario: User writes a mode
- **WHEN** an unprivileged user writes to `performance_mode`
- **THEN** access is denied and the mode is unchanged

#### Scenario: User reads diagnostics
- **WHEN** an unprivileged user reads a diagnostic value
- **THEN** access is denied

### Requirement: DRV-015 No power profile
The driver SHALL NOT register a platform profile, so that system power management does not change the firmware mode through it.

#### Scenario: Existing power management
- **WHEN** the driver is attached
- **THEN** the set of platform profile handlers is the same as before loading

#### Scenario: System profile changes
- **WHEN** `tuned` switches its profile
- **THEN** the driver sends no firmware write
