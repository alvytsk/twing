//! What the daemon remembers across restarts.

use std::{
    fs::{self, File},
    io::{self, Write},
    path::PathBuf,
};

use serde::{Deserialize, Serialize};
use tracing::warn;
use twing_core::{ChargeLevel, Remembered, TopUpPhase};

use crate::hardware::supported_levels;

const VERSION: u32 = 1;

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Contents {
    version: u32,
    limit: u8,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    full_charge: Option<Phase>,
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
enum Phase {
    WaitingForAc,
    Active,
}

#[derive(Debug)]
pub struct Store {
    directory: PathBuf,
}

impl Store {
    pub fn new(directory: impl Into<PathBuf>) -> Self {
        Self {
            directory: directory.into(),
        }
    }

    fn path(&self) -> PathBuf {
        self.directory.join("state.toml")
    }

    /// Returns `None` if there is no usable state. An unusable file is kept
    /// under another name.
    pub fn load(&self) -> Option<Remembered> {
        let reason = match fs::read_to_string(self.path()) {
            Ok(text) => match parse(&text) {
                Ok(remembered) => return Some(remembered),
                Err(reason) => reason,
            },
            Err(error) if error.kind() == io::ErrorKind::NotFound => return None,
            Err(error) => error.to_string(),
        };
        let kept = self.directory.join("state.toml.damaged");
        match fs::rename(self.path(), &kept) {
            Ok(()) => warn!(
                "ignoring damaged state, kept as {}: {reason}",
                kept.display()
            ),
            Err(error) => warn!("ignoring damaged state: {reason}; cannot rename it: {error}"),
        }
        None
    }

    /// Replaces the file in one step, so a crash leaves the old or new state.
    pub fn save(&self, remembered: Remembered) -> io::Result<()> {
        let contents = Contents {
            version: VERSION,
            limit: remembered.wanted.percent(),
            full_charge: remembered.top_up.map(|phase| match phase {
                TopUpPhase::WaitingForAc => Phase::WaitingForAc,
                TopUpPhase::Active => Phase::Active,
            }),
        };
        let text = toml::to_string(&contents).map_err(io::Error::other)?;
        let temporary = self.directory.join("state.toml.new");
        let mut file = File::create(&temporary)?;
        file.write_all(text.as_bytes())?;
        file.sync_all()?;
        fs::rename(&temporary, self.path())?;
        File::open(&self.directory)?.sync_all()
    }
}

fn parse(text: &str) -> Result<Remembered, String> {
    let contents: Contents = toml::from_str(text).map_err(|error| error.message().to_owned())?;
    if contents.version != VERSION {
        return Err(format!("unknown version {}", contents.version));
    }
    let wanted = ChargeLevel::new(contents.limit)
        .filter(|level| supported_levels().contains(level))
        .ok_or_else(|| format!("unsupported limit {}", contents.limit))?;
    Ok(Remembered {
        wanted,
        top_up: contents.full_charge.map(|phase| match phase {
            Phase::WaitingForAc => TopUpPhase::WaitingForAc,
            Phase::Active => TopUpPhase::Active,
        }),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::TempDir;

    fn remembered(limit: u8, top_up: Option<TopUpPhase>) -> Remembered {
        Remembered {
            wanted: ChargeLevel::new(limit).unwrap(),
            top_up,
        }
    }

    #[test]
    fn dmn_001_dmn_003_state_survives() {
        let directory = TempDir::new().unwrap();
        let store = Store::new(directory.path());
        assert_eq!(store.load(), None);
        for top_up in [
            None,
            Some(TopUpPhase::Active),
            Some(TopUpPhase::WaitingForAc),
        ] {
            store.save(remembered(60, top_up)).unwrap();
            assert_eq!(store.load(), Some(remembered(60, top_up)));
        }
    }

    #[test]
    fn dmn_002_damaged_state_is_kept_and_ignored() {
        for text in [
            "",
            "limit",
            "version = 2\nlimit = 60\n",
            "version = 1\nlimit = 90\n",
            "version = 1\nlimit = 300\n",
            "version = 1\nlimit = 60\nfull_charge = \"soon\"\n",
            "version = 1\nlimit = 60\nextra = 1\n",
        ] {
            let directory = TempDir::new().unwrap();
            let store = Store::new(directory.path());
            fs::write(store.path(), text).unwrap();
            assert_eq!(store.load(), None, "{text:?}");
            assert!(!store.path().exists());
            let kept = fs::read_to_string(directory.path().join("state.toml.damaged"));
            assert_eq!(kept.unwrap(), text);
        }
    }

    #[test]
    fn interrupted_save_keeps_the_old_state() {
        let directory = TempDir::new().unwrap();
        let store = Store::new(directory.path());
        store.save(remembered(60, None)).unwrap();
        fs::write(directory.path().join("state.toml.new"), "version = 1\nlim").unwrap();
        assert_eq!(store.load(), Some(remembered(60, None)));
        store.save(remembered(70, None)).unwrap();
        assert_eq!(store.load(), Some(remembered(70, None)));
    }

    #[test]
    fn failed_save_is_reported() {
        let store = Store::new("/nonexistent/twing");
        assert!(store.save(remembered(60, None)).is_err());
    }
}
