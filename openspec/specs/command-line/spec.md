# command-line Specification

## Purpose

Let a user see and change the charge limit from a terminal, without privileges and without a second copy of the charge policy.

## Requirements

### Requirement: CTL-001 Status
`twingctl status` SHALL show the confirmed limit, the mode and any problem the daemon reports.

#### Scenario: Normal operation
- **WHEN** the daemon keeps a limit of 60
- **THEN** the output shows 60% and the normal mode, and the exit code is 0

#### Scenario: Limit unavailable
- **WHEN** the daemon reports `unavailable`
- **THEN** the output gives the reason, shows no percentage, and the exit code is 0

#### Scenario: Unknown state
- **WHEN** a newer daemon reports a state the client does not know
- **THEN** its name is shown as it is

### Requirement: CTL-002 Changes
`twingctl` SHALL offer commands to set the limit, start and cancel a full charge, and retry a failed restore. After success it SHALL print the state read from the daemon, not the requested one.

#### Scenario: Set the limit
- **WHEN** the user runs `twingctl set 60` and the daemon confirms it
- **THEN** the output shows 60% and the exit code is 0

#### Scenario: Full charge on battery
- **WHEN** the user runs `twingctl full` without AC
- **THEN** the output says that full charge starts when AC is connected

### Requirement: CTL-003 Usage errors
Wrong arguments SHALL be rejected with exit code 2 before anything is sent to the daemon.

#### Scenario: Not a number
- **WHEN** the user runs `twingctl set high`
- **THEN** the correct usage is shown and the daemon receives no call

### Requirement: CTL-004 Failures
A failed command SHALL give a reason on standard error and exit with code 1. `twingctl` MUST NOT repeat a command by itself.

#### Scenario: Unsupported level
- **WHEN** the user runs `twingctl set 90`
- **THEN** the message lists the supported levels

#### Scenario: Not authorized
- **WHEN** the daemon denies the change
- **THEN** the message says who may change the limit

#### Scenario: No daemon
- **WHEN** the daemon is not running and cannot be started
- **THEN** the message says so

#### Scenario: No answer
- **WHEN** the daemon does not answer within 10 seconds
- **THEN** the message says that the result is unknown

### Requirement: CTL-005 No hardware access
`twingctl` SHALL use only the daemon's D-Bus API. It MUST NOT read or write hardware interfaces or need root.

#### Scenario: Ordinary user
- **WHEN** a user in the active local session changes the limit
- **THEN** it works without `sudo` or a password
