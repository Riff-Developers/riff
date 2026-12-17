use gtk::prelude::*;
use std::cell::{Cell, RefCell};
use std::rc::Rc;

use riff_config::setting::BackgroundStyle;
use riff_config::{Setting, SettingsStore};
use riff_core::{load, lyrics};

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
const LYRICS_SKELETON_DELAY: std::time::Duration = std::time::Duration::from_millis(150);
const ARTWORK_SKELETON_DELAY: std::time::Duration = std::time::Duration::from_millis(150);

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
    lyrics_track: Rc<RefCell<Option<String>>>,
}

impl NowPlaying {
    pub fn new(
        model: Rc<NowPlayingModel>,
        header: PageHeader,
        backdrop: gtk::Revealer,
        background: AnimatedBackground,
    ) -> Self {
        header.set_model(Rc::new(SimpleHeaderBarModelWrapper::new(
            model.clone(),
            model.dispatcher(),
        )));

        let widget: NowPlayingWidget = glib::Object::new();
        let mut children: Vec<Box<dyn EventListener>> = vec![];

        let queue_list = QueueList::new(model.queue_list_model());
        queue_list.set_flat(true);
        let queue_scroller = widget.queue_scroller();
        queue_list.widget().set_margin_bottom(0);
        queue_scroller.set_child(Some(queue_list.widget()));
        queue_list.connect_scrolling();
        let queue_rows = queue_list.widget().clone();
        children.push(Box::new(queue_list));

        Self::connect_controls(&widget, &model);
        let bar = header.bar();
        for control in bar.controls() {
            widget.fade_with(&control);
        }
        widget.hold_header(bar.navigation_panel_shown());
        bar.connect_navigation_panel_shown(clone!(
            #[weak]
            widget,
            move |shown| widget.hold_header(shown)
        ));
        let track_ticker: TrackTicker = glib::Object::new();
        track_ticker.set_continuous(true);
        let sync_header = clone!(
            #[strong]
            header,
            #[strong]
            track_ticker,
            #[weak]
            widget,
            move || {
                let without_text = widget.without_text();
                if without_text {
                    header.set_title_widget(&track_ticker);
                } else {
                    header.clear_title_widget();
                }
                header.set_controls_hidden(without_text && widget.faded());
            }
        );
        widget.connect_faded(sync_header.clone());
        let track_was_shown = Cell::new(true);
        widget.connect_layout_changed(clone!(
            #[weak]
            model,
            #[weak]
            widget,
            #[weak]
            queue_rows,
            #[weak]
            queue_scroller,
            move || {
                sync_header();
                let track_shown = widget.track_shown();
                let details_opened = track_was_shown.replace(track_shown) && !track_shown;
                let to_top = details_opened || queue_scroller.vadjustment().value() == 0.0;
                let show = !track_shown && !widget.without_text();
                model.queue_list_model().set_show_now_playing(show);
                if to_top && queue_rows.model().is_some_and(|rows| rows.n_items() > 0) {
                    queue_rows.scroll_to(0, gtk::ListScrollFlags::NONE, None);
                }
            }
        ));

        let lyrics_track: Rc<RefCell<Option<String>>> = Rc::default();
        widget.connect_layout_changed(clone!(
            #[weak]
            model,
            #[weak]
            widget,
            #[strong]
            lyrics_track,
            move || Self::load_lyrics(&widget, &model, &lyrics_track)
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
            lyrics_track,
        };
        page.update_background_settings();
        page.update_lyrics_settings();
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

    fn update_lyrics_settings(&self) {
        let settings = self.settings.lyrics();
        let lyrics = self.widget.lyrics();
        lyrics.set_text_scale(f64::from(settings.text_size) / 100.0);
        lyrics.set_line_spacing(settings.line_spacing);
        lyrics.set_centered(settings.centered);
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
        let lyrics = widget.lyrics();
        lyrics.connect_seek(clone!(
            #[weak]
            model,
            move |position| model.seek_to(position)
        ));
        lyrics.set_position_source(clone!(
            #[weak]
            model,
            #[upgrade_or_default]
            move || model.position_ms()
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
        self.widget.lyrics().set_playing(self.model.is_playing());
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
        Self::load_lyrics(&self.widget, &self.model, &self.lyrics_track);
        self.update_artwork();
    }

    fn load_lyrics(
        widget: &NowPlayingWidget,
        model: &NowPlayingModel,
        current: &Rc<RefCell<Option<String>>>,
    ) {
        if !widget.lyrics_shown() {
            return;
        }
        let Some(track) = model.current_track() else {
            current.replace(None);
            widget.lyrics().set_lyrics(None);
            return;
        };
        let id = track.rri.id.clone();
        if current.borrow().as_ref() == Some(&id) {
            return;
        }
        current.replace(Some(id.clone()));
        widget.lyrics().clear();

        let api = model.api();
        let widget = widget.downgrade();
        let current = Rc::clone(current);
        let tag = load::visible();
        let loaded = Rc::new(Cell::new(false));
        glib::timeout_add_local_once(LYRICS_SKELETON_DELAY, {
            let widget = widget.clone();
            let current = Rc::clone(&current);
            let loaded = Rc::clone(&loaded);
            let id = id.clone();
            move || {
                if loaded.get() || current.borrow().as_ref() != Some(&id) {
                    return;
                }
                if let Some(widget) = widget.upgrade() {
                    widget.lyrics().set_loading();
                }
            }
        });
        glib::MainContext::default().spawn_local(async move {
            let found = lyrics::find(&api, &track, tag).await;
            loaded.set(true);

            if current.borrow().as_ref() != Some(&id) {
                return;
            }
            let Some(widget) = widget.upgrade() else {
                return;
            };
            match found {
                Ok(lyrics) => widget.lyrics().set_lyrics(lyrics),
                Err(e) => {
                    debug!("now playing: no lyrics for {id}: {e}");
                    current.replace(None);
                    widget.lyrics().set_failed();
                }
            }
        });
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
        self.widget.set_queue_empty(!self.model.has_upcoming());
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
        if event
            .settings()
            .is_some_and(|changed| changed.contains_any(&Setting::LYRICS))
        {
            self.update_lyrics_settings();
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
                PlaybackFields::STATUS | PlaybackFields::REPEAT | PlaybackFields::SHUFFLE,
            ) {
                self.update_track_ticker();
            }
            if changed.contains(PlaybackFields::POSITION) {
                self.widget
                    .seek_row()
                    .set_position_ms(f64::from(playback.state.position));
                self.widget.lyrics().seeked();
            }
            if changed.intersects(PlaybackFields::STATUS | PlaybackFields::TRACK) {
                self.background.set_playing(self.model.is_playing());
                self.update_clock();
            }
        }
        self.broadcast_event(event);
    }
}
