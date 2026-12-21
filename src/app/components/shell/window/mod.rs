mod close_dialog;
mod shell_box;
pub use shell_box::expose_widgets;

use gettextrs::gettext;
use gtk::prelude::*;
use libadwaita::prelude::*;
use std::cell::{Cell, RefCell};
use std::rc::Rc;

use crate::app::components::{labels, EventListener};
use crate::app::state::{ErrorKind, Event, SessionStatus};
use crate::app::{AppAction, AppEvent, AppModel, Dispatcher};
use crate::settings::{CloseWindowBehavior, WindowGeometry};

use riff_audio_engine::pipewire_support::{self, PipewireSupport};
use riff_audio_engine::pulse_support;
use riff_config::SettingsStore;
use riff_playback::player::Engine;

thread_local! {
    static WINDOW_GEOMETRY: RefCell<WindowGeometry> = const { RefCell::new(WindowGeometry {
        width: 0, height: 0, is_maximized: false
    }) };
}

pub struct MainWindow {
    initial_window_geometry: WindowGeometry,
    window: libadwaita::ApplicationWindow,
    logged_in: Cell<bool>,
    dispatcher: Dispatcher,
}

impl MainWindow {
    pub fn new(
        initial_window_geometry: WindowGeometry,
        app_model: Rc<AppModel>,
        dispatcher: Dispatcher,
        window: libadwaita::ApplicationWindow,
    ) -> Self {
        let settings = SettingsStore::new();
        window.connect_close_request(clone!(
            #[strong]
            settings,
            #[weak]
            app_model,
            #[upgrade_or]
            glib::Propagation::Proceed,
            move |window| {
                let state = app_model.get_state();
                if !state.playback.is_playing() {
                    return glib::Propagation::Proceed;
                }

                let behavior = settings.close_window_behavior();

                match behavior {
                    CloseWindowBehavior::MinimizeToBackground => {
                        window.set_visible(false);
                        glib::Propagation::Stop
                    }
                    CloseWindowBehavior::StopAndQuit => glib::Propagation::Proceed,
                    CloseWindowBehavior::Ask => {
                        close_dialog::show(window);
                        glib::Propagation::Stop
                    }
                }
            }
        ));

        window.connect_default_height_notify(Self::save_window_geometry);
        window.connect_default_width_notify(Self::save_window_geometry);
        window.connect_maximized_notify(Self::save_window_geometry);

        window.connect_unrealize(move |_| {
            debug!("saving geometry");
            WINDOW_GEOMETRY.with(|g| {
                if let Err(e) = settings.set_window_geometry(&g.borrow()) {
                    error!("Failed to save the window geometry: {e}");
                }
            });
        });

        Self {
            initial_window_geometry,
            window,
            logged_in: Cell::new(false),
            dispatcher,
        }
    }

    fn show_drm_blocked_dialog(&self) {
        let dialog = libadwaita::AlertDialog::new(Some(&gettext("Playback Not Available")), None);

        dialog.set_body(&gettext(
            "This account appears to be using Spotify's new PlayPlay DRM, which \
             prevents playback in Riff. Spotify's PlayPlay DRM is proprietary and only works in \
             the official Spotify client.\n\n\
             This is not a bug and Riff will never attempt to circumvent Spotify's PlayPlay DRM.",
        ));

        dialog.add_response("close", &gettext("Dismiss"));
        dialog.set_default_response(Some("close"));
        dialog.set_close_response("close");
        dialog.set_prefer_wide_layout(true);

        dialog.present(Some(&self.window));
    }

    fn check_audio(&self) {
        let dispatcher = self.dispatcher.clone();
        let engine = Engine::chosen();
        let spawned = std::thread::Builder::new()
            .name("audio-check".to_string())
            .spawn(move || {
                let support = engine.audio_support();
                if support != PipewireSupport::Supported {
                    warn!("Audio isn't supported here: {support:?}");
                    dispatcher.dispatch(AppAction::ShowAudioUnsupported(support));
                }
            });
        if let Err(e) = spawned {
            warn!("Couldn't check the audio server: {e}");
        }
    }

    fn show_audio_unsupported_dialog(&self, support: &PipewireSupport) {
        let (heading, body) = match (Engine::chosen(), support) {
            (_, PipewireSupport::Supported) => return,
            (Engine::Soloist, PipewireSupport::TooOld { version }) => (
                gettext("Unsupported PipeWire Version"),
                labels::fill(
                    gettext(
                        "Riff doesn’t support PipeWire {}. Soloist needs PipeWire {} or later to play audio.",
                    ),
                    &[version, &pipewire_support::min_version()],
                ),
            ),
            (Engine::Soloist, PipewireSupport::Missing) => (
                gettext("PipeWire Not Found"),
                labels::fill(
                    gettext(
                        "Riff couldn’t connect to PipeWire. Soloist needs PipeWire {} or later to play audio.",
                    ),
                    &[&pipewire_support::min_version()],
                ),
            ),
            (Engine::Soloist, PipewireSupport::NoAudioOutput) => (
                gettext("No Audio Output Available"),
                gettext(
                    "Riff couldn’t find an audio output in PipeWire. Soloist needs PipeWire to be the system sound server to play audio.",
                ),
            ),
            (Engine::Librespot, PipewireSupport::TooOld { version }) => (
                gettext("Unsupported PipeWire Version"),
                labels::fill(
                    gettext(
                        "Riff doesn’t support PipeWire {}. Librespot needs PipeWire {} or later to play audio.",
                    ),
                    &[version, &pulse_support::min_version()],
                ),
            ),
            (Engine::Librespot, PipewireSupport::Missing | PipewireSupport::NoAudioOutput) => (
                gettext("PipeWire Not Found"),
                labels::fill(
                    gettext(
                        "Riff couldn’t connect to PipeWire. Librespot needs PipeWire {} or later to play audio.",
                    ),
                    &[&pulse_support::min_version()],
                ),
            ),
        };
        let dialog = libadwaita::AlertDialog::new(Some(&heading), Some(&body));
        dialog.add_response("close", &gettext("Dismiss"));
        dialog.set_default_response(Some("close"));
        dialog.set_close_response("close");
        dialog.set_prefer_wide_layout(true);
        dialog.present(Some(&self.window));
    }

    fn start(&self) {
        self.window.set_default_size(
            self.initial_window_geometry.width,
            self.initial_window_geometry.height,
        );
        if self.initial_window_geometry.is_maximized {
            self.window.maximize();
        }
    }

    fn raise(&self) {
        if self.logged_in.get() {
            self.window.present();
        }
    }

    fn show(&self) {
        self.logged_in.set(true);
        self.window.present();
        self.check_audio();
    }

    fn hide(&self) {
        self.logged_in.set(false);
        self.window.set_visible(false);
    }

    fn save_window_geometry<W: GtkWindowExt>(window: &W) {
        let (width, height) = window.default_size();
        let is_maximized = window.is_maximized();
        WINDOW_GEOMETRY.with(|g| {
            let mut g = g.borrow_mut();
            g.is_maximized = is_maximized;
            if !is_maximized {
                g.width = width;
                g.height = height;
            }
        });
    }
}

impl EventListener for MainWindow {
    fn on_event(&mut self, event: &AppEvent) {
        match event {
            AppEvent::Started => self.start(),
            AppEvent::Raised => self.raise(),
            AppEvent::Core(Event::Error(ErrorKind::DrmBlocked)) => self.show_drm_blocked_dialog(),
            AppEvent::AudioUnsupportedShown(support) if self.logged_in.get() => {
                self.show_audio_unsupported_dialog(support)
            }
            _ => {}
        }
        if let Some(session) = event.session() {
            let ready = session.status == SessionStatus::LoggedIn
                && crate::app::components::engine_setup::playback_ready(session);
            if ready && !self.logged_in.get() {
                self.show();
            } else if session.became(&SessionStatus::LoggedOut) {
                self.hide();
            }
        }
    }
}
