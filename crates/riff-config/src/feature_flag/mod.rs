use crate::setting::Setting;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum FeatureFlag {
    PinnedObjects,
    SidebarOrder,
}

impl FeatureFlag {
    pub const ALL: &[FeatureFlag] = &[FeatureFlag::PinnedObjects, FeatureFlag::SidebarOrder];

    pub fn setting(&self) -> Setting {
        match self {
            FeatureFlag::PinnedObjects => Setting::FeaturePinnedObjects,
            FeatureFlag::SidebarOrder => Setting::FeatureSidebarOrder,
        }
    }

    pub fn title(&self) -> &'static str {
        match self {
            FeatureFlag::PinnedObjects => "Pinned Items",
            FeatureFlag::SidebarOrder => "Custom Playlist Order",
        }
    }

    pub fn description(&self) -> &'static str {
        match self {
            FeatureFlag::PinnedObjects => {
                "Enable pinning saved playlists, albums, artists, and tracks to the navigation panel."
            }
            FeatureFlag::SidebarOrder => {
                "Enable reordering playlists in the navigation panel via drag-and-drop and context menu."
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
