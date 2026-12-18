use gtk::prelude::*;
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::sync::Arc;
use std::time::Duration;

use riff_config::setting::LyricsSettings;
use riff_core::{load, lyrics};

use super::LyricsView;
use crate::app::models::Track;

const SKELETON_DELAY: Duration = Duration::from_millis(150);

impl LyricsView {
    pub fn apply_settings(&self, settings: &LyricsSettings) {
        self.set_text_scale(f64::from(settings.text_size) / 100.0);
        self.set_line_spacing(settings.line_spacing);
        self.set_centered(settings.centered);
    }

    pub fn load(
        &self,
        api: Arc<riff_api::ApiService>,
        track: Option<Track>,
        current: &Rc<RefCell<Option<String>>>,
    ) {
        let Some(track) = track else {
            current.replace(None);
            self.set_lyrics(None);
            return;
        };
        let id = track.rri.id.clone();
        if current.borrow().as_ref() == Some(&id) {
            return;
        }
        current.replace(Some(id.clone()));
        self.clear();

        let view = self.downgrade();
        let current = Rc::clone(current);
        let tag = load::visible();
        let loaded = Rc::new(Cell::new(false));
        glib::timeout_add_local_once(SKELETON_DELAY, {
            let view = view.clone();
            let current = Rc::clone(&current);
            let loaded = Rc::clone(&loaded);
            let id = id.clone();
            move || {
                if loaded.get() || current.borrow().as_ref() != Some(&id) {
                    return;
                }
                if let Some(view) = view.upgrade() {
                    view.set_loading();
                }
            }
        });
        glib::MainContext::default().spawn_local(async move {
            let found = lyrics::find(&api, &track, tag).await;
            loaded.set(true);

            if current.borrow().as_ref() != Some(&id) {
                return;
            }
            let Some(view) = view.upgrade() else {
                return;
            };
            match found {
                Ok(lyrics) => view.set_lyrics(lyrics),
                Err(e) => {
                    debug!("lyrics: none for {id}: {e}");
                    current.replace(None);
                    view.set_failed();
                }
            }
        });
    }
}
