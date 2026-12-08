mod easter_eggs;
mod widget;
pub use widget::{BarTrack, TrackTicker};

use glib::prelude::*;

pub fn expose_widgets() {
    TrackTicker::static_type();
}
