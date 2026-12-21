use reqwest::Method;
use spotify_api::apis;

use super::SpotifyInternalApi;
use crate::error::DomainError;

impl SpotifyInternalApi {
    pub async fn audio_analysis(&self, id: &str) -> Result<Vec<u8>, DomainError> {
        let path = format!(
            "/audio-attributes/v1/audio-analysis/{}",
            apis::urlencode(id)
        );
        self.send(Method::GET, &path, "application/json", Vec::new(), &[])
            .await
    }
}
