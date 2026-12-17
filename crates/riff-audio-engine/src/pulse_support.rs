use std::cell::RefCell;
use std::rc::Rc;
use std::time::{Duration, Instant};

use libpulse_binding as pulse;
use pulse::context::{Context, FlagSet, State};
use pulse::mainloop::standard::{IterateResult, Mainloop};

use crate::pipewire_support::{format_version, parse_version, PipewireSupport};

pub const MIN_VERSION: (u32, u32, u32) = (0, 3, 18);
const PROBE_TIMEOUT: Duration = Duration::from_secs(3);
const PROBE_POLL: Duration = Duration::from_millis(10);

pub fn min_version() -> String {
    format_version(MIN_VERSION)
}

pub fn check() -> PipewireSupport {
    let Some(server) = server_name() else {
        warn!("Couldn't reach PulseAudio");
        return PipewireSupport::Missing;
    };
    info!("PulseAudio server: {server}");
    support_of(&server)
}

fn support_of(server: &str) -> PipewireSupport {
    match pipewire_version(server) {
        Some(version) if parse_version(version).is_some_and(|v| v < MIN_VERSION) => {
            PipewireSupport::TooOld {
                version: version.to_string(),
            }
        }
        _ => PipewireSupport::Supported,
    }
}

fn pipewire_version(server: &str) -> Option<&str> {
    let (_, version) = server.split_once("on PipeWire ")?;
    Some(version.trim_end_matches(')'))
}

fn server_name() -> Option<String> {
    let mut mainloop = Mainloop::new()?;
    let mut context = Context::new(&mainloop, "Riff")?;
    context.connect(None, FlagSet::NOFLAGS, None).ok()?;

    let deadline = Instant::now() + PROBE_TIMEOUT;
    let name = Rc::new(RefCell::new(None::<String>));
    let mut asked = None;
    while name.borrow().is_none() && Instant::now() < deadline {
        match mainloop.iterate(false) {
            IterateResult::Success(0) => std::thread::sleep(PROBE_POLL),
            IterateResult::Success(_) => {}
            IterateResult::Quit(_) | IterateResult::Err(_) => break,
        }
        match context.get_state() {
            State::Failed | State::Terminated => break,
            State::Ready if asked.is_none() => {
                let name = Rc::clone(&name);
                asked = Some(context.introspect().get_server_info(move |info| {
                    let server = info.server_name.as_deref().unwrap_or_default();
                    name.replace(Some(server.to_string()));
                }));
            }
            _ => {}
        }
    }
    context.disconnect();
    let name = name.borrow().clone();
    name
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pipewire_before_the_minimum_is_too_old() {
        assert_eq!(
            support_of("PulseAudio (on PipeWire 0.3.17)"),
            PipewireSupport::TooOld {
                version: "0.3.17".to_string()
            }
        );
        for server in [
            "PulseAudio (on PipeWire 0.3.18)",
            "PulseAudio (on PipeWire 0.3.65)",
            "PulseAudio (on PipeWire 1.6.12)",
        ] {
            assert_eq!(support_of(server), PipewireSupport::Supported);
        }
        assert_eq!(min_version(), "0.3.18");
    }

    #[test]
    fn pulseaudio_itself_is_supported() {
        assert_eq!(support_of("pulseaudio"), PipewireSupport::Supported);
        assert_eq!(support_of(""), PipewireSupport::Supported);
    }
}
