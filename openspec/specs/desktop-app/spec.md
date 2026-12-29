# desktop-app Specification

## Purpose

Show the real laptop in the app and control its charge limit through the daemon, without privileges and without presenting simulated or requested values as real.

## Requirements

### Requirement: APP-001 Real or simulated
On Linux the app SHALL show the real laptop unless started with `--simulate`. Simulated mode SHALL be labelled on every screen. The app MUST NOT replace missing real data with simulated data.

#### Scenario: Normal start
- **WHEN** the app starts on Linux without options
- **THEN** it shows real values, no simulator badge and no simulator controls

#### Scenario: Simulated start
- **WHEN** the app starts with `--simulate`
- **THEN** the badge is visible and nothing is read from or sent to system services

### Requirement: APP-002 Battery readings
The app SHALL show charge, status, power, energy, health, cycle count and power source of the laptop's own battery, as reported by UPower.

#### Scenario: Other batteries
- **WHEN** a wireless mouse with a battery is connected
- **THEN** its charge is not shown as the laptop's

#### Scenario: Adapter unplugged
- **WHEN** the adapter is unplugged
- **THEN** the power source changes without user action

### Requirement: APP-003 Missing data
A value that is not reported SHALL read "Not available", never zero. A missing service SHALL affect only what depends on it.

#### Scenario: No daemon
- **WHEN** `twingd` is not running and cannot be started
- **THEN** the battery is shown, the limit controls are replaced by the reason, and the user can try again

#### Scenario: Driver missing
- **WHEN** the daemon reports `unavailable`
- **THEN** its reason is shown and no percentage is given for the limit

#### Scenario: No UPower
- **WHEN** UPower is missing
- **THEN** the limit can still be changed

### Requirement: APP-004 Confirmed changes
Changes SHALL go through `twingd`. A requested limit SHALL stay pending until the daemon confirms it. The app MUST NOT repeat a change by itself.

#### Scenario: Change confirmed
- **WHEN** the user selects 60% and the daemon confirms it
- **THEN** 60% is shown as pending first and as the limit afterwards

#### Scenario: Not authorized
- **WHEN** the daemon denies the change
- **THEN** the previous limit stays and the app says who may change it

#### Scenario: No answer
- **WHEN** the daemon does not answer within 10 seconds
- **THEN** the app says that the result is unknown and reads the state again

### Requirement: APP-005 Following the daemon
The app SHALL show changes made elsewhere without user action, and SHALL recover when the daemon returns. It MUST NOT start a daemon that was stopped while the app runs, unless the user asks.

#### Scenario: Changed in a terminal
- **WHEN** `twingctl set 70` succeeds while the app is open
- **THEN** the app shows 70%

#### Scenario: Automatic restore
- **WHEN** the adapter is unplugged during full charge mode
- **THEN** the app shows the restored limit and that the mode has ended

#### Scenario: Daemon stopped and started
- **WHEN** the daemon stops and later starts again
- **THEN** the limit becomes unavailable and then returns without a restart of the app

### Requirement: APP-006 Idle
The app SHALL NOT poll. While its window is hidden, battery updates MUST NOT cause drawing.

#### Scenario: Nothing changes
- **WHEN** neither the battery nor the daemon reports a change
- **THEN** the app does not redraw

#### Scenario: Shown again
- **WHEN** a hidden window is shown
- **THEN** it displays current values
