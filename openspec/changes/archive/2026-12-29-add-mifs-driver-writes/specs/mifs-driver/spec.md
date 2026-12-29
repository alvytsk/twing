# Spec Delta

## ADDED Requirements

### Requirement: DRV-003 Setting the charge limit
The driver SHALL accept whole values from 0 to 100 in `charge_control_end_threshold` and apply the nearest of 40, 50, 60, 70, 80 and 100. A tie SHALL select the lower level. Other values MUST be rejected without a firmware write.

#### Scenario: Supported level
- **WHEN** root writes 70
- **THEN** the limit becomes 70 and the attribute reads 70

#### Scenario: Unsupported level
- **WHEN** root writes 90
- **THEN** the limit becomes 80 and the attribute reads 80

#### Scenario: Out of range
- **WHEN** root writes 101
- **THEN** the write fails and the limit is unchanged

### Requirement: DRV-004 No redundant writes
The driver SHALL send no firmware write when the requested level is below 100 and the firmware already reports it. A request for 100 SHALL always be written, because a reported 100 does not prove that no limit is in effect.

#### Scenario: Same level
- **WHEN** the limit is 60 and root writes 60
- **THEN** the write succeeds and no firmware write is sent

#### Scenario: 100 is reported and requested
- **WHEN** the firmware reports 100 and root writes 100
- **THEN** code 0 is sent once and the result is read back

### Requirement: DRV-005 Verified changes
The driver SHALL report success only after reading the requested level back. It SHALL retry a failed change once and then return an error. If the current limit cannot be read, it MUST NOT write.

#### Scenario: First attempt fails
- **WHEN** the first attempt fails and the second is confirmed
- **THEN** the write succeeds

#### Scenario: Both attempts fail
- **WHEN** neither attempt is confirmed
- **THEN** the write fails and the attribute reports the actual limit

#### Scenario: Read during a change
- **WHEN** a process reads the limit while a change is in progress
- **THEN** it does not receive the intermediate 100

## MODIFIED Requirements

### Requirement: DRV-002 Command allowlist
The driver SHALL send only these firmware commands: reads of the performance mode (`0x08`), charge limit code (`0x10`, `0x02`) and adapter watts (`0x10`, `0x06`), and a write of the charge limit (`0x10`, `0x02`) with code 0, 1, 5, 6, 7 or 8. It MUST NOT accept a caller-supplied command or buffer.

#### Scenario: Any use of the driver
- **WHEN** every interface the driver exposes is read and written
- **THEN** only the listed commands reach the firmware

#### Scenario: No raw access
- **WHEN** the driver is attached
- **THEN** it provides no device node and no file that accepts a command or buffer

### Requirement: DRV-009 No unrequested changes
Loading, reading and unloading the driver SHALL leave the charge limit and performance mode unchanged. The limit SHALL change only when root writes it.

#### Scenario: Load and unload
- **WHEN** the module is loaded, read and unloaded
- **THEN** the limit code and mode match the values from before loading, and all its files are gone

#### Scenario: Unload after a change
- **WHEN** root sets a limit and unloads the module
- **THEN** the limit that was set stays in effect

### Requirement: DRV-010 Restricted interfaces
Only root SHALL be able to write the charge limit. Every other file the driver exposes SHALL reject writes, including from root. Diagnostic values SHALL be readable by root only.

#### Scenario: Root writes a limit
- **WHEN** root writes a supported level to `charge_control_end_threshold`
- **THEN** the write is accepted, while writes to diagnostic files still fail

#### Scenario: User writes a limit
- **WHEN** an unprivileged user writes to `charge_control_end_threshold`
- **THEN** access is denied and the limit is unchanged

#### Scenario: User reads diagnostics
- **WHEN** an unprivileged user reads a diagnostic value
- **THEN** access is denied

## RENAMED Requirements

- FROM: `### Requirement: DRV-002 Read-only command allowlist`
- TO: `### Requirement: DRV-002 Command allowlist`
- FROM: `### Requirement: DRV-009 No side effects`
- TO: `### Requirement: DRV-009 No unrequested changes`
