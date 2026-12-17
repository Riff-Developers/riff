use std::sync::OnceLock;

use reqwest::Url;
use serde::de::DeserializeOwned;
use serde::Deserialize;

use crate::error::DomainError;
use crate::models::{Lyrics, LyricsLine, Track};

const LRCLIB: &str = "https://lrclib.net/api";
const DURATION_TOLERANCE_MS: u32 = 2000;

struct Client {
    user_agent: String,
    app_id: String,
}

static CLIENT: OnceLock<Client> = OnceLock::new();

pub fn set_client(name: &str, version: &str, homepage: &str, app_id: &str) {
    let _ = CLIENT.set(Client {
        user_agent: user_agent(name, version, homepage),
        app_id: app_id.to_string(),
    });
}

fn user_agent(name: &str, version: &str, homepage: &str) -> String {
    format!("{name}/{version} ({homepage})")
}

#[derive(Deserialize)]
struct Entry {
    lyricsfile: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Summary {
    id: u64,
    #[serde(default)]
    duration: Option<f64>,
    #[serde(default)]
    has_synced_lyrics: bool,
}

#[derive(Debug, PartialEq)]
struct LyricsMatch {
    id: u64,
    duration_ms: u32,
    line_synced: bool,
}

#[derive(Deserialize)]
struct Lyricsfile {
    metadata: Option<Metadata>,
    lines: Option<Vec<Line>>,
    plain: Option<String>,
}

#[derive(Deserialize)]
struct Metadata {
    #[serde(default)]
    instrumental: bool,
}

#[derive(Deserialize)]
struct Line {
    text: Option<String>,
    start_ms: Option<i64>,
    end_ms: Option<i64>,
}

fn millis(ms: i64) -> u32 {
    ms.clamp(0, u32::MAX.into()) as u32
}

impl From<Line> for LyricsLine {
    fn from(line: Line) -> Self {
        Self {
            text: line.text.unwrap_or_default(),
            start_ms: line.start_ms.map(millis),
            end_ms: line.end_ms.map(millis),
        }
    }
}

fn from_lyricsfile(yaml: &str) -> Result<Lyrics, DomainError> {
    let file: Lyricsfile =
        serde_yaml_ng::from_str(yaml).map_err(|e| DomainError::Parse(e.to_string()))?;
    let mut lines: Vec<LyricsLine> = file
        .lines
        .unwrap_or_default()
        .into_iter()
        .map(LyricsLine::from)
        .collect();
    lines.sort_by_key(|line| line.start_ms);
    if lines.is_empty() {
        lines = file
            .plain
            .unwrap_or_default()
            .lines()
            .map(|text| LyricsLine {
                text: text.to_string(),
                ..LyricsLine::default()
            })
            .collect();
    }
    Ok(Lyrics {
        instrumental: file.metadata.is_some_and(|metadata| metadata.instrumental),
        lines,
    })
}

fn url(path: &str, params: &[(&str, &str)]) -> Result<Url, DomainError> {
    let url = format!("{LRCLIB}/{path}");
    if params.is_empty() {
        Url::parse(&url)
    } else {
        Url::parse_with_params(&url, params)
    }
    .map_err(|e| DomainError::Parse(e.to_string()))
}

async fn fetch<T: DeserializeOwned>(url: Url) -> Result<T, DomainError> {
    #[cfg(debug_assertions)]
    if let Some(err) = crate::dev::simulated_failure() {
        return Err(err);
    }

    let mut request = crate::http::api_client().get(url);
    if let Some(client) = CLIENT.get() {
        request = request
            .header(reqwest::header::USER_AGENT, &client.user_agent)
            .header("Lrclib-App-Id", &client.app_id);
    }
    let response = request
        .send()
        .await
        .map_err(|e| DomainError::Network(e.to_string()))?;
    let status = response.status();
    if !status.is_success() {
        let message = response.text().await.unwrap_or_default();
        return Err(failure(status.as_u16(), message));
    }
    let body = response
        .bytes()
        .await
        .map_err(|e| DomainError::Network(e.to_string()))?;
    serde_json::from_slice(&body).map_err(|e| DomainError::Parse(e.to_string()))
}

fn failure(status: u16, message: String) -> DomainError {
    match status {
        404 => DomainError::NotFound { resource: message },
        429 => DomainError::RateLimited {
            retry_after_ms: None,
        },
        500..=599 => DomainError::ServerError { status, message },
        _ => DomainError::ClientError { status, message },
    }
}

async fn fetch_lyrics(url: Url) -> Result<Option<Lyrics>, DomainError> {
    let entry = match fetch::<Entry>(url).await {
        Err(DomainError::NotFound { .. }) => return Ok(None),
        entry => entry?,
    };
    entry
        .lyricsfile
        .map(|yaml| from_lyricsfile(&yaml))
        .transpose()
}

pub async fn find_for_track(track: &Track) -> Result<Option<Lyrics>, DomainError> {
    let exact = get_for_track(track).await;
    if let Ok(Some(lyrics)) = &exact {
        if lyrics.instrumental || synced(lyrics) {
            return exact;
        }
    }
    let Some(artist) = track.artists.first() else {
        return exact;
    };
    let matches = match search(bare_title(&track.title), &artist.name).await {
        Ok(matches) => matches,
        Err(e) => {
            debug!("lyrics: search failed: {e}");
            return match exact {
                Ok(None) => Err(e),
                _ => exact,
            };
        }
    };
    let only_synced = matches!(exact, Ok(Some(_)));
    let Some(best) = best_match(&matches, track.duration_ms, only_synced) else {
        return exact;
    };
    match get(best.id).await {
        Ok(Some(lyrics)) => Ok(Some(lyrics)),
        Err(e) if matches!(exact, Ok(None)) => Err(e),
        _ => exact,
    }
}

fn synced(lyrics: &Lyrics) -> bool {
    lyrics.lines.iter().any(|line| line.start_ms.is_some())
}

fn best_match(
    matches: &[LyricsMatch],
    duration_ms: u32,
    only_synced: bool,
) -> Option<&LyricsMatch> {
    let off_by = |found: &LyricsMatch| found.duration_ms.abs_diff(duration_ms);
    matches
        .iter()
        .filter(|found| off_by(found) <= DURATION_TOLERANCE_MS)
        .filter(|found| found.line_synced || !only_synced)
        .min_by_key(|found| (!found.line_synced, off_by(found)))
}

fn bare_title(title: &str) -> &str {
    let end = [" - ", " (", " ["]
        .iter()
        .filter_map(|separator| title.find(separator))
        .min()
        .unwrap_or(title.len());
    match title[..end].trim() {
        "" => title,
        bare => bare,
    }
}

async fn get_for_track(track: &Track) -> Result<Option<Lyrics>, DomainError> {
    let Some(artist) = track.artists.first() else {
        return Ok(None);
    };
    let duration = (f64::from(track.duration_ms) / 1000.0).round().to_string();
    let mut params = vec![
        ("track_name", track.title.as_str()),
        ("artist_name", artist.name.as_str()),
        ("duration", duration.as_str()),
    ];
    if let Some(album) = &track.album {
        params.push(("album_name", album.name.as_str()));
    }
    fetch_lyrics(url("get", &params)?).await
}

async fn get(id: u64) -> Result<Option<Lyrics>, DomainError> {
    fetch_lyrics(url(&format!("get/{id}"), &[])?).await
}

async fn search(title: &str, artist: &str) -> Result<Vec<LyricsMatch>, DomainError> {
    let params = [("track_name", title), ("artist_name", artist)];
    let found: Vec<Summary> = fetch(url("v2/search", &params)?).await?;
    Ok(found
        .into_iter()
        .map(|summary| LyricsMatch {
            id: summary.id,
            duration_ms: (summary.duration.unwrap_or_default() * 1000.0) as u32,
            line_synced: summary.has_synced_lyrics,
        })
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_user_agent_names_the_app_its_version_and_its_homepage() {
        assert_eq!(
            user_agent("Riff", "26.12", "https://github.com/Riff-Developers/riff/"),
            "Riff/26.12 (https://github.com/Riff-Developers/riff/)"
        );
    }

    #[test]
    fn timed_lines_are_put_in_order() {
        let lyrics = from_lyricsfile(
            r#"
version: "1.0"
metadata:
  title: A Song
  artist: A Band
lines:
- text: "Second line"
  start_ms: 3000
  end_ms: 4000
- text: "First line"
  start_ms: 1000
  end_ms: 2000
  words:
  - text: "First "
    start_ms: 1000
  - text: "line"
    start_ms: 1400
"#,
        )
        .unwrap();

        assert!(!lyrics.instrumental);
        assert_eq!(lyrics.lines[0].text, "First line");
        assert_eq!(lyrics.lines[0].end_ms, Some(2000));
        assert_eq!(lyrics.lines[1].text, "Second line");
        assert_eq!(lyrics.lines[1].start_ms, Some(3000));
    }

    #[test]
    fn plain_lyrics_have_lines_without_times() {
        let lyrics = from_lyricsfile("lines: []\nplain: |-\n  One\n\n  Two\n").unwrap();
        let lines: Vec<_> = lyrics
            .lines
            .iter()
            .map(|line| (line.text.as_str(), line.start_ms))
            .collect();
        assert_eq!(lines, [("One", None), ("", None), ("Two", None)]);
    }

    #[test]
    fn an_instrumental_has_no_lines() {
        let lyrics = from_lyricsfile("metadata:\n  instrumental: true\nlines: []\n").unwrap();
        assert!(lyrics.instrumental);
        assert!(lyrics.lines.is_empty());
    }

    #[test]
    fn words_that_look_like_other_values_stay_text() {
        let lyrics =
            from_lyricsfile("lines:\n- text: 99\n  start_ms: 1\n- text: no\n- text: true\n")
                .unwrap();
        let mut texts: Vec<_> = lyrics.lines.iter().map(|line| line.text.as_str()).collect();
        texts.sort();
        assert_eq!(texts, ["99", "no", "true"]);
    }

    #[test]
    fn failed_requests_say_what_went_wrong() {
        let failed = |status| failure(status, String::new());
        assert!(matches!(failed(404), DomainError::NotFound { .. }));
        assert!(matches!(failed(429), DomainError::RateLimited { .. }));
        assert!(matches!(
            failed(503),
            DomainError::ServerError { status: 503, .. }
        ));
        assert!(matches!(
            failed(400),
            DomainError::ClientError { status: 400, .. }
        ));
    }

    #[test]
    fn broken_lyrics_are_an_error() {
        assert!(from_lyricsfile("lines: {").is_err());
    }

    fn found(id: u64, duration_ms: u32, line_synced: bool) -> LyricsMatch {
        LyricsMatch {
            id,
            duration_ms,
            line_synced,
        }
    }

    #[test]
    fn synced_lyrics_are_preferred_among_recordings_of_the_same_length() {
        let matches = [
            found(1, 200_000, false),
            found(2, 260_000, true),
            found(3, 202_000, true),
            found(4, 201_000, true),
        ];
        let best = |only_synced| best_match(&matches, 200_400, only_synced).map(|found| found.id);
        assert_eq!(best(false), Some(4));
        assert_eq!(best(true), Some(4));
        assert_eq!(
            best_match(&matches[..1], 200_400, false).map(|found| found.id),
            Some(1)
        );
        assert_eq!(best_match(&matches[..2], 200_400, true), None);
        assert_eq!(best_match(&matches, 100_000, false), None);
    }

    #[test]
    fn the_search_leaves_out_what_is_added_to_a_title() {
        assert_eq!(bare_title("Dreams - 2004 Remaster"), "Dreams");
        assert_eq!(bare_title("Uptown Funk (feat. Bruno Mars)"), "Uptown Funk");
        assert_eq!(bare_title("Anti-Hero"), "Anti-Hero");
        assert_eq!(
            bare_title("(I Can't Get No) Satisfaction"),
            "(I Can't Get No) Satisfaction"
        );
    }
}
