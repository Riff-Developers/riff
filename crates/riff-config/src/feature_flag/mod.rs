use crate::setting::Setting;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum FeatureFlag {
    PinnedObjects,
}

impl FeatureFlag {
    pub const ALL: &[FeatureFlag] = &[FeatureFlag::PinnedObjects];

    pub fn setting(&self) -> Setting {
        match self {
            FeatureFlag::PinnedObjects => Setting::FeaturePinnedObjects,
        }
    }

    pub fn title(&self) -> &'static str {
        match self {
            FeatureFlag::PinnedObjects => "Pinned Items",
        }
    }

    pub fn description(&self) -> &'static str {
        match self {
            FeatureFlag::PinnedObjects => {
                "Enable pinning saved playlists, albums, artists, and tracks to the navigation panel."
            }
        }
    }
}

#[cfg(feature = "gio")]
pub fn is_enabled(flag: FeatureFlag) -> bool {
    thread_local! {
        static SETTINGS: crate::setting::SettingsStore = crate::setting::SettingsStore::new();
    }
    SETTINGS.with(|settings| settings.bool(flag.setting()))
}
