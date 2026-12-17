use super::SettingsStore;
use crate::setting::Setting;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LyricsSettings {
    pub text_size: u32,
    pub line_spacing: f64,
    pub centered: bool,
}

impl SettingsStore {
    pub fn lyrics(&self) -> LyricsSettings {
        LyricsSettings {
            text_size: self.uint(Setting::LyricsTextSize),
            line_spacing: self.double(Setting::LyricsLineSpacing),
            centered: self.bool(Setting::LyricsCentered),
        }
    }
}
