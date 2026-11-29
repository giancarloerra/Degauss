//! The ten most recently handed-off game launches.
//!
//! This is runtime state, not a preference and not a copy of presentation
//! data. The originating system and exact launch target are enough to ask the
//! current cache for the name, artwork and metadata again when the collection
//! is opened.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::browse::Launch;
use crate::error::{DegaussError, Result};
use crate::settings::{SaveLabels, SaveOutcome};

const FORMAT: u32 = 1;
pub const CAP: usize = 10;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Entry {
    pub system: String,
    pub launch: Launch,
    pub name: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct History {
    format: u32,
    pub entries: Vec<Entry>,
}

impl Default for History {
    fn default() -> Self {
        Self {
            format: FORMAT,
            entries: Vec::new(),
        }
    }
}

const LABELS: SaveLabels = SaveLabels {
    creating_temporary: "creating temporary launch history",
    writing_temporary: "writing temporary launch history",
    flushing_temporary: "flushing temporary launch history",
    writing: "writing launch history",
    no_file_name: "launch-history path has no file name",
    could_not_reserve: "could not reserve a temporary launch-history file",
    installing: "installing launch history",
    flushing_directory: "flushing launch-history directory",
};

pub fn path_beside(settings_path: &Path) -> PathBuf {
    settings_path
        .parent()
        .unwrap_or_else(|| Path::new("."))
        .join("last-played.toml")
}

impl History {
    /// A missing file is the normal empty state. A malformed or unsupported
    /// file is an error so it cannot be mistaken for an empty history and
    /// overwritten on the next launch.
    pub fn load(path: &Path) -> Result<Self> {
        let text = match std::fs::read_to_string(path) {
            Ok(text) => text,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                return Ok(Self::default())
            }
            Err(error) => return Err(DegaussError::io("reading launch history", path, error)),
        };
        let mut history: Self = toml::from_str(&text)
            .map_err(|error| DegaussError::malformed("launch history", path, error.to_string()))?;
        if history.format != FORMAT {
            return Err(DegaussError::unsupported(
                "launch history",
                format!(
                    "{} uses format {}; this build reads format {FORMAT}",
                    path.display(),
                    history.format
                ),
            ));
        }
        history.entries.truncate(CAP);
        Ok(history)
    }

    pub fn remember(&mut self, entry: Entry) {
        self.entries
            .retain(|held| held.system != entry.system || held.launch != entry.launch);
        self.entries.insert(0, entry);
        self.entries.truncate(CAP);
    }

    pub fn save(&self, path: &Path) -> Result<SaveOutcome> {
        let text = toml::to_string_pretty(self)
            .map_err(|error| DegaussError::malformed("launch history", path, error.to_string()))?;
        crate::settings::install_beside_settings(&LABELS, path, &text)
    }
}

/// Update only after the launch command has been handed to MiSTer. Loading
/// again here preserves a clear malformed-file failure and prevents a stale
/// in-memory snapshot from overwriting a newer bounded history.
pub fn record(path: &Path, entry: Entry) -> Result<SaveOutcome> {
    let mut history = History::load(path)?;
    history.remember(entry);
    history.save(path)
}

/// One logical launch identity per game. This is independent of the bounded
/// Last Played list and stores neither timestamps nor a log of sessions.
#[derive(Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Played {
    games: BTreeMap<String, BTreeSet<String>>,
}

impl Played {
    pub fn contains(&self, system: &str, launch: &Launch) -> bool {
        self.games
            .get(system)
            .is_some_and(|games| games.contains(&crate::game_launch_cores::key(launch)))
    }

    fn mark(&mut self, entry: &Entry) -> bool {
        self.games
            .entry(entry.system.clone())
            .or_default()
            .insert(crate::game_launch_cores::key(&entry.launch))
    }

    pub fn seed(recent: &Path, history: &History) -> Result<SaveOutcome> {
        let path = recent.with_file_name("played-games.toml");
        if history.entries.is_empty()
            || path
                .try_exists()
                .map_err(|e| DegaussError::io("checking played games", &path, e))?
        {
            return Ok(SaveOutcome::Durable);
        }
        let mut played = Self::default();
        for entry in &history.entries {
            played.mark(entry);
        }
        played.save(&path)
    }

    /// Seed an installation without played marks from its current Last Played
    /// file. Never treat an unreadable existing ledger as an empty one.
    pub fn load(recent: &Path) -> Result<Self> {
        let path = recent.with_file_name("played-games.toml");
        match std::fs::read_to_string(&path) {
            Ok(text) => toml::from_str(&text)
                .map_err(|e| DegaussError::malformed("played games", &path, e.to_string())),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                let mut played = Self::default();
                for entry in History::load(recent)?.entries {
                    played.mark(&entry);
                }
                Ok(played)
            }
            Err(e) => Err(DegaussError::io("reading played games", &path, e)),
        }
    }

    pub fn record(recent: &Path, entry: &Entry) -> Result<SaveOutcome> {
        let path = recent.with_file_name("played-games.toml");
        let mut played = Self::load(recent)?;
        if !played.mark(entry)
            && path
                .try_exists()
                .map_err(|e| DegaussError::io("checking played games", &path, e))?
        {
            return Ok(SaveOutcome::Durable);
        }
        played.save(&path)
    }

    fn save(&self, path: &Path) -> Result<SaveOutcome> {
        let text = toml::to_string(self)
            .map_err(|e| DegaussError::malformed("played games", path, e.to_string()))?;
        crate::settings::install_beside_settings(&LABELS, path, &text)
    }
}

/// Stable within the persisted identity contract and suitable for locating a
/// row again after a search or a return from a game. It is not shown.
pub fn entry_key(entry: &Entry) -> String {
    format!(
        "{}|{}",
        entry.system,
        crate::game_launch_cores::key(&entry.launch)
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn directory(tag: &str) -> PathBuf {
        let path =
            std::env::temp_dir().join(format!("degauss-history-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&path);
        std::fs::create_dir(&path).unwrap();
        path
    }

    fn entry(system: &str, game: &str) -> Entry {
        Entry {
            system: system.to_string(),
            launch: Launch::File(PathBuf::from(format!("/games/{system}/{game}"))),
            name: game.to_string(),
        }
    }

    #[test]
    fn played_seeds_from_recent_keeps_all_games_and_does_not_touch_recent() {
        let root = directory("played");
        let path = root.join("last-played.toml");
        let old = entry("NES", "One.nes");
        record(&path, old.clone()).unwrap();
        let recent = std::fs::read(&path).unwrap();
        Played::seed(&path, &History::load(&path).unwrap()).unwrap();
        assert!(path.with_file_name("played-games.toml").is_file());
        assert!(Played::load(&path)
            .unwrap()
            .contains(&old.system, &old.launch));
        for i in 0..16 {
            Played::record(&path, &entry("NES", &format!("Game{i}.nes"))).unwrap();
        }
        Played::record(&path, &old).unwrap();
        let held = Played::load(&path).unwrap();
        assert_eq!(held.games["NES"].len(), 17);
        assert!(!held.contains("SNES", &old.launch));
        assert_eq!(std::fs::read(&path).unwrap(), recent);
        let ledger = path.with_file_name("played-games.toml");
        std::fs::write(&ledger, "broken = [").unwrap();
        assert!(Played::record(&path, &old).is_err());
        assert_eq!(std::fs::read(&ledger).unwrap(), b"broken = [");
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn missing_history_is_empty_and_round_trips() {
        let root = directory("roundtrip");
        let path = root.join("last-played.toml");
        let mut history = History::load(&path).unwrap();
        assert!(history.entries.is_empty());
        history.remember(entry("NES", "One.nes"));
        history.save(&path).unwrap();
        assert_eq!(History::load(&path).unwrap(), history);
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn replay_moves_to_front_and_eleven_unique_games_keep_ten() {
        let mut history = History::default();
        for index in 0..11 {
            history.remember(entry("NES", &format!("Game {index}.nes")));
        }
        assert_eq!(history.entries.len(), CAP);
        assert_eq!(history.entries[0].name, "Game 10.nes");
        assert_eq!(history.entries[9].name, "Game 1.nes");

        let replay = history.entries[7].clone();
        history.remember(replay.clone());
        assert_eq!(history.entries.len(), CAP);
        assert_eq!(history.entries[0], replay);
    }

    #[test]
    fn same_target_in_two_systems_remains_distinct() {
        let launch = Launch::File(PathBuf::from("/games/shared/Game.rom"));
        let mut history = History::default();
        history.remember(Entry {
            system: "First".into(),
            launch: launch.clone(),
            name: "Game".into(),
        });
        history.remember(Entry {
            system: "Second".into(),
            launch,
            name: "Game".into(),
        });
        assert_eq!(history.entries.len(), 2);
        assert_ne!(
            entry_key(&history.entries[0]),
            entry_key(&history.entries[1])
        );
    }

    #[test]
    fn every_supported_launch_identity_round_trips_exactly() {
        let root = directory("launch-identities");
        let path = root.join("last-played.toml");
        let entries = vec![
            entry("NES", "Ordinary.nes"),
            Entry {
                system: "Arcade".into(),
                launch: Launch::File(PathBuf::from("/games/_Arcade/Example.mra")),
                name: "Arcade Example".into(),
            },
            Entry {
                system: "PSX".into(),
                launch: Launch::File(PathBuf::from("/games/PSX/Example.mgl")),
                name: "Disc Set".into(),
            },
            Entry {
                system: "SNES".into(),
                launch: Launch::File(PathBuf::from("/games/SNES/Collection.zip/Folder/Game.sfc")),
                name: "Archived Game".into(),
            },
            Entry {
                system: "Amiga".into(),
                launch: Launch::AmigaVision {
                    install: PathBuf::from("/games/Amiga/AmigaVision"),
                    title: "The Settlers".into(),
                },
                name: "The Settlers".into(),
            },
        ];
        let history = History {
            format: FORMAT,
            entries: entries.clone(),
        };
        history.save(&path).unwrap();
        assert_eq!(History::load(&path).unwrap().entries, entries);
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn malformed_history_is_not_replaced_by_recording() {
        let root = directory("malformed");
        let path = root.join("last-played.toml");
        std::fs::write(&path, "not = [valid").unwrap();
        let before = std::fs::read(&path).unwrap();
        assert!(record(&path, entry("NES", "One.nes")).is_err());
        assert_eq!(std::fs::read(&path).unwrap(), before);
        std::fs::remove_dir_all(root).unwrap();
    }
}
