use riff_api::models::{Lyrics, LyricsLine};

const LONG_PAUSE_MS: u32 = 5000;

pub(super) fn mark(lyrics: &mut Lyrics) {
    let mut sung_until: Option<u32> = None;
    let mut lines = Vec::with_capacity(lyrics.lines.len());
    for line in lyrics.lines.drain(..) {
        let Some(start) = line.start_ms else {
            lines.push(line);
            continue;
        };
        if !line.text.contains(char::is_alphanumeric) {
            continue;
        }
        if let Some(until) =
            sung_until.filter(|until| start.saturating_sub(*until) >= LONG_PAUSE_MS)
        {
            lines.push(pause(until, start));
        }
        sung_until = line.end_ms;
        lines.push(line);
    }
    lyrics.lines = lines;
}

fn pause(start_ms: u32, end_ms: u32) -> LyricsLine {
    LyricsLine {
        start_ms: Some(start_ms),
        end_ms: Some(end_ms),
        ..LyricsLine::default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::lyrics::test_support::{line, lyrics};

    fn sung(text: &str, start: u32, end: u32) -> LyricsLine {
        LyricsLine {
            end_ms: Some(end),
            ..line(text, start)
        }
    }

    fn marked(lines: Vec<LyricsLine>) -> Vec<LyricsLine> {
        let mut lyrics = lyrics(lines);
        mark(&mut lyrics);
        lyrics.lines
    }

    #[test]
    fn long_breaks_get_an_empty_line_in_place_of_the_lyrics_own() {
        assert_eq!(
            marked(vec![
                sung("One", 1000, 2000),
                sung("", 2000, 6999),
                sung("Two", 6999, 8000),
                sung("♪", 8000, 13_000),
                sung("Three", 13_000, 14_000),
                sung("", 14_000, 30_000),
            ]),
            [
                sung("One", 1000, 2000),
                sung("Two", 6999, 8000),
                pause(8000, 13_000),
                sung("Three", 13_000, 14_000),
            ]
        );
    }

    #[test]
    fn lines_without_an_end_are_not_followed_by_a_pause() {
        let lines = vec![line("One", 1000), line("Two", 20_000)];
        assert_eq!(marked(lines.clone()), lines);
    }

    #[test]
    fn lyrics_without_times_keep_their_empty_lines() {
        let plain = |text: &str| LyricsLine {
            text: text.to_string(),
            ..LyricsLine::default()
        };
        let lines = vec![plain("One"), plain(""), plain("Two")];
        assert_eq!(marked(lines.clone()), lines);
    }
}
