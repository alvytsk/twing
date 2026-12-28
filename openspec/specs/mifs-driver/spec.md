# mifs-driver Specification

## Purpose

Provide safe kernel access to the MIFS firmware interface of the Xiaomi Book Pro 14 (TM2424), limited to known commands and reporting only values the firmware confirmed.

## Requirements

### Requirement: DRV-001 Supported hardware only
The driver SHALL attach only when the DMI vendor is `XIAOMI`, the board is `TM2424`, and a read of the performance mode succeeds.

#### Scenario: Supported laptop
- **WHEN** the module is loaded on a TM2424, the control device is free, and the mode read succeeds
- **THEN** the driver attaches and its values are available

#### Scenario: Different board
- **WHEN** the module is loaded on a machine whose vendor or board differs
- **THEN** the driver does not attach and sends no firmware command

#### Scenario: Unrecognized firmware reply
- **WHEN** the mode read fails, reports an unsupported function, or returns an unrecognized reply
- **THEN** the driver does not attach and logs the reason

#### Scenario: Device held by another driver
- **WHEN** another driver is already bound to the control device
- **THEN** that driver stays bound and this driver sends no firmware command

### Requirement: DRV-002 Read-only command allowlist
The driver SHALL send only these firmware reads: performance mode (`0x08`), charge limit code (`0x10`, `0x02`) and adapter watts (`0x10`, `0x06`). It MUST NOT send a firmware write or accept a caller-supplied command or buffer.

#### Scenario: Any use of the driver
- **WHEN** every interface the driver exposes is read
- **THEN** only the three listed reads reach the firmware

#### Scenario: No raw access
- **WHEN** the driver is attached
- **THEN** it provides no device node and no file that accepts a command or buffer

### Requirement: DRV-008 Serialized calls and safe suspend
The driver SHALL send at most one firmware call at a time and MUST NOT cause suspend or resume to fail.

#### Scenario: Concurrent readers
- **WHEN** several processes read driver values at the same time
- **THEN** each receives the value it asked for

#### Scenario: Suspend while attached
- **WHEN** the laptop suspends and resumes with the driver attached
- **THEN** both succeed and values remain readable

### Requirement: DRV-009 No side effects
Loading, using and unloading the driver SHALL leave the charge limit and performance mode unchanged.

#### Scenario: Load and unload
- **WHEN** the module is loaded, read and unloaded
- **THEN** the limit code and mode match the values from before loading, and all its files are gone

### Requirement: DRV-010 Restricted interfaces
Every file the driver exposes SHALL reject writes, including from root. Diagnostic values SHALL be readable by root only.

#### Scenario: Root writes a limit
- **WHEN** root writes a value to `charge_control_end_threshold`
- **THEN** the write fails and the limit is unchanged

#### Scenario: User reads diagnostics
- **WHEN** an unprivileged user reads a diagnostic value
- **THEN** access is denied

### Requirement: DRV-011 Adapter power
The driver SHALL report the adapter power in watts as a diagnostic value. Zero means no adapter or one without USB Power Delivery.

#### Scenario: PD adapter connected
- **WHEN** a USB PD adapter is connected
- **THEN** the value is the wattage reported by the firmware

#### Scenario: No adapter
- **WHEN** no adapter is connected
- **THEN** the value is 0

### Requirement: DRV-012 Charge limit reporting
The driver SHALL report the effective limit as a percentage in the battery's `charge_control_end_threshold`. Codes 0, 1, 5, 6, 7 and 8 mean 100, 80, 70, 60, 50 and 40.

#### Scenario: Known code
- **WHEN** the firmware reports code 5
- **THEN** the attribute reads 70

#### Scenario: Limit changes while attached
- **WHEN** the firmware changes the limit by itself
- **THEN** the next read returns the new limit, not an earlier value

### Requirement: DRV-013 Unknown limit codes
The driver MUST NOT present a percentage for code 4 or any code outside DRV-012. The raw code SHALL remain available as a diagnostic value.

#### Scenario: Disputed code
- **WHEN** the firmware reports code 4
- **THEN** reading `charge_control_end_threshold` fails with "no data available" and the diagnostic value shows 4

### Requirement: DRV-014 Performance mode diagnostics
The driver SHALL report the raw performance mode code as a diagnostic value, including codes it does not recognize.

#### Scenario: Read the mode
- **WHEN** root reads the diagnostic mode while the firmware is in Auto
- **THEN** the value is `0x09`

### Requirement: DRV-015 No power profile
The driver SHALL NOT register a platform profile while it cannot change modes.

#### Scenario: Existing power management
- **WHEN** the driver is attached
- **THEN** the set of platform profile handlers is the same as before loading

### Requirement: DRV-016 Failed reads are reported
A failed, unsupported or malformed firmware reply SHALL produce an error for that read. The driver MUST NOT substitute zero, a default or an earlier value.

#### Scenario: Firmware rejects a read
- **WHEN** a read returns the unsupported status or an unrecognized reply
- **THEN** the reader gets an error and no value

#### Scenario: Limit cannot be read
- **WHEN** the limit read fails
- **THEN** other battery attributes and battery events keep working
