//! Persistent Top-8 Tempest High Score Table & Highest Unlocked Wave.
//!
//! Uses authentic 1981 Atari Tempest default initials (`ALSCOR.MAC:SCOINI`) and stores
//! records in the OS user data directory (Linux XDG, macOS Application Support, Windows APPDATA).

use std::fs;
use std::path::PathBuf;

pub const MAX_HIGH_SCORES: usize = 8;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HighScoreEntry {
    pub initials: [char; 3],
    pub score: u32,
}

impl HighScoreEntry {
    pub fn initials_str(&self) -> String {
        self.initials.iter().collect()
    }
}

#[derive(Clone, Debug)]
pub struct HighScoreTable {
    pub entries: Vec<HighScoreEntry>,
    /// Highest wave completed (unlocks starting levels on the Skill-Step screen).
    pub max_wave_reached: usize,
}

impl Default for HighScoreTable {
    /// Original 1981 Atari Tempest ROM default table (`ALSCO2.MAC:578`: `SCOINI`).
    /// Includes Dave Theurer (`TFD`) and the Atari Tempest dev team at iconic `10101`+.
    fn default() -> Self {
        Self {
            entries: vec![
                HighScoreEntry { initials: ['D', 'J', 'E'], score: 18500 },
                HighScoreEntry { initials: ['S', 'E', 'D'], score: 16200 },
                HighScoreEntry { initials: ['R', 'R', 'R'], score: 14800 },
                HighScoreEntry { initials: ['H', 'P', 'M'], score: 13100 },
                HighScoreEntry { initials: ['T', 'F', 'D'], score: 12000 },
                HighScoreEntry { initials: ['L', 'D', 'S'], score: 11200 },
                HighScoreEntry { initials: ['P', 'J', 'M'], score: 10500 },
                HighScoreEntry { initials: ['H', 'E', 'B'], score: 10101 },
            ],
            max_wave_reached: 9,
        }
    }
}

impl HighScoreTable {
    fn save_path() -> Option<PathBuf> {
        #[cfg(target_os = "macos")]
        let base = std::env::var_os("HOME")
            .map(|h| PathBuf::from(h).join("Library/Application Support"))?;

        #[cfg(target_os = "windows")]
        let base = std::env::var_os("APPDATA")
            .or_else(|| std::env::var_os("USERPROFILE"))
            .map(PathBuf::from)?;

        #[cfg(not(any(target_os = "macos", target_os = "windows")))]
        let base = std::env::var_os("XDG_DATA_HOME")
            .map(PathBuf::from)
            .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".local/share")))?;

        Some(base.join("tempest").join("highscores.txt"))
    }

    pub fn load() -> Self {
        let Some(path) = Self::save_path() else {
            return Self::default();
        };
        let Ok(text) = fs::read_to_string(&path) else {
            return Self::default();
        };
        let mut entries = Vec::new();
        let mut max_wave = 9usize;
        for line in text.lines() {
            if let Some(rest) = line.strip_prefix("MAXWAVE\t") {
                if let Ok(w) = rest.trim().parse::<usize>() {
                    max_wave = w.clamp(1, 99);
                }
                continue;
            }
            let parts: Vec<&str> = line.split('\t').collect();
            if parts.len() != 2 {
                continue;
            }
            let mut chars = parts[0].chars();
            let initials = [
                chars.next().unwrap_or(' '),
                chars.next().unwrap_or(' '),
                chars.next().unwrap_or(' '),
            ];
            if let Ok(score) = parts[1].parse::<u32>() {
                if score > 0 {
                    entries.push(HighScoreEntry { initials, score });
                }
            }
        }
        if entries.is_empty() {
            Self::default()
        } else {
            entries.sort_by(|a, b| b.score.cmp(&a.score));
            entries.truncate(MAX_HIGH_SCORES);
            Self {
                entries,
                max_wave_reached: max_wave,
            }
        }
    }

    pub fn save(&self) {
        let Some(path) = Self::save_path() else {
            return;
        };
        let mut out = format!("MAXWAVE\t{}\n", self.max_wave_reached);
        for e in &self.entries {
            out.push_str(&format!("{}\t{}\n", e.initials_str(), e.score));
        }
        std::thread::spawn(move || {
            if let Some(parent) = path.parent() {
                let _ = fs::create_dir_all(parent);
            }
            let _ = fs::write(path, out);
        });
    }

    pub fn top_score(&self) -> u32 {
        self.entries.first().map(|e| e.score).unwrap_or(10101)
    }

    pub fn qualifies(&self, score: u32) -> Option<usize> {
        if score == 0 {
            return None;
        }
        for (i, e) in self.entries.iter().enumerate() {
            if score > e.score {
                return Some(i);
            }
        }
        if self.entries.len() < MAX_HIGH_SCORES {
            Some(self.entries.len())
        } else {
            None
        }
    }

    pub fn insert(&mut self, initials: [char; 3], score: u32) -> Option<usize> {
        let idx = self.qualifies(score)?;
        self.entries.insert(idx, HighScoreEntry { initials, score });
        self.entries.truncate(MAX_HIGH_SCORES);
        self.save();
        Some(idx)
    }

    pub fn record_wave(&mut self, wave: usize) {
        if wave > self.max_wave_reached {
            self.max_wave_reached = wave.min(99);
            self.save();
        }
    }
}
