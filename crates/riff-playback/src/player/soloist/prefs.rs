use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use riff_config::Setting;

const QUALITY: &str = "audio.play_bitrate_enumeration";
const QUALITY_NON_METERED: &str = "audio.play_bitrate_non_metered_enumeration";
const QUALITY_MIGRATED: &str = "audio.play_bitrate_non_metered_migrated";
const NORMALIZE: &str = "audio.normalize_v2";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct AudioPrefs {
    pub quality: Option<u8>,
    pub normalize: bool,
}

impl AudioPrefs {
    fn from_settings() -> Self {
        let settings = riff_config::SettingsStore::new();
        let choice = settings.string(Setting::PlayerBitrate);
        let quality = quality_level(&choice);
        if quality.is_none() {
            warn!("Unknown audio quality {choice:?}; Soloist keeps its own");
        }
        Self {
            quality,
            normalize: settings.bool(Setting::Normalisation),
        }
    }

    fn managed_keys(&self) -> Vec<&'static str> {
        let mut keys = vec![NORMALIZE];
        if self.quality.is_some() {
            keys.extend([QUALITY, QUALITY_NON_METERED, QUALITY_MIGRATED]);
        }
        keys
    }

    fn lines(&self) -> Vec<String> {
        let mut lines = vec![format!("{NORMALIZE}={}", self.normalize)];
        if let Some(level) = self.quality {
            lines.push(format!("{QUALITY}={level}"));
            lines.push(format!("{QUALITY_NON_METERED}={level}"));
            lines.push(format!("{QUALITY_MIGRATED}=true"));
        }
        lines
    }
}

pub(super) fn quality_level(choice: &str) -> Option<u8> {
    match choice {
        "96" => Some(2),
        "160" => Some(3),
        "320" => Some(4),
        "lossless" => Some(5),
        _ => None,
    }
}

pub(super) fn write_audio_prefs(state_dir: &Path) {
    let prefs = AudioPrefs::from_settings();
    for file in prefs_files(state_dir) {
        if let Err(e) = write_to(&file, &prefs) {
            warn!("Couldn't set the audio settings in {}: {e}", file.display());
        }
    }
}

fn prefs_files(state_dir: &Path) -> Vec<PathBuf> {
    let settings = state_dir.join("settings");
    let mut files = vec![settings.join("prefs")];
    if let Ok(users) = fs::read_dir(settings.join("Users")) {
        files.extend(
            users
                .flatten()
                .map(|user| user.path())
                .filter(|path| path.is_dir())
                .map(|path| path.join("prefs")),
        );
    }
    files
}

fn write_to(file: &Path, prefs: &AudioPrefs) -> io::Result<()> {
    let managed = prefs.managed_keys();
    let existing = match fs::read_to_string(file) {
        Ok(text) => text,
        Err(e) if e.kind() == io::ErrorKind::NotFound => String::new(),
        Err(e) => return Err(e),
    };
    let mut lines: Vec<String> = existing
        .lines()
        .filter(|line| !line.is_empty())
        .filter(|line| !managed.contains(&line.split('=').next().unwrap_or_default()))
        .map(str::to_string)
        .collect();
    lines.extend(prefs.lines());
    if let Some(dir) = file.parent() {
        fs::create_dir_all(dir)?;
    }
    let partial = file.with_extension("riff-tmp");
    fs::write(&partial, lines.join("\n") + "\n")?;
    fs::rename(&partial, file)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scratch(name: &str) -> PathBuf {
        let dir =
            std::env::temp_dir().join(format!("riff-soloist-prefs-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn every_choice_has_a_level() {
        assert_eq!(quality_level("96"), Some(2));
        assert_eq!(quality_level("160"), Some(3));
        assert_eq!(quality_level("320"), Some(4));
        assert_eq!(quality_level("lossless"), Some(5));
        assert_eq!(quality_level("1411"), None);
    }

    #[test]
    fn the_settings_replace_their_old_lines_and_keep_the_rest() {
        let dir = scratch("replace");
        let file = dir.join("prefs");
        fs::write(
            &file,
            "storage.size=1024\n\
             audio.play_bitrate_enumeration=2\n\
             audio.normalize_v2=false\n\
             audio.crossfade_migrated_to_ps=true\n",
        )
        .unwrap();
        let prefs = AudioPrefs {
            quality: Some(5),
            normalize: true,
        };
        write_to(&file, &prefs).unwrap();
        assert_eq!(
            fs::read_to_string(&file).unwrap(),
            "storage.size=1024\n\
             audio.crossfade_migrated_to_ps=true\n\
             audio.normalize_v2=true\n\
             audio.play_bitrate_enumeration=5\n\
             audio.play_bitrate_non_metered_enumeration=5\n\
             audio.play_bitrate_non_metered_migrated=true\n"
        );
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn an_unknown_quality_leaves_soloists_own() {
        let dir = scratch("quality");
        let file = dir.join("prefs");
        fs::write(&file, "audio.play_bitrate_enumeration=4\n").unwrap();
        let prefs = AudioPrefs {
            quality: None,
            normalize: true,
        };
        write_to(&file, &prefs).unwrap();
        assert!(fs::read_to_string(&file)
            .unwrap()
            .starts_with("audio.play_bitrate_enumeration=4\n"));
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn the_global_and_every_account_store_are_written() {
        let dir = scratch("stores");
        let settings = dir.join("settings");
        fs::create_dir_all(settings.join("Users").join("someone-user")).unwrap();
        fs::write(settings.join("Users").join("stray"), "").unwrap();
        let mut files = prefs_files(&dir);
        files.sort();
        assert_eq!(
            files,
            vec![
                settings.join("Users").join("someone-user").join("prefs"),
                settings.join("prefs"),
            ]
        );
        fs::remove_dir_all(dir).unwrap();
    }
}
