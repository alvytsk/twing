//! `twingd` owns the charge limit and runs the charge policy.

#[cfg(target_os = "linux")]
mod bus;
#[cfg(target_os = "linux")]
mod engine;
#[cfg(target_os = "linux")]
mod hardware;
#[cfg(target_os = "linux")]
mod polkit;
#[cfg(target_os = "linux")]
mod service;
#[cfg(target_os = "linux")]
mod sources;
#[cfg(target_os = "linux")]
mod store;
#[cfg(all(test, target_os = "linux"))]
mod tests;

#[cfg(target_os = "linux")]
fn main() -> Result<(), Box<dyn std::error::Error>> {
    use std::{env, io, path::PathBuf, sync::Arc};

    use futures::{channel::mpsc, executor::block_on, try_join};
    use tracing_subscriber::EnvFilter;

    tracing_subscriber::fmt()
        .with_env_filter(
            EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info")),
        )
        // The journal adds the time.
        .without_time()
        .with_ansi(false)
        .with_writer(io::stderr)
        .init();

    // Set by systemd from StateDirectory.
    let directory =
        env::var_os("STATE_DIRECTORY").map_or_else(|| "/var/lib/twing".into(), PathBuf::from);
    let hardware = Arc::new(hardware::Sysfs::new("/sys"));
    let engine = engine::Engine::new(hardware.clone(), store::Store::new(directory));
    let (events, incoming) = mpsc::unbounded();
    let (ask_upower, upower_requests) = mpsc::unbounded();
    // First, so that no change is missed after the first reading.
    sources::watch_power(events.clone())?;

    block_on(async {
        let connection = zbus::Connection::system().await?;
        try_join!(
            service::run(
                &connection,
                engine,
                hardware,
                events.clone(),
                incoming,
                ask_upower,
            ),
            async {
                sources::watch_resume(&connection, events.clone()).await?;
                Err::<(), _>(zbus::Error::Failure("the bus connection ended".to_owned()))
            },
            async {
                sources::watch_upower(&connection, upower_requests, events.clone()).await;
                Ok(())
            },
        )?;
        Ok(())
    })
}

#[cfg(not(target_os = "linux"))]
fn main() {
    eprintln!("twingd runs on Linux only");
    std::process::exit(1);
}
