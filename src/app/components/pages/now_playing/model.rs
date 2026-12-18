use std::rc::Rc;
use std::sync::Arc;

use crate::app::components::{
    dispatch_api_call, DeviceSelectorModel, QueueListModel, SimpleHeaderBarModel,
};
use crate::app::models::{ImageSet, RepeatMode, Track};
use crate::app::state::{BrowserAction, Details, ItemId, LikedTracks, PlaybackAction};
use crate::app::{AppAction, AppEvent, AppModel, Dispatcher};
use riff_core::events::PlaybackSnapshot;
use riff_core::library;

pub struct NowPlayingModel {
    app_model: Rc<AppModel>,
    dispatcher: Dispatcher,
    queue_list: Rc<QueueListModel>,
    liked: LikedTracks,
}

impl NowPlayingModel {
    pub fn new(app_model: Rc<AppModel>, dispatcher: Dispatcher) -> Self {
        Self {
            queue_list: Rc::new(QueueListModel::new(
                app_model.clone(),
                dispatcher.clone(),
                false,
            )),
            app_model,
            dispatcher,
            liked: LikedTracks::default(),
        }
    }

    pub fn dispatcher(&self) -> Dispatcher {
        self.dispatcher.clone()
    }

    pub fn api(&self) -> Arc<riff_api::ApiService> {
        self.app_model.api()
    }

    pub fn is_playing(&self) -> bool {
        self.app_model.get_state().playback.is_playing()
    }

    pub fn queue_list_model(&self) -> Rc<QueueListModel> {
        self.queue_list.clone()
    }

    pub fn device_selector_model(&self) -> DeviceSelectorModel {
        DeviceSelectorModel::new(self.app_model.clone(), self.dispatcher.clone())
    }

    pub fn current_track(&self) -> Option<Track> {
        self.app_model.get_state().playback.current_song()
    }

    pub fn next_track(&self) -> Option<Track> {
        self.app_model.get_state().playback.next_song()
    }

    fn snapshot(&self) -> PlaybackSnapshot {
        self.app_model.get_state().playback.snapshot()
    }

    pub fn artwork(&self) -> Option<ImageSet> {
        Some(self.current_track()?.art)
    }

    pub fn position_ms(&self) -> f64 {
        f64::from(self.snapshot().position)
    }

    pub fn is_shuffled(&self) -> bool {
        self.app_model.get_state().playback.is_shuffled()
    }

    pub fn repeat_mode(&self) -> RepeatMode {
        self.app_model.get_state().playback.repeat_mode()
    }

    pub fn volume(&self) -> f64 {
        self.snapshot().volume
    }

    pub fn toggle_playback(&self) {
        self.dispatcher.dispatch(PlaybackAction::TogglePlay.into());
    }

    pub fn play_next_song(&self) {
        self.dispatcher.dispatch(PlaybackAction::Next.into());
    }

    pub fn play_prev_song(&self) {
        self.dispatcher.dispatch(PlaybackAction::Previous.into());
    }

    pub fn toggle_repeat(&self) {
        self.dispatcher
            .dispatch(PlaybackAction::ToggleRepeat.into());
    }

    pub fn toggle_shuffle(&self) {
        self.dispatcher
            .dispatch(PlaybackAction::ToggleShuffle.into());
    }

    pub fn set_volume(&self, volume: f64) {
        self.dispatcher
            .dispatch(PlaybackAction::SetVolume(volume).into());
    }

    pub fn seek_to(&self, position: u32) {
        self.dispatcher
            .dispatch(PlaybackAction::Seek(position).into());
    }

    pub fn details(&self) -> Option<Details> {
        self.app_model.get_state().browser.details()
    }

    pub fn show_details(&self, details: Option<Details>) {
        self.dispatcher
            .dispatch(BrowserAction::ShowDetails(details).into());
    }

    pub fn view_album(&self) {
        let album = self
            .current_track()
            .and_then(|song| song.album)
            .map(|album| album.rri.id)
            .filter(|id| !id.is_empty());
        if let Some(album) = album {
            self.dispatcher.dispatch(AppAction::ViewAlbum(album));
        }
    }

    pub fn view_artist(&self, id: &str) {
        self.dispatcher
            .dispatch(AppAction::ViewArtist(id.to_string()));
    }

    pub fn has_queue(&self) -> bool {
        self.queue_list.has_queue()
    }

    pub fn has_upcoming(&self) -> bool {
        self.queue_list.has_upcoming()
    }

    pub fn start_play(&self, id: &str) {
        self.queue_list.play_id(id);
    }

    pub fn apply_event(&self, event: &AppEvent) {
        if let Some(event) = event.core() {
            self.liked.apply(event);
        }
    }

    pub fn is_liked(&self) -> bool {
        self.current_track().is_some_and(|song| {
            self.liked.learn(std::slice::from_ref(&song));
            self.liked.is_liked(&song.rri.id)
        })
    }

    pub fn toggle_like(&self) {
        let Some(song) = self.current_track() else {
            return;
        };
        let id = song.rri.id.clone();
        let api = self.app_model.api();
        let is_liked = self.is_liked();

        dispatch_api_call(&self.dispatcher, move || async move {
            Ok(
                library::set_saved(&api, ItemId::Tracks(vec![id]), !is_liked)
                    .await?
                    .into(),
            )
        });
    }
}

impl SimpleHeaderBarModel for NowPlayingModel {
    fn select_all(&self) {
        self.queue_list.select_all();
    }

    fn selectable_keys(&self) -> Vec<String> {
        self.queue_list.selectable_keys()
    }

    fn selects_queue(&self) -> bool {
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::models::make_track;
    use crate::app::state::AppState;
    use crate::app::SongsSource;

    #[test]
    fn test_page_follows_playback() {
        let token_provider: Arc<dyn riff_api::TokenProvider> = Arc::new(|| None::<String>);
        let api = Arc::new(riff_api::spotify_service(
            Arc::clone(&token_provider),
            token_provider,
            1024 * 1024,
            1024 * 1024,
        ));
        let (sender, mut receiver) = futures::channel::mpsc::unbounded();
        let app_model = Rc::new(AppModel::new(AppState::default(), api));
        let model = NowPlayingModel::new(app_model.clone(), Dispatcher::new(sender));

        let mut track = make_track("1");
        track.album = Some(riff_api::models::AlbumRef {
            rri: riff_api::models::ResourceId {
                provider: riff_api::models::Provider::Spotify,
                id: "album1".to_string(),
                uri: None,
            },
            name: "An Album".to_string(),
        });
        app_model.update_state(
            riff_core::playback::test_playing_from(
                Some(SongsSource::Album("album1".into())),
                track,
                &[],
                &[make_track("2")],
            )
            .into(),
        );
        assert!(model.is_playing());

        model.view_album();
        let action = receiver.try_next().ok().flatten().expect("an action");
        assert!(matches!(
            action,
            AppAction::Core(crate::app::state::Action::Browser(crate::app::state::BrowserAction::Navigation(
                crate::app::state::NavigationAction::Go(crate::app::state::Route::Album(ref id))
            ))) if id == "album1"
        ));

        app_model.update_state(PlaybackAction::Stop.into());
        assert!(!model.is_playing());
    }
}
