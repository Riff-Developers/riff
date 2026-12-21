use gtk::prelude::*;
use std::cell::RefCell;
use std::rc::Rc;

use riff_config::{Setting, SettingsStore};

use crate::app::components::{Component, EventListener, LyricsView};
use crate::app::state::{PlaybackAction, PlaybackFields};
use crate::app::{AppEvent, AppModel, Dispatcher};

pub struct LyricsPage {
    view: LyricsView,
    app_model: Rc<AppModel>,
    settings: SettingsStore,
    track: Rc<RefCell<Option<String>>>,
}

impl LyricsPage {
    pub fn new(app_model: Rc<AppModel>, dispatcher: Dispatcher) -> Self {
        let view: LyricsView = glib::Object::new();
        view.connect_seek(move |position| {
            dispatcher.dispatch(PlaybackAction::Seek(position).into());
        });
        view.set_position_source(clone!(
            #[weak]
            app_model,
            #[upgrade_or_default]
            move || f64::from(app_model.get_state().playback.snapshot().position)
        ));
        let track: Rc<RefCell<Option<String>>> = Rc::default();
        view.connect_map(clone!(
            #[weak]
            app_model,
            #[strong]
            track,
            move |view| Self::load(view, &app_model, &track)
        ));
        let settings = SettingsStore::new();
        view.apply_settings(&settings.lyrics());
        view.set_playing(app_model.get_state().playback.is_playing());
        Self {
            view,
            app_model,
            settings,
            track,
        }
    }

    pub fn widget(&self) -> &LyricsView {
        &self.view
    }

    fn load(view: &LyricsView, app_model: &AppModel, track: &Rc<RefCell<Option<String>>>) {
        if view.is_mapped() {
            view.load(
                app_model.api(),
                app_model.get_state().playback.current_song(),
                track,
            );
        }
    }
}

impl Component for LyricsPage {
    fn get_root_widget(&self) -> &gtk::Widget {
        self.view.upcast_ref()
    }
}

impl EventListener for LyricsPage {
    fn on_event(&mut self, event: &AppEvent) {
        if event
            .settings()
            .is_some_and(|changed| changed.contains_any(&Setting::LYRICS))
        {
            self.view.apply_settings(&self.settings.lyrics());
        }
        if event.queue_changed() || event.playback_changed(PlaybackFields::TRACK) {
            Self::load(&self.view, &self.app_model, &self.track);
        }
        if let Some(playback) = event.playback() {
            let changed = playback.changed;
            if changed.intersects(PlaybackFields::STATUS | PlaybackFields::TRACK) {
                self.view
                    .set_playing(self.app_model.get_state().playback.is_playing());
            }
            if changed.contains(PlaybackFields::POSITION) {
                self.view.seeked();
            }
        }
    }
}
