use std::path::Path;

use crate::config;

pub use riff_background::{
    background_texture_label, background_textures, AnimatedBackground, BackgroundTexture,
    BACKGROUND_TEXTURE_FALLBACK,
};

pub fn expose_widgets() {
    use gtk::prelude::*;
    riff_background::set_textures_dir(Path::new(config::PKGDATADIR).join("now_playing_textures"));
    AnimatedBackground::static_type();
}
