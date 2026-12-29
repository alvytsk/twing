//! The command line.

pub const USAGE: &str = "\
Usage: twingctl COMMAND

Commands:
  status       Show the charge limit, the mode and any problem
  set PERCENT  Set the charge limit, for example: twingctl set 60
  full         Charge to 100% until AC is disconnected
  cancel       End full charge mode and return to the limit
  retry        Try a failed restore again";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    Help,
    Status,
    Change(Change),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Change {
    SetLimit(u8),
    StartFullCharge,
    CancelFullCharge,
    RetryRestore,
}

/// Returns `None` for wrong usage. The daemon decides which limits are valid.
pub fn parse(arguments: &[&str]) -> Option<Action> {
    Some(match arguments {
        ["help" | "--help" | "-h"] => Action::Help,
        ["status"] => Action::Status,
        ["set", limit] => Action::Change(Change::SetLimit(limit.parse().ok()?)),
        ["full"] => Action::Change(Change::StartFullCharge),
        ["cancel"] => Action::Change(Change::CancelFullCharge),
        ["retry"] => Action::Change(Change::RetryRestore),
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn commands() {
        assert_eq!(parse(&["status"]), Some(Action::Status));
        for (arguments, change) in [
            (&["set", "60"][..], Change::SetLimit(60)),
            // Not a valid limit, but that is for the daemon to say.
            (&["set", "255"], Change::SetLimit(255)),
            (&["full"], Change::StartFullCharge),
            (&["cancel"], Change::CancelFullCharge),
            (&["retry"], Change::RetryRestore),
        ] {
            assert_eq!(parse(arguments), Some(Action::Change(change)));
        }
        for help in ["help", "--help", "-h"] {
            assert_eq!(parse(&[help]), Some(Action::Help));
        }
    }

    #[test]
    fn ctl_003_wrong_usage() {
        for arguments in [
            &[][..],
            &["charge"],
            &["set"],
            &["set", "high"],
            &["set", "60%"],
            &["set", "60.5"],
            &["set", "-1"],
            &["set", "256"],
            &["set", ""],
            &["set", "60", "70"],
            &["status", "now"],
            &["full", "100"],
        ] {
            assert_eq!(parse(arguments), None, "{arguments:?}");
        }
    }
}
