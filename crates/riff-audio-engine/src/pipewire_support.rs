use std::cell::{Cell, RefCell};
use std::ffi::CStr;
use std::rc::Rc;
use std::time::Duration;

use pipewire as pw;

pub const MIN_VERSION: (u32, u32, u32) = (0, 3, 65);
const MIX_INFO_SINCE: (u32, u32, u32) = (0, 3, 72);
const PROBE_TIMEOUT: Duration = Duration::from_secs(3);

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PipewireSupport {
    Supported,
    Missing,
    TooOld { version: String },
    NoAudioOutput,
}

pub fn min_version() -> String {
    let (major, minor, micro) = MIN_VERSION;
    format!("{major}.{minor}.{micro}")
}

pub fn check() -> PipewireSupport {
    let library = library_version();
    if too_old(&library) {
        return PipewireSupport::TooOld { version: library };
    }
    match probe() {
        Ok(support) => support,
        Err(e) => {
            warn!("Couldn't reach PipeWire: {e}");
            PipewireSupport::Missing
        }
    }
}

fn probe() -> Result<PipewireSupport, pw::Error> {
    pw::init();
    let mainloop = pw::main_loop::MainLoopRc::new(None)?;
    let context = pw::context::ContextRc::new(&mainloop, None)?;
    let core = context.connect_rc(None)?;
    let timer = mainloop.loop_().add_timer({
        let mainloop = mainloop.clone();
        move |_| mainloop.quit()
    });
    let _ = timer.update_timer(Some(PROBE_TIMEOUT), None);

    let server = Rc::new(RefCell::new(None::<String>));
    let _core_listener = core
        .add_listener_local()
        .info({
            let (mainloop, server) = (mainloop.clone(), Rc::clone(&server));
            move |info| {
                if server.replace(Some(info.version().to_string())).is_none() {
                    mainloop.quit();
                }
            }
        })
        .error({
            let mainloop = mainloop.clone();
            move |id, _, _, _| {
                if id == pw::core::PW_ID_CORE {
                    mainloop.quit();
                }
            }
        })
        .register();
    mainloop.run();
    let Some(server) = server.borrow().clone() else {
        return Ok(PipewireSupport::Missing);
    };
    info!("PipeWire {server}, libpipewire {}", library_version());
    if too_old(&server) {
        return Ok(PipewireSupport::TooOld { version: server });
    }

    let output = Rc::new(Cell::new(false));
    let registry = core.get_registry()?;
    let _registry_listener = registry
        .add_listener_local()
        .global({
            let output = Rc::clone(&output);
            move |global| {
                let sink = global
                    .props
                    .and_then(|props| props.get("media.class"))
                    .is_some_and(|class| class == "Audio/Sink");
                if sink {
                    output.set(true);
                }
            }
        })
        .register();
    let pending = core.sync(0)?;
    let _done_listener = core
        .add_listener_local()
        .done({
            let mainloop = mainloop.clone();
            move |id, seq| {
                if id == pw::core::PW_ID_CORE && seq == pending {
                    mainloop.quit();
                }
            }
        })
        .register();
    let _ = timer.update_timer(Some(PROBE_TIMEOUT), None);
    mainloop.run();
    Ok(if output.get() {
        PipewireSupport::Supported
    } else {
        PipewireSupport::NoAudioOutput
    })
}

pub(crate) fn library_version() -> String {
    unsafe { CStr::from_ptr(pw::sys::pw_get_library_version()) }
        .to_string_lossy()
        .into_owned()
}

pub(crate) fn parse_version(version: &str) -> Option<(u32, u32, u32)> {
    let mut parts = version.split('.').map(|part| {
        part.chars()
            .take_while(char::is_ascii_digit)
            .collect::<String>()
            .parse()
            .ok()
    });
    Some((parts.next()??, parts.next()??, parts.next()??))
}

pub(crate) fn inputs_work(library: &str, server: &str) -> bool {
    match (parse_version(library), parse_version(server)) {
        (Some(library), Some(server)) => library < MIX_INFO_SINCE || server >= MIX_INFO_SINCE,
        _ => true,
    }
}

fn too_old(version: &str) -> bool {
    parse_version(version).is_some_and(|version| version < MIN_VERSION)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn versions_parse_with_suffixes() {
        assert_eq!(parse_version("0.3.65"), Some((0, 3, 65)));
        assert_eq!(parse_version("1.6.8-rc1"), Some((1, 6, 8)));
        assert_eq!(parse_version("1.6"), None);
    }

    #[test]
    fn a_new_library_needs_a_server_that_sends_mix_info() {
        assert!(!inputs_work("1.6.8", "0.3.65"));
        assert!(!inputs_work("0.3.72", "0.3.71"));
        assert!(inputs_work("1.6.8", "0.3.72"));
        assert!(inputs_work("1.6.8", "1.6.12"));
        assert!(inputs_work("0.3.65", "0.3.65"));
        assert!(inputs_work("0.3.65", "1.6.12"));
        assert!(inputs_work("1.6.8", "unknown"));
    }

    #[test]
    fn versions_before_the_minimum_are_too_old() {
        assert!(too_old("0.3.48"));
        assert!(too_old("0.3.64"));
        assert!(!too_old("0.3.65"));
        assert!(!too_old("1.6.12"));
        assert!(!too_old("unknown"));
        assert_eq!(min_version(), "0.3.65");
    }
}
