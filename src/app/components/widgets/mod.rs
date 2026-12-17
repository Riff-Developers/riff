pub mod background;
pub use background::{
    background_texture_label, background_textures, AnimatedBackground, BackgroundTexture,
    BACKGROUND_TEXTURE_FALLBACK,
};

pub mod card;
pub use card::*;

// Re-export shared enums from models so existing `crate::app::components::*` paths work.
pub use crate::app::models::{CardLayout, CardSize, SortOrder};

pub mod card_list;
pub use card_list::*;

pub mod lightness_range;
pub use lightness_range::LightnessRange;

pub mod playlist_dialog;
pub use playlist_dialog::*;

pub mod details_page;
pub use details_page::*;

pub mod drawer;
pub use drawer::Drawer;

pub mod lyrics_view;
pub use lyrics_view::LyricsView;

pub mod playlist_picker;
pub use playlist_picker::*;

pub mod segmented_button;
pub use segmented_button::*;

pub mod track_list;
pub use track_list::*;

pub mod playback_indicator;
pub use playback_indicator::PlaybackIndicator;

pub mod queue_list;
pub use queue_list::*;

pub mod selection;
pub use selection::*;

pub mod waveform;
pub use waveform::*;

pub mod track_ticker;
pub use track_ticker::{BarTrack, TrackTicker};
