use serde::Deserialize;

use crate::error::DomainError;
use crate::models::Waveform;

pub(super) const PEAKS: usize = 2048;

#[derive(Deserialize)]
struct Analysis {
    track: Option<TrackSummary>,
    #[serde(default)]
    segments: Vec<Segment>,
}

#[derive(Deserialize)]
struct TrackSummary {
    duration: Option<f64>,
}

#[derive(Deserialize)]
struct Segment {
    start: f64,
    #[serde(default)]
    duration: f64,
    loudness_start: f64,
    #[serde(default)]
    loudness_max_time: f64,
    loudness_max: f64,
}

pub(super) fn waveform_from_json(body: &[u8]) -> Result<Waveform, DomainError> {
    let analysis: Analysis = serde_json::from_slice(body).map_err(|e| {
        error!("spotify: audio analysis did not have the expected shape: {e}");
        DomainError::Parse(e.to_string())
    })?;
    let end = analysis.segments.last().map(|s| s.start + s.duration);
    let duration = analysis
        .track
        .and_then(|track| track.duration)
        .or(end)
        .unwrap_or_default();
    let envelope = envelope(&analysis.segments);
    if envelope.is_empty() || duration <= 0.0 {
        return Err(DomainError::Parse("audio analysis has no segments".into()));
    }
    Ok(Waveform {
        peaks: peaks(&envelope, duration, PEAKS),
    })
}

fn envelope(segments: &[Segment]) -> Vec<(f64, f64)> {
    let mut points: Vec<(f64, f64)> = segments
        .iter()
        .flat_map(|s| {
            [
                (s.start, s.loudness_start),
                (s.start + s.loudness_max_time.max(0.0), s.loudness_max),
            ]
        })
        .filter(|(time, loudness)| time.is_finite() && loudness.is_finite())
        .collect();
    points.sort_by(|a, b| a.0.total_cmp(&b.0));
    points
}

fn loudness_at(envelope: &[(f64, f64)], time: f64) -> f64 {
    let after = envelope.partition_point(|(t, _)| *t <= time);
    match (
        after.checked_sub(1).map(|i| envelope[i]),
        envelope.get(after),
    ) {
        (Some((t0, l0)), Some(&(t1, l1))) if t1 > t0 => l0 + (l1 - l0) * (time - t0) / (t1 - t0),
        (Some((_, l0)), _) => l0,
        (None, Some(&(_, l1))) => l1,
        (None, None) => unreachable!("the envelope isn't empty"),
    }
}

fn amplitude(decibels: f64) -> f64 {
    10_f64.powf(decibels / 20.0)
}

fn peaks(envelope: &[(f64, f64)], duration: f64, count: usize) -> Vec<f32> {
    let mut next = 0;
    let loudest: Vec<f64> = (0..count)
        .map(|index| {
            let from = duration * index as f64 / count as f64;
            let to = duration * (index + 1) as f64 / count as f64;
            let mut loudest = loudness_at(envelope, from).max(loudness_at(envelope, to));
            while next < envelope.len() && envelope[next].0 < to {
                if envelope[next].0 >= from {
                    loudest = loudest.max(envelope[next].1);
                }
                next += 1;
            }
            amplitude(loudest)
        })
        .collect();
    let max = loudest.iter().copied().fold(0.0, f64::max);
    if max <= 0.0 {
        return vec![0.0; count];
    }
    loudest
        .iter()
        .map(|peak| ((peak / max * 1000.0).round() / 1000.0) as f32)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn segment(start: f64, loudness_start: f64, max_time: f64, loudness_max: f64) -> Segment {
        Segment {
            start,
            duration: 1.0,
            loudness_start,
            loudness_max_time: max_time,
            loudness_max,
        }
    }

    #[test]
    fn loudness_is_joined_up_between_points() {
        let envelope = [(0.0, -60.0), (1.0, -20.0), (2.0, -40.0)];
        assert_eq!(loudness_at(&envelope, 0.5), -40.0);
        assert_eq!(loudness_at(&envelope, 1.5), -30.0);
        assert_eq!(loudness_at(&envelope, -1.0), -60.0);
        assert_eq!(loudness_at(&envelope, 3.0), -40.0);
    }

    #[test]
    fn a_segment_rises_to_its_loudest() {
        let segments = [
            segment(0.0, -30.0, 0.25, -6.0),
            segment(1.0, -12.0, 0.5, -3.0),
        ];
        assert_eq!(
            envelope(&segments),
            [(0.0, -30.0), (0.25, -6.0), (1.0, -12.0), (1.5, -3.0)]
        );
    }

    #[test]
    fn peaks_are_the_loudest_of_their_stretch_relative_to_the_loudest() {
        let envelope = [
            (0.0, -100.0),
            (1.9, -100.0),
            (2.0, -20.0),
            (2.1, -100.0),
            (3.9, -100.0),
            (4.0, 0.0),
        ];
        let peaks = peaks(&envelope, 4.0, 4);
        assert_eq!(peaks[0], 0.0);
        assert_eq!(peaks[1], 0.1);
        assert_eq!(peaks[2], 0.1);
        assert_eq!(peaks[3], 1.0);
    }

    #[test]
    fn reads_an_analysis() {
        let body = br#"{
            "track": {"duration": 2.0, "loudness": -5.0},
            "segments": [
                {"start": 0.0, "duration": 1.0, "loudness_start": -60.0,
                 "loudness_max_time": 0.5, "loudness_max": -6.0, "pitches": []},
                {"start": 1.0, "duration": 1.0, "loudness_start": -20.0,
                 "loudness_max_time": 0.1, "loudness_max": 0.0}
            ]
        }"#;
        let waveform = waveform_from_json(body).unwrap();
        assert_eq!(waveform.peaks.len(), PEAKS);
        assert!(waveform.peaks.iter().all(|p| (0.0..=1.0).contains(p)));
        assert_eq!(waveform.peaks.iter().copied().fold(0.0, f32::max), 1.0);
        assert!(waveform.peaks[0] < 0.01);
    }

    #[test]
    fn an_analysis_without_segments_has_no_waveform() {
        assert!(waveform_from_json(br#"{"track": {"duration": 3.0}, "segments": []}"#).is_err());
        assert!(waveform_from_json(b"not json").is_err());
    }
}
