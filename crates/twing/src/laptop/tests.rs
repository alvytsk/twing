//! The backend on a private bus with a fake `twingd` and a fake UPower.

use std::{
    sync::{
        Arc,
        atomic::{AtomicU32, Ordering},
    },
    thread,
    time::{Duration, Instant},
};

use futures::executor::block_on;
use twing_client::{NAME, test_support::PrivateBus};
use zbus::{DBusError, interface, object_server::SignalEmitter};

use super::*;

const DAEMON_PATH: &str = "/io/github/alvytsk/Twing";
const BATTERY_PATH: &str = "/org/freedesktop/UPower/devices/battery_BAT0";
const MOUSE_PATH: &str = "/org/freedesktop/UPower/devices/mouse";
const ID: OperationId = OperationId(7);

#[derive(Debug, DBusError)]
#[zbus(prefix = "io.github.alvytsk.Twing.Error")]
enum Refusal {
    #[zbus(error)]
    ZBus(zbus::Error),
    NotAuthorized(String),
    WriteFailed(String),
}

#[derive(Clone, Copy)]
enum Behaviour {
    Works,
    Denies,
    RejectsWrites,
}

struct FakeDaemon {
    behaviour: Behaviour,
    limit: u8,
    commands: Arc<AtomicU32>,
}

#[interface(name = "io.github.alvytsk.Twing.Charge1")]
impl FakeDaemon {
    async fn set_limit(
        &mut self,
        level: u8,
        #[zbus(signal_emitter)] emitter: SignalEmitter<'_>,
    ) -> Result<(), Refusal> {
        self.commands.fetch_add(1, Ordering::SeqCst);
        match self.behaviour {
            Behaviour::Works => {}
            Behaviour::Denies => return Err(Refusal::NotAuthorized("denied".to_owned())),
            Behaviour::RejectsWrites => {
                return Err(Refusal::WriteFailed("the hardware rejected it".to_owned()));
            }
        }
        self.limit = level;
        self.limit_changed(&emitter).await?;
        Ok(())
    }

    /// Never answers. The interface stays readable.
    async fn start_full_charge(&self) -> Result<(), Refusal> {
        self.commands.fetch_add(1, Ordering::SeqCst);
        std::future::pending().await
    }

    #[zbus(property)]
    fn limit(&self) -> u8 {
        self.limit
    }

    #[zbus(property)]
    fn wanted_limit(&self) -> u8 {
        self.limit
    }

    #[zbus(property)]
    fn supported_levels(&self) -> Vec<u8> {
        vec![40, 50, 60, 70, 80, 100]
    }

    #[zbus(property)]
    fn state(&self) -> String {
        "limited".to_owned()
    }

    #[zbus(property)]
    fn problem(&self) -> String {
        String::new()
    }
}

struct FakeUpower {
    on_battery: bool,
}

#[interface(name = "org.freedesktop.UPower")]
impl FakeUpower {
    fn enumerate_devices(&self) -> Vec<OwnedObjectPath> {
        // The mouse comes first, to show that order does not matter.
        vec![
            MOUSE_PATH.try_into().unwrap(),
            BATTERY_PATH.try_into().unwrap(),
        ]
    }

    #[zbus(property)]
    fn on_battery(&self) -> bool {
        self.on_battery
    }
}

struct FakeDevice {
    laptop: bool,
    percent: f64,
    reads: Arc<AtomicU32>,
}

#[interface(name = "org.freedesktop.UPower.Device")]
impl FakeDevice {
    #[zbus(property, name = "Type")]
    fn kind(&self) -> u32 {
        self.reads.fetch_add(1, Ordering::SeqCst);
        if self.laptop { 2 } else { 5 }
    }

    #[zbus(property)]
    fn power_supply(&self) -> bool {
        self.laptop
    }

    #[zbus(property)]
    fn percentage(&self) -> f64 {
        self.percent
    }

    #[zbus(property)]
    fn state(&self) -> u32 {
        5
    }

    #[zbus(property)]
    fn energy(&self) -> f64 {
        35.621
    }

    #[zbus(property)]
    fn energy_full(&self) -> f64 {
        71.934
    }

    #[zbus(property)]
    fn energy_full_design(&self) -> f64 {
        68.224
    }

    #[zbus(property)]
    fn energy_rate(&self) -> f64 {
        0.
    }

    #[zbus(property)]
    fn charge_cycles(&self) -> i32 {
        -1
    }
}

struct Laptop {
    bus: PrivateBus,
    requests: UnboundedSender<Request>,
    updates: UnboundedReceiver<Update>,
    snapshot: Snapshot,
    /// Snapshots and results in the order they arrived.
    results: Vec<(OperationId, Result<(), OpError>, Snapshot)>,
    commands: Arc<AtomicU32>,
    battery_reads: Arc<AtomicU32>,
}

impl Laptop {
    /// Starts the backend. Services started before this are there from the
    /// beginning.
    fn start(prepare: impl FnOnce(&mut Self)) -> Self {
        let (requests, request_rx) = mpsc::unbounded();
        let (update_tx, updates) = mpsc::unbounded();
        let mut laptop = Self {
            bus: PrivateBus::new(),
            requests,
            updates,
            snapshot: unknown(),
            results: Vec::new(),
            commands: Arc::default(),
            battery_reads: Arc::default(),
        };
        prepare(&mut laptop);
        let address = laptop.bus.address().to_owned();
        thread::spawn(move || {
            let bus = move || connection::Builder::address(address.as_str());
            block_on(run(bus, request_rx, update_tx));
        });
        laptop
    }

    fn daemon(&self, behaviour: Behaviour, limit: u8) -> Connection {
        let daemon = FakeDaemon {
            behaviour,
            limit,
            commands: self.commands.clone(),
        };
        block_on(
            self.bus
                .builder()
                .serve_at(DAEMON_PATH, daemon)
                .name(NAME)
                .build(),
        )
        .unwrap()
    }

    fn upower(&self, percent: f64) -> Connection {
        let device = |laptop, percent| FakeDevice {
            laptop,
            percent,
            reads: if laptop {
                self.battery_reads.clone()
            } else {
                Arc::default()
            },
        };
        block_on(
            self.bus
                .builder()
                .serve_at(UPOWER_PATH, FakeUpower { on_battery: false })
                .serve_at(BATTERY_PATH, device(true, percent))
                .serve_at(MOUSE_PATH, device(false, 11.))
                .name(UPOWER)
                .build(),
        )
        .unwrap()
    }

    fn send(&self, request: Request) {
        self.requests.unbounded_send(request).unwrap();
    }

    fn receive(&mut self) {
        while let Ok(update) = self.updates.try_recv() {
            match update {
                Update::Backend(BackendEvent::Snapshot(snapshot)) => {
                    assert!(snapshot.revision > self.snapshot.revision);
                    self.snapshot = snapshot;
                }
                Update::Backend(BackendEvent::OperationFinished { id, result }) => {
                    self.results.push((id, result, self.snapshot.clone()));
                }
                Update::Sim(_) => panic!("the real laptop has no simulator"),
            }
        }
    }

    #[track_caller]
    fn wait_up_to(&mut self, seconds: u64, what: &str, done: impl Fn(&Self) -> bool) {
        let start = Instant::now();
        loop {
            self.receive();
            if done(self) {
                return;
            }
            assert!(
                start.elapsed() < Duration::from_secs(seconds),
                "no {what}: {:?} {:?}",
                self.snapshot,
                self.results
            );
            thread::sleep(Duration::from_millis(5));
        }
    }

    #[track_caller]
    fn wait(&mut self, what: &str, done: impl Fn(&Self) -> bool) {
        self.wait_up_to(5, what, done);
    }

    #[track_caller]
    fn wait_for_limit(&mut self, limit: u8) {
        self.wait("limit", |laptop| laptop.limit() == Some(limit));
    }

    #[track_caller]
    fn wait_for_percent(&mut self, percent: Option<u8>) {
        self.wait("battery reading", |laptop| {
            laptop.snapshot.battery.percent == percent
        });
    }

    #[track_caller]
    fn wait_for_reason(&mut self, reason: &str) {
        self.wait("reason", |laptop| {
            laptop.snapshot.charge.as_ref().err().map(String::as_str) == Some(reason)
        });
    }

    fn limit(&self) -> Option<u8> {
        self.snapshot.limit().map(ChargeLevel::percent)
    }
}

fn set(limit: u8) -> Request {
    Request::Command(ID, Command::SetLimit(ChargeLevel::new(limit).unwrap()))
}

/// Changes a fake device and sends the signal.
fn change_percent(upower: &Connection, path: &str, percent: f64) {
    block_on(async {
        let device = upower
            .object_server()
            .interface::<_, FakeDevice>(path)
            .await
            .unwrap();
        device.get_mut().await.percent = percent;
        let changed = device.get().await;
        changed
            .percentage_changed(device.signal_emitter())
            .await
            .unwrap();
    });
}

#[test]
fn app_002_reads_the_laptops_own_battery() {
    let mut upower = None;
    let mut laptop = Laptop::start(|laptop| upower = Some(laptop.upower(50.)));
    laptop.wait_for_percent(Some(50));
    assert_eq!(
        laptop.snapshot.battery,
        Battery {
            percent: Some(50),
            status: Some(ChargeStatus::NotCharging),
            power_mw: Some(0),
            energy_now_mwh: Some(35_621),
            energy_full_mwh: Some(71_934),
            energy_design_mwh: Some(68_224),
            cycles: None,
        }
    );
    assert_eq!(laptop.snapshot.power_source, Some(PowerSource::Ac));
}

#[test]
fn app_002_follows_battery_and_adapter() {
    let mut upower = None;
    let mut laptop = Laptop::start(|laptop| upower = Some(laptop.upower(50.)));
    let upower = upower.unwrap();
    laptop.wait_for_percent(Some(50));

    // The mouse causes no reading. Signals arrive in order.
    let before = laptop.battery_reads.load(Ordering::SeqCst);
    change_percent(&upower, MOUSE_PATH, 10.);
    change_percent(&upower, BATTERY_PATH, 51.);
    laptop.wait_for_percent(Some(51));
    assert_eq!(laptop.battery_reads.load(Ordering::SeqCst), before + 1);

    block_on(async {
        let manager = upower
            .object_server()
            .interface::<_, FakeUpower>(UPOWER_PATH)
            .await
            .unwrap();
        manager.get_mut().await.on_battery = true;
        let changed = manager.get().await;
        changed
            .on_battery_changed(manager.signal_emitter())
            .await
            .unwrap();
    });
    laptop.wait("power source", |laptop| {
        laptop.snapshot.power_source == Some(PowerSource::Battery)
    });
}

#[test]
fn app_003_services_are_independent_and_may_return() {
    let mut laptop = Laptop::start(|_| {});
    laptop.wait_for_reason("twingd is not running");
    assert_eq!(laptop.snapshot.battery, Battery::default());

    let upower = laptop.upower(50.);
    laptop.wait_for_percent(Some(50));
    laptop.wait_for_reason("twingd is not running");
    let _daemon = laptop.daemon(Behaviour::Works, 60);
    laptop.wait_for_limit(60);

    drop(upower);
    laptop.wait_for_percent(None);
    assert_eq!(laptop.snapshot.power_source, None);
    assert_eq!(laptop.limit(), Some(60));
}

#[test]
fn app_004_a_change_is_shown_before_its_result() {
    let mut daemon = None;
    let mut laptop = Laptop::start(|laptop| daemon = Some(laptop.daemon(Behaviour::Works, 80)));
    laptop.wait_for_limit(80);
    laptop.send(set(60));
    laptop.wait("result", |laptop| !laptop.results.is_empty());
    let (id, result, snapshot) = laptop.results.remove(0);
    assert_eq!((id, result), (ID, Ok(())));
    assert_eq!(snapshot.limit().map(ChargeLevel::percent), Some(60));
}

#[test]
fn app_004_refusals_keep_the_limit() {
    for (behaviour, error) in [
        (Behaviour::Denies, OpError::NotAuthorized),
        (
            Behaviour::RejectsWrites,
            OpError::Other("the hardware rejected it".to_owned()),
        ),
    ] {
        let mut daemon = None;
        let mut laptop = Laptop::start(|laptop| daemon = Some(laptop.daemon(behaviour, 80)));
        laptop.wait_for_limit(80);
        laptop.send(set(60));
        laptop.wait("result", |laptop| !laptop.results.is_empty());
        assert_eq!(laptop.results[0].1, Err(error));
        assert_eq!(laptop.limit(), Some(80));
        assert_eq!(laptop.commands.load(Ordering::SeqCst), 1);
    }
}

#[test]
fn app_004_no_answer_is_reported_once() {
    let mut services = None;
    let mut laptop = Laptop::start(|laptop| {
        services = Some((laptop.daemon(Behaviour::Works, 80), laptop.upower(50.)));
    });
    laptop.wait_for_limit(80);
    laptop.wait_for_percent(Some(50));
    laptop.send(Request::Command(ID, Command::StartTopUp));
    // Battery readings go on meanwhile.
    change_percent(&services.as_ref().unwrap().1, BATTERY_PATH, 51.);
    laptop.wait_for_percent(Some(51));
    assert!(laptop.results.is_empty());
    laptop.wait_up_to(15, "result", |laptop| !laptop.results.is_empty());
    assert_eq!(laptop.results[0].1, Err(OpError::NoAnswer));
    assert_eq!(laptop.commands.load(Ordering::SeqCst), 1);
    assert_eq!(laptop.limit(), Some(80));
}

#[test]
fn app_005_follows_changes_and_restarts() {
    let mut daemon = None;
    let mut laptop = Laptop::start(|laptop| daemon = Some(laptop.daemon(Behaviour::Works, 80)));
    laptop.wait_for_limit(80);

    // As twingctl does it.
    let other = block_on(Client::connect_to(laptop.bus.builder())).unwrap();
    block_on(other.change(Change::SetLimit(70))).unwrap();
    laptop.wait_for_limit(70);

    drop(daemon);
    laptop.wait_for_reason("twingd is not running");
    let _daemon = laptop.daemon(Behaviour::Works, 60);
    laptop.wait_for_limit(60);
}

#[test]
fn app_005_a_stopped_daemon_is_started_only_on_request() {
    let mut daemon = None;
    let mut laptop = Laptop::start(|laptop| daemon = Some(laptop.daemon(Behaviour::Works, 80)));
    laptop.wait_for_limit(80);
    let marker = laptop.bus.directory().join("started");
    let command = format!("/bin/sh -c 'touch {}; exit 1'", marker.display());
    laptop.bus.install_service(NAME, &command);

    drop(daemon);
    laptop.wait_for_reason("twingd is not running");
    // The backend has handled every earlier signal once it shows this.
    let upower = laptop.upower(50.);
    laptop.wait_for_percent(Some(50));
    change_percent(&upower, BATTERY_PATH, 51.);
    laptop.wait_for_percent(Some(51));
    assert!(!marker.exists());

    laptop.send(Request::Refresh);
    laptop.wait("start", |_| marker.exists());
}

#[test]
fn app_006_hidden_windows_read_no_battery_and_catch_up() {
    let mut upower = None;
    let mut laptop = Laptop::start(|laptop| upower = Some(laptop.upower(50.)));
    let upower = upower.unwrap();
    laptop.wait_for_percent(Some(50));
    laptop.send(Request::SetVisible(false));
    // The daemon is followed even now, which also shows that the request
    // before it has been handled.
    let _daemon = laptop.daemon(Behaviour::Works, 60);
    laptop.wait_for_limit(60);

    let before = laptop.battery_reads.load(Ordering::SeqCst);
    change_percent(&upower, BATTERY_PATH, 49.);
    thread::sleep(Duration::from_millis(200));
    laptop.receive();
    assert_eq!(laptop.snapshot.battery.percent, Some(50));
    assert_eq!(laptop.battery_reads.load(Ordering::SeqCst), before);

    laptop.send(Request::SetVisible(true));
    laptop.wait_for_percent(Some(49));
}

#[test]
fn a_lost_bus_ends_the_operation() {
    let mut daemon = None;
    let mut laptop = Laptop::start(|laptop| daemon = Some(laptop.daemon(Behaviour::Works, 80)));
    laptop.wait_for_limit(80);
    laptop.send(Request::Command(ID, Command::StartTopUp));
    let commands = laptop.commands.clone();
    laptop.wait("command", |_| commands.load(Ordering::SeqCst) == 1);
    laptop.bus.stop();
    laptop.wait("result", |laptop| !laptop.results.is_empty());
    assert_eq!(laptop.results[0].1, Err(OpError::NoAnswer));
    laptop.wait_for_reason("the connection to the system bus was lost");

    // Later commands fail at once instead of waiting forever.
    laptop.send(set(60));
    laptop.wait("result", |laptop| laptop.results.len() == 2);
    assert!(matches!(laptop.results[1].1, Err(OpError::Unavailable(_))));
}

#[test]
fn every_daemon_state_is_understood() {
    let read = |state: &str, limit, problem: &str| {
        charge_control(Ok(Status {
            limit,
            wanted: 60,
            supported: vec![60, 100],
            state: state.to_owned(),
            problem: problem.to_owned(),
        }))
    };
    let target = ChargeLevel::new(60).unwrap();
    for (state, policy) in [
        ("limited", PolicyState::Limited),
        (
            "waiting-for-ac",
            PolicyState::TopUp {
                restore: target,
                phase: TopUpPhase::WaitingForAc,
            },
        ),
        (
            "full-charge",
            PolicyState::TopUp {
                restore: target,
                phase: TopUpPhase::Active,
            },
        ),
        ("restoring", PolicyState::Restoring { target }),
    ] {
        let charge = read(state, 100, "UPower interferes").unwrap();
        assert_eq!(charge.policy, policy);
        assert_eq!(charge.warning.as_deref(), Some("UPower interferes"));
    }
    let failed = read("restore-failed", 100, "rejected").unwrap();
    let error = OpError::Other("rejected".to_owned());
    assert_eq!(failed.policy, PolicyState::RestoreFailed { target, error });
    assert_eq!(failed.warning, None, "shown once");

    assert_eq!(read("unavailable", 0, "no driver"), Err("no driver".into()));
    assert!(read("owl", 60, "").unwrap_err().contains("owl"));
    assert!(read("limited", 0, "").is_err(), "0 is not a limit");
}
