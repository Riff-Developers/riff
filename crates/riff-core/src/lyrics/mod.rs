mod pauses;
mod requests;

use riff_api::models::Lyrics;

pub use requests::find;

pub fn synced(lyrics: &Lyrics) -> bool {
    lyrics.lines.iter().any(|line| line.start_ms.is_some())
}

pub fn current_line(lyrics: &Lyrics, position_ms: u32) -> Option<usize> {
    lyrics
        .lines
        .iter()
        .rposition(|line| line.start_ms.is_some_and(|start| start <= position_ms))
}

pub fn finished(lyrics: &Lyrics, position_ms: u32) -> bool {
    lyrics
        .lines
        .iter()
        .rfind(|line| line.start_ms.is_some())
        .and_then(|line| line.end_ms)
        .is_some_and(|end| end <= position_ms)
}

#[cfg(test)]
mod test_support {
    use riff_api::models::{Lyrics, LyricsLine};

    pub fn lyrics(lines: Vec<LyricsLine>) -> Lyrics {
        Lyrics {
            instrumental: false,
            lines,
        }
    }

    pub fn line(text: &str, start_ms: u32) -> LyricsLine {
        LyricsLine {
            text: text.to_string(),
            start_ms: Some(start_ms),
            ..LyricsLine::default()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::test_support::{line, lyrics};
    use super::*;

    #[test]
    fn the_current_line_is_the_last_one_started() {
        let lyrics = lyrics(vec![line("One", 1000), line("Two", 2000)]);
        assert_eq!(current_line(&lyrics, 999), None);
        assert_eq!(current_line(&lyrics, 1000), Some(0));
        assert_eq!(current_line(&lyrics, 5000), Some(1));
        assert!(synced(&lyrics));
        assert_eq!(current_line(&Lyrics::default(), 0), None);
    }

    #[test]
    fn the_lyrics_finish_when_the_last_line_ends() {
        let mut lyrics = lyrics(vec![line("One", 1000), line("Two", 2000)]);
        assert!(!finished(&lyrics, 9000));
        lyrics.lines[1].end_ms = Some(6000);
        assert!(!finished(&lyrics, 5999));
        assert!(finished(&lyrics, 6000));
        assert!(!finished(&Lyrics::default(), 9000));
    }
}
