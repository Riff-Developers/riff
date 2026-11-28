use riff_config::setting::{Choice, Unavailable, Values};
use riff_config::{Setting, SettingsSupport};

const QUALITY: &[Choice] = &[
    Choice::new("96"),
    Choice::new("160"),
    Choice::new("320"),
    Choice::unavailable("lossless", Unavailable::LegalRestrictions),
];

pub(crate) fn settings_support() -> SettingsSupport {
    SettingsSupport::none()
        .with(&[
            Setting::AudioBackend,
            Setting::GaplessPlayback,
            Setting::Normalisation,
            Setting::SkipExplicit,
            Setting::AlsaDevice,
            Setting::ApPort,
            Setting::VolumeCurve,
            Setting::AudioFormat,
            Setting::MonoAudio,
            Setting::Pan,
            Setting::PitchCents,
            Setting::AudioCacheSizeMb,
        ])
        .with(&Setting::EQ_BANDS)
        .with_values(Setting::PlayerBitrate, Values::Choices(QUALITY))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn supports_what_librespot_implements() {
        let support = settings_support();
        assert!(support.supports(Setting::AudioBackend));
        assert!(support.supports(Setting::GaplessPlayback));
        assert!(support.supports_any(&Setting::EQ_BANDS));
        assert!(support.supports(Setting::AudioCacheSizeMb));
        assert!(support.supports(Setting::Normalisation));
        assert!(support.supports(Setting::ThemePreference));
    }

    #[test]
    fn lossless_is_listed_but_cant_be_picked() {
        let support = settings_support();
        assert!(support.allows_choice(Setting::PlayerBitrate, "320"));
        assert!(!support.allows_choice(Setting::PlayerBitrate, "lossless"));
    }
}
