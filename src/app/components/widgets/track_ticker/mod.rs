mod easter_eggs;
mod widget;
#[cfg(debug_assertions)]
pub use easter_eggs::EasterEgg;
pub use widget::{BarTrack, TrackTicker};

use glib::prelude::*;

pub fn expose_widgets() {
    TrackTicker::static_type();
}
