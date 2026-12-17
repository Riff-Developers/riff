#[allow(clippy::module_inception)]
mod settings;
mod settings_model;

mod choice_row;

mod lock_button;

mod equalizer;
pub use equalizer::*;

mod pan;
pub use pan::*;

mod pitch;
pub use pitch::*;

mod lyrics_settings;
pub use lyrics_settings::*;

pub use settings::*;
pub use settings_model::*;
