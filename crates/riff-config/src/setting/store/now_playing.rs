use super::SettingsStore;
use crate::setting::Setting;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum BackgroundStyle {
    Plain,
    Gradient,
    #[default]
    Animated,
}

impl BackgroundStyle {
    pub const ALL: [Self; 3] = [Self::Plain, Self::Gradient, Self::Animated];

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Plain => "plain",
            Self::Gradient => "gradient",
            Self::Animated => "animated",
        }
    }

    pub fn from_nick(value: &str) -> Self {
        Self::ALL
            .into_iter()
            .find(|style| style.as_str() == value)
            .unwrap_or_default()
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum BackgroundMovement {
    None,
    #[default]
    Random,
    Linear,
    Sway,
}

impl BackgroundMovement {
    pub const ALL: [Self; 4] = [Self::None, Self::Random, Self::Linear, Self::Sway];

    pub fn as_str(self) -> &'static str {
        match self {
            Self::None => "none",
            Self::Linear => "linear",
            Self::Sway => "sway",
            Self::Random => "random",
        }
    }

    pub fn from_nick(value: &str) -> Self {
        Self::ALL
            .into_iter()
            .find(|movement| movement.as_str() == value)
            .unwrap_or_default()
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct NowPlayingBackgroundSettings {
    pub style: BackgroundStyle,
    pub texture: String,
    pub color_pool: u32,
    pub layers: u32,
    pub color_swap_speed: f64,
    pub crossfade: f64,
    pub movement: BackgroundMovement,
    pub direction: f64,
    pub movement_speed: f64,
    pub zoom: bool,
    pub zoom_speed: f64,
    pub zoom_hold: f64,
    pub zoom_depth: f64,
    pub fade: bool,
    pub fade_in: f64,
    pub fade_hold: f64,
    pub fade_out: f64,
    pub fade_rest: f64,
    pub frame_rate: u32,
    pub color_intensity: f32,
    pub darkest: f32,
    pub lightest: f32,
}

impl SettingsStore {
    pub fn now_playing_background(&self) -> NowPlayingBackgroundSettings {
        NowPlayingBackgroundSettings {
            style: BackgroundStyle::from_nick(&self.string(Setting::NowPlayingBackgroundStyle)),
            texture: self.string(Setting::NowPlayingBackgroundTexture),
            color_pool: self.uint(Setting::NowPlayingBackgroundColorPool),
            layers: self.uint(Setting::NowPlayingBackgroundLayers),
            color_swap_speed: self.double(Setting::NowPlayingBackgroundColorSwapSpeed),
            crossfade: self.double(Setting::NowPlayingBackgroundCrossfade),
            movement: BackgroundMovement::from_nick(
                &self.string(Setting::NowPlayingBackgroundMovement),
            ),
            direction: self.double(Setting::NowPlayingBackgroundDirection),
            movement_speed: self.double(Setting::NowPlayingBackgroundMovementSpeed),
            zoom: self.bool(Setting::NowPlayingBackgroundZoom),
            zoom_speed: self.double(Setting::NowPlayingBackgroundZoomSpeed),
            zoom_hold: self.double(Setting::NowPlayingBackgroundZoomHold),
            zoom_depth: self.double(Setting::NowPlayingBackgroundZoomDepth),
            fade: self.bool(Setting::NowPlayingBackgroundFade),
            fade_in: self.double(Setting::NowPlayingBackgroundFadeIn),
            fade_hold: self.double(Setting::NowPlayingBackgroundFadeHold),
            fade_out: self.double(Setting::NowPlayingBackgroundFadeOut),
            fade_rest: self.double(Setting::NowPlayingBackgroundFadeRest),
            frame_rate: self.enum_(Setting::NowPlayingBackgroundFrameRate) as u32,
            color_intensity: self.double(Setting::NowPlayingBackgroundColorIntensity) as f32,
            darkest: self.double(Setting::NowPlayingBackgroundDarkest) as f32,
            lightest: self.double(Setting::NowPlayingBackgroundLightest) as f32,
        }
    }
}
