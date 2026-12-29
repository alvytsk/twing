//! What the user reads about the daemon's state.

/// The daemon's properties. A limit of 0 means unavailable.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Status {
    pub limit: u8,
    pub wanted: u8,
    pub supported: Vec<u8>,
    pub state: String,
    pub problem: String,
}

pub fn describe(status: &Status) -> String {
    let limit = percent(status.limit).unwrap_or_else(|| "unavailable".to_owned());
    let wanted = percent(status.wanted).unwrap_or_else(|| "the previous limit".to_owned());
    let mode = match status.state.as_str() {
        "limited" => "normal".to_owned(),
        "waiting-for-ac" => "full charge starts when AC is connected".to_owned(),
        "full-charge" => format!("full charge, returns to {wanted} when AC is disconnected"),
        "restoring" => format!("returning to {wanted}"),
        "restore-failed" => format!("could not return to {wanted}; run `twingctl retry`"),
        "unavailable" => "charge limit unavailable".to_owned(),
        // From a newer daemon.
        other => other.to_owned(),
    };
    let mut text = format!("Limit: {limit}\nMode:  {mode}");
    if !status.problem.is_empty() {
        text.push_str("\nProblem: ");
        text.push_str(&status.problem);
    }
    text
}

fn percent(value: u8) -> Option<String> {
    (value != 0).then(|| format!("{value}%"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn status(state: &str, limit: u8, wanted: u8, problem: &str) -> String {
        describe(&Status {
            limit,
            wanted,
            supported: vec![60, 100],
            state: state.to_owned(),
            problem: problem.to_owned(),
        })
    }

    #[test]
    fn ctl_001_every_state() {
        for (state, limit, mode) in [
            ("limited", 60, "normal"),
            (
                "waiting-for-ac",
                100,
                "full charge starts when AC is connected",
            ),
            (
                "full-charge",
                100,
                "full charge, returns to 60% when AC is disconnected",
            ),
            ("restoring", 100, "returning to 60%"),
            (
                "restore-failed",
                100,
                "could not return to 60%; run `twingctl retry`",
            ),
            ("owl", 80, "owl"),
        ] {
            assert_eq!(
                status(state, limit, 60, ""),
                format!("Limit: {limit}%\nMode:  {mode}")
            );
        }
    }

    #[test]
    fn ctl_001_unavailable_gives_the_reason_and_no_percentage() {
        assert_eq!(
            status("unavailable", 0, 0, "the driver is not loaded"),
            "Limit: unavailable\nMode:  charge limit unavailable\nProblem: the driver is not loaded"
        );
    }

    #[test]
    fn ctl_001_zero_is_never_a_percentage() {
        for state in [
            "limited",
            "waiting-for-ac",
            "full-charge",
            "restoring",
            "restore-failed",
            "owl",
        ] {
            let text = status(state, 0, 0, "");
            assert!(!text.contains('%'), "{text}");
        }
    }
}
