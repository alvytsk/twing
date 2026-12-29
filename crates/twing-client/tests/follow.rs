//! Following the daemon on a private bus (APP-005).
#![cfg(target_os = "linux")]

use futures::{Stream, StreamExt, executor::block_on};
use twing_client::{Client, Error, NAME, test_support::PrivateBus};
use zbus::{Connection, interface};

const PATH: &str = "/io/github/alvytsk/Twing";

struct FakeDaemon(u8);

#[interface(name = "io.github.alvytsk.Twing.Charge1")]
impl FakeDaemon {
    #[zbus(property)]
    fn limit(&self) -> u8 {
        self.0
    }
    #[zbus(property)]
    fn wanted_limit(&self) -> u8 {
        self.0
    }
    #[zbus(property)]
    fn supported_levels(&self) -> Vec<u8> {
        vec![60, 100]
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

fn start_daemon(bus: &PrivateBus) -> Connection {
    block_on(
        bus.builder()
            .serve_at(PATH, FakeDaemon(60))
            .name(NAME)
            .build(),
    )
    .unwrap()
}

fn next_change(changes: &mut (impl Stream<Item = ()> + Unpin)) {
    block_on(changes.next()).expect("the bus connection ended");
}

#[test]
fn app_005_changes_and_restarts_are_noticed() {
    let bus = PrivateBus::new();
    let client = block_on(Client::connect_to(bus.builder())).unwrap();
    let mut changes = block_on(client.changes()).unwrap();
    assert_eq!(block_on(client.status()), Err(Error::NotRunning));

    let daemon = start_daemon(&bus);
    next_change(&mut changes);
    assert_eq!(block_on(client.status_if_running()).unwrap().limit, 60);

    block_on(async {
        let interface = daemon
            .object_server()
            .interface::<_, FakeDaemon>(PATH)
            .await
            .unwrap();
        interface.get_mut().await.0 = 70;
        let daemon = interface.get().await;
        daemon
            .limit_changed(interface.signal_emitter())
            .await
            .unwrap();
    });
    next_change(&mut changes);
    assert_eq!(block_on(client.status_if_running()).unwrap().limit, 70);

    drop(daemon);
    next_change(&mut changes);
    assert_eq!(block_on(client.status_if_running()), Err(Error::NotRunning));
}

#[test]
fn app_005_a_stopped_daemon_is_not_started() {
    let bus = PrivateBus::new();
    let marker = bus.directory().join("started");
    let command = format!("/bin/sh -c 'touch {}; exit 1'", marker.display());
    bus.install_service(NAME, &command);
    let client = block_on(Client::connect_to(bus.builder())).unwrap();

    assert_eq!(block_on(client.status_if_running()), Err(Error::NotRunning));
    assert!(!marker.exists());
    // The fake service fails at once, so the call fails, but it was started.
    assert_eq!(block_on(client.status()), Err(Error::NotRunning));
    assert!(marker.exists());
}

#[test]
fn changes_end_with_the_connection() {
    let mut bus = PrivateBus::new();
    let client = block_on(Client::connect_to(bus.builder())).unwrap();
    let mut changes = block_on(client.changes()).unwrap();
    bus.stop();
    assert_eq!(block_on(changes.next()), None);
}
