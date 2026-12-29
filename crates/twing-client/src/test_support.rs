//! A private bus, so that tests never touch the system bus. Needs `dbus-daemon`.

use std::{
    fs,
    io::{BufRead, BufReader},
    path::Path,
    process::{Child, Command, Stdio},
};

use futures::executor::block_on;
use tempfile::TempDir;
use zbus::{Connection, connection};

pub struct PrivateBus {
    directory: TempDir,
    process: Child,
    address: String,
}

impl PrivateBus {
    #[expect(clippy::new_without_default, reason = "starts a process")]
    pub fn new() -> Self {
        let directory = TempDir::new().unwrap();
        let config = directory.path().join("bus.conf");
        let services = directory.path().join("services");
        fs::create_dir(&services).unwrap();
        fs::write(
            &config,
            format!(
                r#"<busconfig>
  <type>session</type>
  <listen>unix:tmpdir=/tmp</listen>
  <servicedir>{}</servicedir>
  <policy context="default">
    <allow send_destination="*" eavesdrop="true"/>
    <allow receive_sender="*"/>
    <allow own="*"/>
  </policy>
</busconfig>"#,
                services.display()
            ),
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
            directory,
            process,
            address: address.trim().to_owned(),
        }
    }

    pub fn address(&self) -> &str {
        &self.address
    }

    /// A directory that lives as long as the bus.
    pub fn directory(&self) -> &Path {
        self.directory.path()
    }

    pub fn builder(&self) -> connection::Builder<'static> {
        connection::Builder::address(self.address.as_str())
    }

    pub fn connect(&self) -> Connection {
        block_on(self.builder().build()).unwrap()
    }

    /// Makes the bus run `command` when a call needs the absent service `name`.
    pub fn install_service(&self, name: &str, command: &str) {
        fs::write(
            self.directory().join(format!("services/{name}.service")),
            format!("[D-BUS Service]\nName={name}\nExec={command}\n"),
        )
        .unwrap();
        let connection = self.connect();
        block_on(async {
            zbus::fdo::DBusProxy::new(&connection)
                .await
                .unwrap()
                .reload_config()
                .await
                .unwrap();
        });
    }

    pub fn stop(&mut self) {
        let _ = self.process.kill();
        let _ = self.process.wait();
    }
}

impl Drop for PrivateBus {
    fn drop(&mut self) {
        self.stop();
    }
}
