use gtk::prelude::*;
use std::cell::{Cell, RefCell};
use std::rc::Rc;

use riff_config::setting::BackgroundStyle;
use riff_config::{Setting, SettingsStore};
use riff_core::load;

use super::arrangement::WindowHeight;
use super::{NowPlayingModel, NowPlayingWidget};
use crate::app::components::utils::{decode_px, Clock};
use crate::app::components::{
    AnimatedBackground, BarTrack, Component, EventListener, PageHeader, QueueList,
    SimpleHeaderBarModelWrapper, TrackTicker,
};
use crate::app::models::{Track, TrackExt};
use crate::app::state::{Event, ItemId, PlaybackFields, SavedChanged};
use crate::app::AppEvent;

const ARTWORK_SIZE: i32 = 640;
const ARTWORK_SKELETON_DELAY: std::time::Duration = std::time::Duration::from_millis(150);
const QUEUE_SCROLLBAR_ROOM: i32 = 12;

pub struct NowPlaying {
    widget: NowPlayingWidget,
    background: AnimatedBackground,
    clock: Clock,
    artwork: Rc<RefCell<Option<String>>>,
    artwork_awaits_track: Cell<bool>,
    settings: SettingsStore,
    model: Rc<NowPlayingModel>,
    header: PageHeader,
    track_ticker: TrackTicker,
    children: Vec<Box<dyn EventListener>>,
    waveform_track: Rc<RefCell<Option<String>>>,
}

impl NowPlaying {
    pub fn new(
        model: Rc<NowPlayingModel>,
        header: PageHeader,
        backdrop: gtk::Revealer,
        background: AnimatedBackground,
    ) -> Self {
        header.set_title_revealed(false);
        header.set_model(Rc::new(SimpleHeaderBarModelWrapper::new(
            model.clone(),
            model.dispatcher(),
        )));

        let widget: NowPlayingWidget = glib::Object::new();
        let mut children: Vec<Box<dyn EventListener>> = vec![];

        let queue_list = QueueList::new(model.queue_list_model());
        queue_list.set_flat(true);
        let queue_scroller = widget.queue_scroller();
        queue_list.widget().set_margin_end(QUEUE_SCROLLBAR_ROOM);
        queue_scroller.set_child(Some(queue_list.widget()));
        queue_list.connect_scrolling();
        queue_scroller.connect_edge_reached(clone!(
            #[weak]
            model,
            move |_, edge| {
                if edge == gtk::PositionType::Bottom {
                    model.load_more();
                }
            }
        ));
        children.push(Box::new(queue_list));

        Self::connect_controls(&widget, &model);
        for control in header.bar().controls() {
            widget.fade_with(&control);
        }
        let track_ticker: TrackTicker = glib::Object::new();
        track_ticker.set_continuous(true);
        let ticker = Rc::new(HeaderTicker {
            header: header.clone(),
            ticker: track_ticker.clone(),
            narrow: Cell::new(false),
            text_shown: Cell::new(false),
            faded: Cell::new(false),
        });
        widget.connect_faded(clone!(
            #[strong]
            ticker,
            move |faded| {
                ticker.faded.set(faded);
                ticker.sync();
            }
        ));
        widget.connect_track_text_shown(clone!(
            #[strong]
            ticker,
            move |shown| {
                ticker.text_shown.set(shown);
                ticker.sync();
            }
        ));
        let tab_selector = widget.tab_selector();
        widget.connect_window_height_changed(clone!(
            #[strong]
            header,
            move |height, narrow| {
                ticker.narrow.set(narrow);
                ticker.sync();
                header.set_title_revealed(height == WindowHeight::WithoutTabsOrText);
                if height == WindowHeight::Tall || narrow {
                    header.remove_end(&tab_selector);
                } else {
                    header.add_end(&tab_selector);
                }
            }
        ));

        let settings = SettingsStore::new();
        background.set_playing(model.is_playing());

        widget.connect_map(clone!(
            #[weak]
            backdrop,
            move |_| backdrop.set_reveal_child(true)
        ));
        widget.connect_unmap(clone!(
            #[weak]
            backdrop,
            move |_| backdrop.set_reveal_child(false)
        ));

        let mut page = Self {
            widget,
            background,
            clock: Clock::new(1000),
            artwork: Rc::default(),
            artwork_awaits_track: Cell::new(false),
            settings,
            model,
            header,
            track_ticker,
            children,
            waveform_track: Rc::default(),
        };
        page.update_background_settings();
        page.update_empty_state();
        page.update_track();
        page.update_controls();
        page.update_clock();
        page.update_track_ticker();
        page
    }

    fn update_background_settings(&self) {
        let settings = self.settings.now_playing_background();
        self.widget
            .set_baking(settings.style == BackgroundStyle::Animated);
        self.background.configure(&settings);
    }

    fn update_clock(&self) {
        if self.model.is_playing() {
            let seek_row = self.widget.seek_row().downgrade();
            let model = Rc::downgrade(&self.model);
            self.clock.start(move || {
                if let (Some(seek_row), Some(model)) = (seek_row.upgrade(), model.upgrade()) {
                    seek_row.set_position_ms(model.position_ms());
                }
            });
        } else {
            self.clock.stop();
        }
    }

    fn connect_controls(widget: &NowPlayingWidget, model: &Rc<NowPlayingModel>) {
        widget.seek_row().connect_seek(clone!(
            #[weak]
            model,
            move |position| model.seek_to(position)
        ));
        let controls = widget.controls();
        controls.connect_play_pause(clone!(
            #[weak]
            model,
            move || model.toggle_playback()
        ));
        controls.connect_prev(clone!(
            #[weak]
            model,
            move || model.play_prev_song()
        ));
        controls.connect_next(clone!(
            #[weak]
            model,
            move || model.play_next_song()
        ));
        controls.connect_shuffle(clone!(
            #[weak]
            model,
            move || model.toggle_shuffle()
        ));
        controls.connect_repeat(clone!(
            #[weak]
            model,
            move || model.toggle_repeat()
        ));
        widget.connect_liked(clone!(
            #[weak]
            model,
            move || model.toggle_like()
        ));
        widget.connect_volume_changed(clone!(
            #[weak]
            model,
            move |volume| model.set_volume(volume)
        ));
        widget.connect_album_activated(clone!(
            #[weak]
            model,
            move || model.view_album()
        ));
        widget.connect_artist_activated(clone!(
            #[weak]
            model,
            move |id| model.view_artist(id)
        ));
    }

    fn update_controls(&self) {
        let controls = self.widget.controls();
        controls.set_playing(self.model.is_playing());
        controls.set_shuffled(self.model.is_shuffled());
        controls.set_repeat_mode(self.model.repeat_mode());
        self.widget.set_volume(self.model.volume());
    }

    fn update_track(&mut self) {
        let track = self.model.current_track();
        self.widget.set_track(track.as_ref());
        self.widget.set_liked(self.model.is_liked());
        let id = track.as_ref().map(|track| track.rri.id.clone());

        if *self.waveform_track.borrow() != id {
            let seek_row = self.widget.seek_row();
            match &track {
                Some(track) => seek_row.set_track(f64::from(track.duration_ms)),
                None => seek_row.clear(),
            }
            self.waveform_track.replace(id.clone());
            if let Some(id) = id {
                self.load_waveform(id);
            }
        }
        self.widget
            .seek_row()
            .set_position_ms(self.model.position_ms());
        self.header
            .set_title(track.as_ref().map_or("", |track| track.title.as_str()));
        self.update_artwork();
    }

    fn load_waveform(&self, id: String) {
        let api = self.model.api();
        let seek_row = self.widget.seek_row().downgrade();
        let current = Rc::clone(&self.waveform_track);
        let tag = load::visible();
        glib::MainContext::default().spawn_local(async move {
            let waveform = api.get_track_waveform(&id, tag).await;

            if current.borrow().as_deref() != Some(id.as_str()) {
                return;
            }
            match (waveform, seek_row.upgrade()) {
                (Ok(waveform), Some(seek_row)) => seek_row.set_peaks(waveform.peaks),
                (Err(e), _) => debug!("now playing: no waveform for {id}: {e}"),
                _ => {}
            }
        });
    }

    fn update_artwork(&self) {
        let Some(art) = self.model.artwork() else {
            self.artwork.replace(None);
            if !self.artwork_awaits_track.replace(true) {
                self.widget.set_artwork_loading();
                self.background.set_artwork(None);
            }
            return;
        };
        let art = art.best_for_width(ARTWORK_SIZE as u32).map(str::to_owned);
        if !self.artwork_awaits_track.replace(false) && *self.artwork.borrow() == art {
            return;
        }
        self.artwork.replace(art.clone());
        let Some(url) = art else {
            self.widget.set_artwork(None);
            self.background.set_artwork(None);
            return;
        };

        let api = self.model.api();
        let widget = self.widget.downgrade();
        let background = self.background.downgrade();
        let current_art = Rc::clone(&self.artwork);
        let tag = load::hero();
        let size = decode_px(ARTWORK_SIZE);
        let loaded = Rc::new(Cell::new(false));
        glib::timeout_add_local_once(ARTWORK_SKELETON_DELAY, {
            let widget = widget.clone();
            let current_art = Rc::clone(&current_art);
            let loaded = Rc::clone(&loaded);
            let url = url.clone();
            move || {
                if loaded.get() || current_art.borrow().as_deref() != Some(url.as_str()) {
                    return;
                }
                if let Some(widget) = widget.upgrade() {
                    widget.set_artwork_loading();
                }
            }
        });
        glib::MainContext::default().spawn_local(async move {
            let texture = api.load_image(&url, size, size, tag).await;
            loaded.set(true);

            if current_art.borrow().as_deref() != Some(url.as_str()) {
                return;
            }

            if texture.is_none() {
                current_art.replace(None);
            }
            if let Some(widget) = widget.upgrade() {
                widget.set_artwork(texture.as_ref());
            }
            if let Some(background) = background.upgrade() {
                background.set_artwork(texture.as_ref());
            }
        });
    }

    fn update_track_ticker(&self) {
        let bar_track = |track: Track| BarTrack {
            artist: track.artists_name(),
            title: track.title,
        };
        self.track_ticker.set_tracks(
            self.model.current_track().map(bar_track),
            self.model.next_track().map(bar_track),
        );
        self.track_ticker.set_paused(!self.model.is_playing());
    }

    fn update_empty_state(&self) {
        self.widget.set_empty(!self.model.has_queue());
    }
}

struct HeaderTicker {
    header: PageHeader,
    ticker: TrackTicker,
    narrow: Cell<bool>,
    text_shown: Cell<bool>,
    faded: Cell<bool>,
}

impl HeaderTicker {
    fn sync(&self) {
        let shown = self.narrow.get() && !self.text_shown.get();
        if shown {
            self.header.set_title_widget(&self.ticker);
        } else {
            self.header.clear_title_widget();
        }
        self.header.set_controls_hidden(shown && self.faded.get());
    }
}

impl Drop for NowPlaying {
    fn drop(&mut self) {
        self.clock.stop();
        self.header.remove();
    }
}

impl Component for NowPlaying {
    fn get_root_widget(&self) -> &gtk::Widget {
        self.widget.upcast_ref()
    }
    fn get_children(&mut self) -> Option<&mut Vec<Box<dyn EventListener>>> {
        Some(&mut self.children)
    }
}

impl EventListener for NowPlaying {
    fn on_event(&mut self, event: &AppEvent) {
        self.model.apply_event(event);
        if let AppEvent::SongPlaybackRequested(id) = event {
            self.model.start_play(id);
        }
        if let AppEvent::Core(Event::Saved(SavedChanged {
            item: ItemId::Tracks(_),
            ..
        })) = event
        {
            self.widget.set_liked(self.model.is_liked());
        }
        if event
            .settings()
            .is_some_and(|changed| changed.contains_any(&Setting::NOW_PLAYING_BACKGROUND))
        {
            self.update_background_settings();
        }
        if event.queue_changed() || event.playback_changed(PlaybackFields::TRACK) {
            self.update_empty_state();
            self.update_track();
            self.update_track_ticker();
        }
        if let Some(playback) = event.playback() {
            let changed = playback.changed;
            if changed.intersects(
                PlaybackFields::SHUFFLE
                    | PlaybackFields::REPEAT
                    | PlaybackFields::VOLUME
                    | PlaybackFields::STATUS
                    | PlaybackFields::TRACK,
            ) {
                self.update_controls();
            }
            if changed.intersects(
                PlaybackFields::STATUS
                    | PlaybackFields::TRACK
                    | PlaybackFields::REPEAT
                    | PlaybackFields::SHUFFLE,
            ) {
                self.update_track_ticker();
            }
            if changed.contains(PlaybackFields::POSITION) {
                self.widget
                    .seek_row()
                    .set_position_ms(f64::from(playback.state.position));
            }
            if changed.intersects(PlaybackFields::STATUS | PlaybackFields::TRACK) {
                self.background.set_playing(self.model.is_playing());
                self.update_clock();
            }
        }
        self.broadcast_event(event);
    }
}
