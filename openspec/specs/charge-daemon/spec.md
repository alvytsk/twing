# charge-daemon Specification

## Purpose

Keep the charge limit the user wants without a running application, and let authorized local users change it through a narrow D-Bus API.

## Requirements

### Requirement: DMN-001 Remembered limit
The daemon SHALL remember the last confirmed limit chosen by a user and apply it when it starts, whatever limit the firmware reports.

#### Scenario: Reboot
- **WHEN** the limit was set to 60 and the laptop restarts
- **THEN** the daemon applies 60 without a client

#### Scenario: Remembered 100
- **WHEN** the remembered limit is 100 and the firmware reports 100
- **THEN** the daemon still sends 100 to the driver once

### Requirement: DMN-002 No remembered limit
Without a usable remembered state the daemon SHALL adopt the reported limit and MUST NOT write to the hardware.

#### Scenario: First start
- **WHEN** no state exists and the limit reads 70
- **THEN** 70 becomes the wanted limit and nothing is written

#### Scenario: Damaged state
- **WHEN** the state file cannot be understood
- **THEN** it is kept under another name, the problem is logged, and the daemon starts as if no state existed

### Requirement: DMN-003 Full charge mode survives restarts
The daemon SHALL remember full charge mode, its phase and the limit to restore.

#### Scenario: Unplugged while stopped
- **WHEN** full charge mode was active and the daemon starts on battery
- **THEN** it restores the remembered limit

#### Scenario: Still waiting
- **WHEN** the mode was waiting for AC and the daemon starts on battery
- **THEN** it keeps waiting

### Requirement: DMN-004 Automatic return to the limit
The daemon SHALL restore the remembered limit when AC is disconnected during full charge mode, without a client.

#### Scenario: Travel
- **WHEN** the wanted limit is 60, full charge mode is active, and AC is disconnected
- **THEN** the limit becomes 60 and the mode ends

#### Scenario: Restore fails
- **WHEN** the driver rejects the restore
- **THEN** the state is `restore-failed` with a reason, the wanted limit is kept, and the daemon does not retry until asked or restarted

### Requirement: DMN-005 Lost and external limits
On every power event, on resume and before a command the daemon SHALL compare the limit with the expected one. It SHALL restore an unexpected 100 and accept any other level as the new wanted limit.

#### Scenario: Limit lost
- **WHEN** the wanted limit is 60 and the limit reads 100 after resume
- **THEN** the daemon applies 60

#### Scenario: Changed elsewhere
- **WHEN** another program sets 70
- **THEN** 70 becomes the wanted limit

### Requirement: DMN-006 Authorized changes
Every method that changes something SHALL be authorized by Polkit before any other processing. If Polkit cannot answer, the change MUST be denied. Reading the state needs no authorization.

#### Scenario: Active local user
- **WHEN** a user in the active local session sets the limit
- **THEN** it is applied without a password

#### Scenario: Other callers
- **WHEN** a caller outside the active local session, other than root, sets the limit
- **THEN** the call fails and nothing is written

### Requirement: DMN-007 Narrow input
Methods SHALL accept only a level from `SupportedLevels`. No interface accepts a path, command or raw value.

#### Scenario: Unsupported level
- **WHEN** an authorized client requests 90
- **THEN** the call fails with a named error and nothing is written

### Requirement: DMN-008 Confirmed state only
The daemon SHALL report a limit only after reading it back, and SHALL answer a method call only when the operation has finished. One operation runs at a time.

#### Scenario: Change in progress
- **WHEN** a second change arrives while one is running
- **THEN** it fails with a busy error and the first one continues

#### Scenario: Order
- **WHEN** a change succeeds
- **THEN** clients receive the property change before the caller receives the reply

### Requirement: DMN-009 Missing driver
Without a writable limit attribute the daemon SHALL keep running, report `unavailable` with a reason, and recover without a restart.

#### Scenario: Another driver
- **WHEN** `xiaomi_mifs` holds the device
- **THEN** the state is `unavailable` and the reason names it

#### Scenario: Driver appears
- **WHEN** the driver is loaded and a power event or command follows
- **THEN** the daemon applies the remembered limit

### Requirement: DMN-010 Visible conflicts
The daemon SHALL report when UPower's charge limit is enabled. It MUST NOT change another program's settings.

#### Scenario: UPower limit enabled
- **WHEN** UPower reports its charge limit as enabled
- **THEN** the daemon reports the conflict and keeps working

### Requirement: DMN-011 Idle
The daemon SHALL NOT wake up periodically.

#### Scenario: Nothing happens
- **WHEN** there are no power, sleep or D-Bus events
- **THEN** the daemon uses no CPU time

### Requirement: DMN-012 Limited privileges
The service SHALL run without capabilities, SHALL write only the limit attribute and its own state directory, and SHALL leave the limit in place when it stops.

#### Scenario: Stop
- **WHEN** the service is stopped
- **THEN** the limit is unchanged
