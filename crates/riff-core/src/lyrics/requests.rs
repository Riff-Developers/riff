use riff_api::models::{Lyrics, Track};
use riff_api::{ApiService, DomainError, Load};

use super::pauses;

pub async fn find(
    api: &ApiService,
    track: &Track,
    load: Load,
) -> Result<Option<Lyrics>, DomainError> {
    let mut found = api.get_track_lyrics(track, load).await;
    if let Ok(Some(lyrics)) = &mut found {
        pauses::mark(lyrics);
    }
    found
}
