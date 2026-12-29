//! The charge limit and power source as the kernel reports them.

use std::{
    fs, io,
    os::unix::fs::PermissionsExt,
    path::{Path, PathBuf},
};

use tracing::warn;
use twing_core::{ChargeLevel, OpError};

const LIMIT: &str = "charge_control_end_threshold";
/// Name under which our driver registers its battery attribute.
const DRIVER: &str = "twing-mifs";
const CONTROL_DEVICE: &str = "B60BFB48-3E5B-49E4-A0E9-8CFFE1B3434B";
/// Other drivers that can hold the control device.
const OTHER_DRIVERS: [&str; 2] = ["xiaomi_mifs", "bitland-mifs-wmi"];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Reading {
    pub limit: ChargeLevel,
    pub on_ac: bool,
}

pub trait Hardware: Send + Sync + 'static {
    /// Fails with a reason for users if the limit cannot be controlled.
    fn read(&self) -> Result<Reading, String>;
    /// Returns the level read back after the write.
    fn write(&self, level: ChargeLevel) -> Result<ChargeLevel, OpError>;
}

/// The levels of `twing-mifs`. The kernel interface has no way to list them.
pub fn supported_levels() -> Vec<ChargeLevel> {
    [40, 50, 60, 70, 80, 100]
        .into_iter()
        .filter_map(ChargeLevel::new)
        .collect()
}

#[derive(Debug)]
pub struct Sysfs {
    root: PathBuf,
}

impl Sysfs {
    /// `root` is `/sys` except in tests.
    pub fn new(root: impl Into<PathBuf>) -> Self {
        Self { root: root.into() }
    }

    fn supplies(&self) -> Vec<PathBuf> {
        let Ok(entries) = fs::read_dir(self.root.join("class/power_supply")) else {
            return Vec::new();
        };
        let mut supplies: Vec<_> = entries
            .flatten()
            .map(|entry| entry.path())
            // Batteries and chargers of peripherals have device scope.
            .filter(|path| text(&path.join("scope")).as_deref() != Some("Device"))
            .collect();
        supplies.sort();
        supplies
    }

    fn limit_file(&self) -> Result<PathBuf, String> {
        let battery = self
            .supplies()
            .into_iter()
            .find(|path| {
                text(&path.join("type")).as_deref() == Some("Battery") && path.join(LIMIT).exists()
            })
            .ok_or_else(|| self.why_missing())?;
        if !battery.join("extensions").join(DRIVER).exists() {
            return Err(format!(
                "the charge limit is provided by a driver other than {DRIVER}"
            ));
        }
        let file = battery.join(LIMIT);
        let mode = fs::metadata(&file)
            .map_err(|error| format!("the charge limit is not accessible: {error}"))?
            .permissions()
            .mode();
        if mode & 0o200 == 0 {
            return Err(format!("the loaded {DRIVER} driver is read-only"));
        }
        Ok(file)
    }

    fn why_missing(&self) -> String {
        let drivers = self.root.join("bus/wmi/drivers");
        let holds_device = |driver: &str| {
            fs::read_dir(drivers.join(driver)).is_ok_and(|entries| {
                entries.flatten().any(|entry| {
                    entry
                        .file_name()
                        .to_string_lossy()
                        .starts_with(CONTROL_DEVICE)
                })
            })
        };
        match OTHER_DRIVERS.iter().find(|driver| holds_device(driver)) {
            Some(driver) => format!("the {driver} driver holds the firmware device"),
            None => format!("the {DRIVER} driver is not loaded"),
        }
    }

    fn on_ac(&self) -> bool {
        self.supplies().iter().any(|path| {
            text(&path.join("type")).as_deref() == Some("Mains")
                && text(&path.join("online")).as_deref() == Some("1")
        })
    }
}

impl Hardware for Sysfs {
    fn read(&self) -> Result<Reading, String> {
        let limit = read_level(&self.limit_file()?)
            .map_err(|error| format!("the charge limit cannot be read: {error}"))?;
        Ok(Reading {
            limit,
            on_ac: self.on_ac(),
        })
    }

    fn write(&self, level: ChargeLevel) -> Result<ChargeLevel, OpError> {
        let file = self.limit_file().map_err(|reason| {
            warn!("cannot set the charge limit: {reason}");
            OpError::WriteFailed
        })?;
        fs::write(&file, level.percent().to_string())
            .and_then(|()| read_level(&file))
            .map_err(|error| {
                warn!("cannot set the charge limit to {level}: {error}");
                OpError::WriteFailed
            })
    }
}

fn text(path: &Path) -> Option<String> {
    Some(fs::read_to_string(path).ok()?.trim().to_owned())
}

fn read_level(path: &Path) -> io::Result<ChargeLevel> {
    fs::read_to_string(path)?
        .trim()
        .parse()
        .ok()
        .and_then(ChargeLevel::new)
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidData, "not a percentage"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::TempDir;

    fn put(root: &TempDir, path: &str, content: &str) {
        let path = root.path().join(path);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, content).unwrap();
    }

    fn laptop() -> (TempDir, Sysfs) {
        let root = TempDir::new().unwrap();
        put(&root, "class/power_supply/ADP1/type", "Mains\n");
        put(&root, "class/power_supply/ADP1/online", "1\n");
        put(&root, "class/power_supply/BAT0/type", "Battery\n");
        put(&root, "class/power_supply/BAT0/extensions/twing-mifs/x", "");
        put(&root, &format!("class/power_supply/BAT0/{LIMIT}"), "60\n");
        put(&root, "class/power_supply/hid/type", "Battery\n");
        put(&root, "class/power_supply/hid/scope", "Device\n");
        put(&root, "class/power_supply/ucsi/type", "Mains\n");
        put(&root, "class/power_supply/ucsi/scope", "Device\n");
        put(&root, "class/power_supply/ucsi/online", "1\n");
        let sysfs = Sysfs::new(root.path());
        (root, sysfs)
    }

    fn limit_path(root: &TempDir) -> PathBuf {
        root.path().join("class/power_supply/BAT0").join(LIMIT)
    }

    #[test]
    fn reads_limit_and_ac() {
        let (_root, sysfs) = laptop();
        let limit = ChargeLevel::new(60).unwrap();
        assert_eq!(sysfs.read(), Ok(Reading { limit, on_ac: true }));
    }

    #[test]
    fn device_scope_supplies_are_not_ac() {
        let (root, sysfs) = laptop();
        put(&root, "class/power_supply/ADP1/online", "0\n");
        assert!(!sysfs.read().unwrap().on_ac);
    }

    #[test]
    fn dmn_008_write_returns_the_level_read_back() {
        let (root, sysfs) = laptop();
        let level = ChargeLevel::new(70).unwrap();
        assert_eq!(sysfs.write(level), Ok(level));
        assert_eq!(fs::read_to_string(limit_path(&root)).unwrap(), "70");
    }

    #[test]
    fn dmn_009_missing_driver_has_a_reason() {
        let (root, sysfs) = laptop();
        fs::remove_file(limit_path(&root)).unwrap();
        assert!(sysfs.read().unwrap_err().contains("not loaded"));
        put(
            &root,
            &format!("bus/wmi/drivers/xiaomi_mifs/{CONTROL_DEVICE}-4/x"),
            "",
        );
        assert!(sysfs.read().unwrap_err().contains("xiaomi_mifs"));
        let level = ChargeLevel::new(70).unwrap();
        assert_eq!(sysfs.write(level), Err(OpError::WriteFailed));
        assert!(!limit_path(&root).exists(), "must not create the file");
    }

    #[test]
    fn dmn_009_read_only_unknown_and_unreadable_limits_are_unavailable() {
        let (root, sysfs) = laptop();
        fs::write(limit_path(&root), "garbage").unwrap();
        assert!(sysfs.read().unwrap_err().contains("cannot be read"));
        fs::set_permissions(limit_path(&root), fs::Permissions::from_mode(0o444)).unwrap();
        assert!(sysfs.read().unwrap_err().contains("read-only"));
        fs::remove_dir_all(root.path().join("class/power_supply/BAT0/extensions")).unwrap();
        assert!(sysfs.read().unwrap_err().contains("other than"));
    }

    #[test]
    fn empty_system_is_unavailable() {
        let root = TempDir::new().unwrap();
        assert!(Sysfs::new(root.path()).read().is_err());
    }
}
