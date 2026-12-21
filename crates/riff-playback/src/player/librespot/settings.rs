use librespot::playback::config::{AudioFormat, Bitrate};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AudioBackend {
    PulseAudio,
    Alsa(String),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum VolumeCurveType {
    #[default]
    Log,
    Linear,
    Cubic,
}

#[derive(Debug, Clone)]
pub struct SpotifyPlayerSettings {
    pub bitrate: Bitrate,
    pub backend: AudioBackend,
    pub gapless: bool,
    pub normalisation: bool,
    pub ap_port: Option<u16>,

    pub volume: f64,

    pub skip_explicit: bool,

    // Volume curve
    pub volume_curve: VolumeCurveType,

    // Audio format
    pub audio_format: AudioFormat,

    // Mono audio
    pub mono_audio: bool,

    // Stereo pan / balance (-1.0 = full left, 0.0 = center, 1.0 = full right).
    // Always enabled; centered has no effect.
    pub pan: f64,

    // Pitch shift in cents (1 cent = 1/100 semitone). 0.0 = no shift.
    pub pitch_cents: f64,

    // Equalizer. Active whenever any band is non-zero; flat = passthrough.
    pub eq_bands: [f64; 10],
}

impl Default for SpotifyPlayerSettings {
    fn default() -> Self {
        Self {
            volume: 0.7,

            skip_explicit: false,

            bitrate: Bitrate::Bitrate160,
            gapless: true,
            normalisation: false,
            backend: AudioBackend::PulseAudio,
            ap_port: None,

            volume_curve: VolumeCurveType::Log,

            audio_format: AudioFormat::default(),

            mono_audio: false,

            pan: 0.0,

            pitch_cents: 0.0,

            eq_bands: [0.0; 10],
        }
    }
}

impl SpotifyPlayerSettings {
    pub fn actions(&self) -> Vec<riff_core::playback::PlaybackAction> {
        vec![riff_core::playback::PlaybackAction::SetSkipExplicit(
            self.skip_explicit,
        )]
    }

    pub fn requires_reload(&self, other: &Self) -> bool {
        self.bitrate != other.bitrate
            || self.backend != other.backend
            || self.gapless != other.gapless
            || self.normalisation != other.normalisation
            || self.ap_port != other.ap_port
            || self.volume_curve != other.volume_curve
            || self.audio_format != other.audio_format
    }
}
