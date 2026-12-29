//! Runs the real program against a fake service on a private bus. Needs
//! `dbus-daemon`. Never touches the system bus.
#![cfg(target_os = "linux")]

use std::{
    fs,
    io::{BufRead, BufReader},
    process::{Child, Command, Output, Stdio},
    sync::{Arc, Mutex},
    thread,
    time::{Duration, Instant},
};

use futures::executor::block_on;
use tempfile::TempDir;
use zbus::{Connection, DBusError, connection, interface};

#[derive(Debug, DBusError)]
#[zbus(prefix = "io.github.alvytsk.Twing.Error")]
enum Error {
    #[zbus(error)]
    ZBus(zbus::Error),
    NotAuthorized(String),
    InvalidValue(String),
    WriteFailed(String),
}

#[derive(Clone, Copy, PartialEq)]
enum Behaviour {
    Works,
    OnBattery,
    Denies,
    RejectsWrites,
    NeverAnswers,
    Unavailable,
}

struct FakeDaemon {
    behaviour: Behaviour,
    limit: u8,
    state: &'static str,
    calls: Arc<Mutex<Vec<String>>>,
}

impl FakeDaemon {
    async fn change(&mut self, call: String, limit: u8, state: &'static str) -> Result<(), Error> {
        self.calls.lock().unwrap().push(call);
        match self.behaviour {
            Behaviour::NeverAnswers => futures::future::pending().await,
            Behaviour::Denies => return Err(Error::NotAuthorized("denied".to_owned())),
            Behaviour::RejectsWrites => {
                return Err(Error::WriteFailed(
                    "the hardware rejected the change".to_owned(),
                ));
            }
            _ => {}
        }
        self.limit = limit;
        self.state = state;
        Ok(())
    }
}

#[interface(name = "io.github.alvytsk.Twing.Charge1")]
impl FakeDaemon {
    async fn set_limit(&mut self, level: u8) -> Result<(), Error> {
        if level == 90 {
            self.calls.lock().unwrap().push("SetLimit 90".to_owned());
            return Err(Error::InvalidValue(
                "the hardware does not support 90%".to_owned(),
            ));
        }
        // Differs from the request, to show whose value is printed.
        let confirmed = if level == 50 { 40 } else { level };
        self.change(format!("SetLimit {level}"), confirmed, "limited")
            .await
    }

    async fn start_full_charge(&mut self) -> Result<(), Error> {
        let state = if self.behaviour == Behaviour::OnBattery {
            "waiting-for-ac"
        } else {
            "full-charge"
        };
        self.change("StartFullCharge".to_owned(), 100, state).await
    }

    async fn cancel_full_charge(&mut self) -> Result<(), Error> {
        self.change("CancelFullCharge".to_owned(), 60, "limited")
            .await
    }

    async fn retry_restore(&mut self) -> Result<(), Error> {
        self.change("RetryRestore".to_owned(), 60, "limited").await
    }

    #[zbus(property)]
    async fn limit(&self) -> u8 {
        if self.behaviour == Behaviour::NeverAnswers {
            futures::future::pending::<()>().await;
        }
        self.limit
    }

    #[zbus(property)]
    fn wanted_limit(&self) -> u8 {
        if self.limit == 0 { 0 } else { 60 }
    }

    #[zbus(property)]
    fn supported_levels(&self) -> Vec<u8> {
        vec![40, 50, 60, 70, 80, 100]
    }

    #[zbus(property)]
    fn state(&self) -> String {
        self.state.to_owned()
    }

    #[zbus(property)]
    fn problem(&self) -> String {
        if self.behaviour == Behaviour::Unavailable {
            "the twing-mifs driver is not loaded".to_owned()
        } else {
            String::new()
        }
    }
}

struct Bus {
    _directory: TempDir,
    process: Child,
    address: String,
    daemon: Option<Connection>,
    calls: Arc<Mutex<Vec<String>>>,
}

impl Drop for Bus {
    fn drop(&mut self) {
        let _ = self.process.kill();
        let _ = self.process.wait();
    }
}

impl Bus {
    fn without_daemon() -> Self {
        let directory = TempDir::new().unwrap();
        let config = directory.path().join("bus.conf");
        fs::write(
            &config,
            r#"<busconfig>
  <type>session</type>
  <listen>unix:tmpdir=/tmp</listen>
  <policy context="default">
    <allow send_destination="*" eavesdrop="true"/>
    <allow receive_sender="*"/>
    <allow own="*"/>
  </policy>
</busconfig>"#,
        )
        .unwrap();
        let mut process = Command::new("dbus-daemon")
            .arg(format!("--config-file={}", config.display()))
            .args(["--nofork", "--print-address"])
            .stdout(Stdio::piped())
            .spawn()
            .expect("dbus-daemon is needed for these tests");
        let mut address = String::new();
        BufReader::new(process.stdout.take().unwrap())
            .read_line(&mut address)
            .unwrap();
        Self {
            _directory: directory,
            process,
            address: address.trim().to_owned(),
            daemon: None,
            calls: Arc::default(),
        }
    }

    fn new(behaviour: Behaviour) -> Self {
        let mut bus = Self::without_daemon();
        let (limit, state) = match behaviour {
            Behaviour::Unavailable => (0, "unavailable"),
            _ => (60, "limited"),
        };
        let daemon = FakeDaemon {
            behaviour,
            limit,
            state,
            calls: bus.calls.clone(),
        };
        bus.daemon = Some(
            block_on(
                connection::Builder::address(bus.address.as_str())
                    .serve_at("/io/github/alvytsk/Twing", daemon)
                    .name("io.github.alvytsk.Twing")
                    .build(),
            )
            .unwrap(),
        );
        bus
    }

    fn run(&self, arguments: &[&str]) -> Output {
        run(&self.address, arguments)
    }

    fn calls(&self) -> Vec<String> {
        self.calls.lock().unwrap().clone()
    }
}

fn run(address: &str, arguments: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_twingctl"))
        .args(arguments)
        .env("DBUS_SYSTEM_BUS_ADDRESS", address)
        .output()
        .unwrap()
}

#[track_caller]
fn succeeds(output: &Output, stdout: &str) {
    assert_eq!(String::from_utf8_lossy(&output.stderr), "");
    assert_eq!(String::from_utf8_lossy(&output.stdout), stdout);
    assert_eq!(output.status.code(), Some(0));
}

#[track_caller]
fn fails(output: &Output, stderr: &str) {
    assert_eq!(String::from_utf8_lossy(&output.stdout), "");
    assert_eq!(String::from_utf8_lossy(&output.stderr), stderr);
    assert_eq!(output.status.code(), Some(1));
}

#[test]
fn ctl_001_002_commands_show_the_confirmed_state() {
    let bus = Bus::new(Behaviour::Works);
    succeeds(&bus.run(&["status"]), "Limit: 60%\nMode:  normal\n");
    succeeds(&bus.run(&["set", "70"]), "Limit: 70%\nMode:  normal\n");
    succeeds(&bus.run(&["set", "50"]), "Limit: 40%\nMode:  normal\n");
    succeeds(
        &bus.run(&["full"]),
        "Limit: 100%\nMode:  full charge, returns to 60% when AC is disconnected\n",
    );
    succeeds(&bus.run(&["cancel"]), "Limit: 60%\nMode:  normal\n");
    succeeds(&bus.run(&["retry"]), "Limit: 60%\nMode:  normal\n");
    assert_eq!(
        bus.calls(),
        [
            "SetLimit 70",
            "SetLimit 50",
            "StartFullCharge",
            "CancelFullCharge",
            "RetryRestore"
        ]
    );
}

#[test]
fn ctl_002_full_charge_on_battery() {
    let bus = Bus::new(Behaviour::OnBattery);
    succeeds(
        &bus.run(&["full"]),
        "Limit: 100%\nMode:  full charge starts when AC is connected\n",
    );
}

#[test]
fn ctl_001_unavailable() {
    let bus = Bus::new(Behaviour::Unavailable);
    succeeds(
        &bus.run(&["status"]),
        "Limit: unavailable\nMode:  charge limit unavailable\n\
         Problem: the twing-mifs driver is not loaded\n",
    );
}

#[test]
fn ctl_003_wrong_usage_sends_nothing() {
    let bus = Bus::new(Behaviour::Works);
    let output = bus.run(&["set", "high"]);
    assert_eq!(output.status.code(), Some(2));
    assert!(output.stdout.is_empty());
    assert!(String::from_utf8_lossy(&output.stderr).contains("set PERCENT"));
    assert!(bus.calls().is_empty());
}

#[test]
fn help_needs_no_daemon() {
    let output = run("unix:path=/nonexistent", &["--help"]);
    assert_eq!(output.status.code(), Some(0));
    assert!(String::from_utf8_lossy(&output.stdout).starts_with("Usage: twingctl"));
}

#[test]
fn ctl_004_refused() {
    let bus = Bus::new(Behaviour::Works);
    fails(
        &bus.run(&["set", "90"]),
        "twingctl: the hardware does not support 90%. \
         Supported: 40%, 50%, 60%, 70%, 80%, 100%\n",
    );
    assert_eq!(bus.calls(), ["SetLimit 90"]);

    let bus = Bus::new(Behaviour::Denies);
    fails(
        &bus.run(&["full"]),
        "twingctl: not allowed: only root and the user of the active local session \
         may change the charge limit\n",
    );

    let bus = Bus::new(Behaviour::RejectsWrites);
    fails(
        &bus.run(&["retry"]),
        "twingctl: the hardware rejected the change\n",
    );
    assert_eq!(bus.calls(), ["RetryRestore"]);
}

#[test]
fn ctl_004_no_daemon() {
    let bus = Bus::without_daemon();
    for arguments in [&["status"][..], &["set", "60"]] {
        fails(
            &bus.run(arguments),
            "twingctl: twingd is not running. Check `systemctl status twingd`\n",
        );
    }
    let output = run("unix:path=/nonexistent", &["status"]);
    assert_eq!(output.status.code(), Some(1));
    assert!(
        String::from_utf8_lossy(&output.stderr)
            .starts_with("twingctl: cannot connect to the system bus: ")
    );
}

#[test]
fn ctl_004_no_answer() {
    let change = Bus::new(Behaviour::NeverAnswers);
    let status = Bus::new(Behaviour::NeverAnswers);
    let started = Instant::now();
    thread::scope(|scope| {
        scope.spawn(|| {
            fails(
                &change.run(&["set", "60"]),
                "twingctl: twingd did not answer, so the result is unknown. \
                 Run `twingctl status`\n",
            );
        });
        scope.spawn(|| {
            fails(
                &status.run(&["status"]),
                "twingctl: twingd did not answer, so the state is unknown. \
                 Check `systemctl status twingd`\n",
            );
        });
    });
    assert!(started.elapsed() >= Duration::from_secs(10));
    // Sent once, never repeated.
    assert_eq!(change.calls(), ["SetLimit 60"]);
}

#[test]
fn ctl_004_daemon_dies_during_a_change() {
    let mut bus = Bus::new(Behaviour::NeverAnswers);
    let address = bus.address.clone();
    let client = thread::spawn(move || run(&address, &["full"]));
    while bus.calls().is_empty() {
        thread::sleep(Duration::from_millis(10));
    }
    drop(bus.daemon.take());
    let _ = bus.process.kill();
    fails(
        &client.join().unwrap(),
        "twingctl: twingd did not answer, so the result is unknown. Run `twingctl status`\n",
    );
}
