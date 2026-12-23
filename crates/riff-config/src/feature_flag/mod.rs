use crate::setting::Setting;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum FeatureFlag {
    PinnedObjects,
    SidebarOrder,
    SidebarVisuals,
}

impl FeatureFlag {
    pub const ALL: &[FeatureFlag] = &[
        FeatureFlag::PinnedObjects,
        FeatureFlag::SidebarOrder,
        FeatureFlag::SidebarVisuals,
    ];

    pub fn setting(&self) -> Setting {
        match self {
            FeatureFlag::PinnedObjects => Setting::FeaturePinnedObjects,
            FeatureFlag::SidebarOrder => Setting::FeatureSidebarOrder,
            FeatureFlag::SidebarVisuals => Setting::FeatureSidebarVisuals,
        }
    }

    pub fn title(&self) -> &'static str {
        match self {
            FeatureFlag::PinnedObjects => "Pinned Items",
            FeatureFlag::SidebarOrder => "Custom Playlist Order",
            FeatureFlag::SidebarVisuals => "Sidebar Cover Art & Subtitles",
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
            FeatureFlag::SidebarVisuals => {
                "Show playlist cover art, subtitles, and hover drag handles in the navigation panel."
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
