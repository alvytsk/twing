//! The daemon on a private bus, with a directory in place of sysfs and fake
//! system services. Needs `dbus-daemon`. Never touches the system bus.

use std::{
    collections::HashMap,
    fs,
    io::{BufRead, BufReader},
    path::PathBuf,
    process::{Child, Command, Stdio},
    sync::{Arc, Mutex},
    thread,
    time::{Duration, Instant},
};

use futures::{StreamExt, channel::mpsc, executor::block_on};
use tempfile::TempDir;
use zbus::{
    Connection, MatchRule, MessageStream, OwnedObjectPath, OwnedVariant, connection, interface,
    message::Type, object_server::SignalEmitter, proxy,
};

use crate::{
    engine::{Engine, Event},
    hardware::Sysfs,
    service, sources,
    store::Store,
};

#[proxy(
    interface = "io.github.alvytsk.Twing.Charge1",
    default_service = "io.github.alvytsk.Twing",
    default_path = "/io/github/alvytsk/Twing"
)]
trait Charge {
    fn set_limit(&self, level: u8) -> zbus::Result<()>;
    fn start_full_charge(&self) -> zbus::Result<()>;
    fn cancel_full_charge(&self) -> zbus::Result<()>;
    fn retry_restore(&self) -> zbus::Result<()>;
    #[zbus(property(emits_changed_signal = "false"))]
    fn limit(&self) -> zbus::Result<u8>;
    #[zbus(property(emits_changed_signal = "false"))]
    fn wanted_limit(&self) -> zbus::Result<u8>;
    #[zbus(property(emits_changed_signal = "false"))]
    fn supported_levels(&self) -> zbus::Result<Vec<u8>>;
    #[zbus(property(emits_changed_signal = "false"))]
    fn state(&self) -> zbus::Result<String>;
    #[zbus(property(emits_changed_signal = "false"))]
    fn problem(&self) -> zbus::Result<String>;
}

/// Allows or denies everything and records who asked for what.
struct FakePolkit {
    allow: bool,
    requests: Arc<Mutex<Vec<(String, String)>>>,
}

type Details = HashMap<String, String>;

#[interface(name = "org.freedesktop.PolicyKit1.Authority")]
impl FakePolkit {
    fn check_authorization(
        &self,
        subject: (String, HashMap<String, OwnedVariant>),
        action_id: String,
        _details: Details,
        _flags: u32,
        _cancellation_id: String,
    ) -> (bool, bool, Details) {
        assert_eq!(subject.0, "system-bus-name");
        let name = String::try_from(subject.1["name"].clone()).unwrap();
        self.requests.lock().unwrap().push((name, action_id));
        (self.allow, false, Details::new())
    }
}

struct FakeLogin;

#[interface(name = "org.freedesktop.login1.Manager")]
impl FakeLogin {
    #[zbus(signal)]
    async fn prepare_for_sleep(emitter: &SignalEmitter<'_>, start: bool) -> zbus::Result<()>;
}

struct FakeUpower;

#[interface(name = "org.freedesktop.UPower")]
impl FakeUpower {
    fn enumerate_devices(&self) -> Vec<OwnedObjectPath> {
        vec!["/battery".try_into().unwrap()]
    }
}

struct FakeUpowerBattery;

#[interface(name = "org.freedesktop.UPower.Device")]
impl FakeUpowerBattery {
    #[zbus(property)]
    fn charge_threshold_enabled(&self) -> bool {
        true
    }
}

enum Polkit {
    Allows,
    Denies,
    Missing,
}

struct Laptop {
    directory: TempDir,
    bus: Child,
    address: String,
    services: Connection,
    client: Connection,
    asked: Arc<Mutex<Vec<(String, String)>>>,
    events: Option<mpsc::UnboundedSender<Event>>,
}

impl Drop for Laptop {
    fn drop(&mut self) {
        let _ = self.bus.kill();
        let _ = self.bus.wait();
    }
}

impl Laptop {
    fn new(limit: u8, polkit: Polkit) -> Self {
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
        let mut bus = Command::new("dbus-daemon")
            .arg(format!("--config-file={}", config.display()))
            .args(["--nofork", "--print-address"])
            .stdout(Stdio::piped())
            .spawn()
            .expect("dbus-daemon is needed for these tests");
        let mut address = String::new();
        BufReader::new(bus.stdout.take().unwrap())
            .read_line(&mut address)
            .unwrap();
        let address = address.trim().to_owned();

        let asked = Arc::new(Mutex::new(Vec::new()));
        let services = block_on(async {
            let mut builder = connection::Builder::address(address.as_str())
                .name("org.freedesktop.login1")
                .serve_at("/org/freedesktop/login1", FakeLogin);
            if !matches!(polkit, Polkit::Missing) {
                let polkit = FakePolkit {
                    allow: matches!(polkit, Polkit::Allows),
                    requests: asked.clone(),
                };
                builder = builder
                    .name("org.freedesktop.PolicyKit1")
                    .serve_at("/org/freedesktop/PolicyKit1/Authority", polkit);
            }
            builder.build().await.unwrap()
        });
        let client = connect(&address);

        let laptop = Self {
            directory,
            bus,
            address,
            services,
            client,
            asked,
            events: None,
        };
        laptop.put("ADP1/type", "Mains");
        laptop.put("ADP1/online", "1");
        laptop.put("BAT0/type", "Battery");
        laptop.put("BAT0/extensions/twing-mifs/x", "");
        laptop.put("BAT0/charge_control_end_threshold", &limit.to_string());
        fs::create_dir(laptop.directory.path().join("state")).unwrap();
        laptop
    }

    fn supply(&self, path: &str) -> PathBuf {
        self.directory
            .path()
            .join("sys/class/power_supply")
            .join(path)
    }

    fn put(&self, path: &str, content: &str) {
        let path = self.supply(path);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, content).unwrap();
    }

    fn hardware_limit(&self) -> String {
        fs::read_to_string(self.supply("BAT0/charge_control_end_threshold")).unwrap()
    }

    /// Runs the daemon as `main` does, but without kernel events.
    fn start(&mut self) {
        let hardware = Arc::new(Sysfs::new(self.directory.path().join("sys")));
        let store = Store::new(self.directory.path().join("state"));
        let engine = Engine::new(hardware.clone(), store);
        let connection = connect(&self.address);
        let (events, incoming) = mpsc::unbounded();
        let (ask_upower, upower_requests) = mpsc::unbounded();
        self.events = Some(events.clone());
        thread::spawn(move || {
            block_on(async {
                let _ = futures::join!(
                    service::run(
                        &connection,
                        engine,
                        hardware,
                        events.clone(),
                        incoming,
                        ask_upower
                    ),
                    sources::watch_resume(&connection, events.clone()),
                    sources::watch_upower(&connection, upower_requests, events.clone()),
                );
            });
        });
        self.wait("the daemon", |laptop| {
            block_on(laptop.charge().state()).is_ok()
        });
    }

    fn charge(&self) -> ChargeProxy<'_> {
        block_on(ChargeProxy::new(&self.client)).unwrap()
    }

    fn wait(&self, what: &str, done: impl Fn(&Self) -> bool) {
        let start = Instant::now();
        while !done(self) {
            assert!(start.elapsed() < Duration::from_secs(5), "no {what}");
            thread::sleep(Duration::from_millis(5));
        }
    }

    fn state(&self) -> (String, u8, u8) {
        let charge = self.charge();
        block_on(async {
            (
                charge.state().await.unwrap(),
                charge.limit().await.unwrap(),
                charge.wanted_limit().await.unwrap(),
            )
        })
    }

    fn kernel_event(&self) {
        let events = self.events.as_ref().unwrap();
        events.unbounded_send(Event::Refresh).unwrap();
    }
}

fn connect(address: &str) -> Connection {
    block_on(connection::Builder::address(address).build()).unwrap()
}

fn error_name(result: zbus::Result<()>) -> String {
    match result {
        Err(zbus::Error::MethodError(name, _, _)) => name
            .as_str()
            .trim_start_matches("io.github.alvytsk.Twing.Error.")
            .to_owned(),
        other => panic!("expected an error reply, got {other:?}"),
    }
}

#[test]
fn dmn_006_authorized_change_is_applied() {
    let mut laptop = Laptop::new(80, Polkit::Allows);
    laptop.start();
    block_on(laptop.charge().set_limit(60)).unwrap();
    assert_eq!(laptop.hardware_limit(), "60");
    assert_eq!(laptop.state(), ("limited".into(), 60, 60));
    assert_eq!(
        block_on(laptop.charge().supported_levels()).unwrap(),
        [40, 50, 60, 70, 80, 100]
    );
    let caller = laptop.client.unique_name().unwrap().to_string();
    let action = "io.github.alvytsk.twing.manage-charging".to_owned();
    assert_eq!(*laptop.asked.lock().unwrap(), [(caller, action)]);
}

#[test]
fn dmn_006_every_method_is_denied_without_authorization() {
    for polkit in [Polkit::Denies, Polkit::Missing] {
        let mut laptop = Laptop::new(80, polkit);
        laptop.start();
        let charge = laptop.charge();
        // An invalid value must not be noticed before the authorization.
        for result in [
            block_on(charge.set_limit(60)),
            block_on(charge.set_limit(200)),
            block_on(charge.start_full_charge()),
            block_on(charge.cancel_full_charge()),
            block_on(charge.retry_restore()),
        ] {
            assert_eq!(error_name(result), "NotAuthorized");
        }
        assert_eq!(laptop.hardware_limit(), "80");
        assert_eq!(laptop.state(), ("limited".into(), 80, 80));
    }
}

#[test]
fn dmn_007_errors_have_names() {
    let mut laptop = Laptop::new(80, Polkit::Allows);
    laptop.start();
    let charge = laptop.charge();
    assert_eq!(error_name(block_on(charge.set_limit(90))), "InvalidValue");
    assert_eq!(error_name(block_on(charge.set_limit(200))), "InvalidValue");
    assert_eq!(
        error_name(block_on(charge.cancel_full_charge())),
        "NotApplicable"
    );
    assert_eq!(laptop.hardware_limit(), "80");
}

#[test]
fn dmn_008_change_is_signalled_once_before_the_reply() {
    let mut laptop = Laptop::new(80, Polkit::Allows);
    laptop.start();
    let rule = MatchRule::builder()
        .msg_type(Type::Signal)
        .interface("org.freedesktop.DBus.Properties")
        .path("/io/github/alvytsk/Twing")
        .build();
    block_on(async {
        let bus = zbus::fdo::DBusProxy::new(&laptop.client).await.unwrap();
        bus.add_match_rule(rule.unwrap()).await.unwrap();
        let mut stream = MessageStream::from(&laptop.client);
        let reply = laptop
            .client
            .call_method(
                Some("io.github.alvytsk.Twing"),
                "/io/github/alvytsk/Twing",
                Some("io.github.alvytsk.Twing.Charge1"),
                "SetLimit",
                &60u8,
            )
            .await
            .unwrap();
        let signal = loop {
            let message = stream.next().await.unwrap().unwrap();
            if message.header().message_type() == Type::Signal {
                break message;
            }
        };
        assert!(signal.recv_position() < reply.recv_position());
        let body = signal.body();
        let (_, changed, _): (String, HashMap<String, OwnedVariant>, Vec<String>) =
            body.deserialize().unwrap();
        let mut names: Vec<_> = changed.into_keys().collect();
        names.sort();
        assert_eq!(names, ["Limit", "WantedLimit"]);
    });
}

#[test]
fn dmn_004_travel_without_a_client() {
    let mut laptop = Laptop::new(60, Polkit::Allows);
    laptop.start();
    block_on(laptop.charge().start_full_charge()).unwrap();
    assert_eq!(laptop.state(), ("full-charge".into(), 100, 60));
    laptop.put("ADP1/online", "0");
    laptop.kernel_event();
    laptop.wait("restore", |laptop| {
        laptop.state() == ("limited".into(), 60, 60)
    });
    assert_eq!(laptop.hardware_limit(), "60");
}

#[test]
fn dmn_005_limit_lost_during_sleep_is_restored() {
    let mut laptop = Laptop::new(80, Polkit::Allows);
    laptop.start();
    block_on(laptop.charge().set_limit(60)).unwrap();
    laptop.put("BAT0/charge_control_end_threshold", "100");
    let emitter = SignalEmitter::new(&laptop.services, "/org/freedesktop/login1").unwrap();
    block_on(FakeLogin::prepare_for_sleep(&emitter, true)).unwrap();
    thread::sleep(Duration::from_millis(100));
    assert_eq!(laptop.hardware_limit(), "100", "nothing before resume");
    block_on(FakeLogin::prepare_for_sleep(&emitter, false)).unwrap();
    laptop.wait("restore", |laptop| laptop.hardware_limit() == "60");
}

#[test]
fn dmn_009_missing_driver_is_reported_and_recovers() {
    let mut laptop = Laptop::new(80, Polkit::Allows);
    let limit = laptop.supply("BAT0/charge_control_end_threshold");
    fs::remove_file(&limit).unwrap();
    laptop.start();
    assert_eq!(laptop.state(), ("unavailable".into(), 0, 0));
    assert!(
        block_on(laptop.charge().supported_levels())
            .unwrap()
            .is_empty()
    );
    assert!(
        block_on(laptop.charge().problem())
            .unwrap()
            .contains("not loaded")
    );
    assert_eq!(
        error_name(block_on(laptop.charge().set_limit(60))),
        "Unavailable"
    );
    laptop.put("BAT0/charge_control_end_threshold", "80");
    block_on(laptop.charge().set_limit(60)).unwrap();
    assert_eq!(laptop.hardware_limit(), "60");
}

#[test]
fn dmn_010_upower_conflict_is_reported() {
    let mut laptop = Laptop::new(80, Polkit::Allows);
    let _upower = block_on(
        connection::Builder::address(laptop.address.as_str())
            .name("org.freedesktop.UPower")
            .serve_at("/org/freedesktop/UPower", FakeUpower)
            .serve_at("/battery", FakeUpowerBattery)
            .build(),
    )
    .unwrap();
    laptop.start();
    laptop.wait("conflict", |laptop| {
        block_on(laptop.charge().problem())
            .unwrap()
            .contains("UPower")
    });
    block_on(laptop.charge().set_limit(60)).unwrap();
}
