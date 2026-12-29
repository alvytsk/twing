//! `twingctl` controls the charge limit through `twingd`.

#[cfg(target_os = "linux")]
mod args;
#[cfg(target_os = "linux")]
mod client;
#[cfg(target_os = "linux")]
mod text;

#[cfg(target_os = "linux")]
fn main() -> std::process::ExitCode {
    use std::{
        env,
        io::{self, Write},
        process::ExitCode,
    };

    use args::Action;

    let arguments: Vec<_> = env::args_os()
        .skip(1)
        .map(|argument| argument.to_string_lossy().into_owned())
        .collect();
    let arguments: Vec<_> = arguments.iter().map(String::as_str).collect();
    let result = match args::parse(&arguments) {
        None => {
            eprintln!("{}", args::USAGE);
            return ExitCode::from(2);
        }
        Some(Action::Help) => Ok(args::USAGE.to_owned()),
        Some(Action::Status) => futures::executor::block_on(status()),
        Some(Action::Change(change)) => futures::executor::block_on(perform(change)),
    };
    let result = result.and_then(|text| {
        writeln!(io::stdout(), "{text}").map_err(|error| format!("cannot print: {error}"))
    });
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(message) => {
            eprintln!("twingctl: {message}");
            ExitCode::FAILURE
        }
    }
}

#[cfg(target_os = "linux")]
async fn status() -> Result<String, String> {
    let status = async { client::Client::connect().await?.status().await }.await;
    status
        .map(|status| text::describe(&status))
        .map_err(|error| {
            explain(
                error,
                "the state is unknown. Check `systemctl status twingd`",
            )
        })
}

/// Makes one attempt and returns the state the daemon confirms afterwards.
#[cfg(target_os = "linux")]
async fn perform(change: args::Change) -> Result<String, String> {
    use client::Error;

    let unknown = "the result is unknown. Run `twingctl status`";
    let client = client::Client::connect()
        .await
        .map_err(|error| explain(error, unknown))?;
    match client.change(change).await {
        Ok(()) => {}
        Err(Error::InvalidValue(text)) => {
            let levels = client.status().await.map(|status| status.supported);
            return Err(match levels {
                Ok(levels) if !levels.is_empty() => {
                    let levels: Vec<_> = levels.iter().map(|level| format!("{level}%")).collect();
                    format!("{text}. Supported: {}", levels.join(", "))
                }
                _ => text,
            });
        }
        Err(error) => return Err(explain(error, unknown)),
    }
    match client.status().await {
        Ok(status) => Ok(text::describe(&status)),
        Err(error) => Err(format!(
            "the change was made, but reading the new state failed: {}",
            explain(error, "the state is unknown. Run `twingctl status`")
        )),
    }
}

#[cfg(target_os = "linux")]
fn explain(error: client::Error, no_answer: &str) -> String {
    use client::Error;

    match error {
        Error::NoBus(text) => format!("cannot connect to the system bus: {text}"),
        Error::NotRunning => "twingd is not running. Check `systemctl status twingd`".to_owned(),
        Error::NoAnswer => format!("twingd did not answer, so {no_answer}"),
        Error::NotAuthorized => "not allowed: only root and the user of the active local session \
             may change the charge limit"
            .to_owned(),
        Error::InvalidValue(text) | Error::Other(text) => text,
    }
}

#[cfg(not(target_os = "linux"))]
fn main() {
    eprintln!("twingctl runs on Linux only");
    std::process::exit(1);
}
