pub type Rgb = [u8; 3];

const BUCKET_BITS: u32 = 4;
const MIN_ALPHA: u8 = 128;
const MAX_COLORS: usize = 10;
const MIN_SHARE: f64 = 0.003;
const GROUPS: usize = 24;
const GROUPING_ROUNDS: usize = 12;
const MIN_DIFFERENCE: f64 = 0.1;
const FULL_DIFFERENCE: f64 = 0.3;
const CHROMA_FLOOR: f64 = 0.04;
const NEUTRAL_CHROMA: f64 = 0.035;
const MAX_NEUTRALS: usize = 2;
const SHADE_SPREAD: f64 = 0.3;
const SHADE_DARKEST: f64 = 0.2;
const SHADE_LIGHTEST: f64 = 0.92;
const GAMUT_STEPS: usize = 20;

type Lab = [f64; 3];

fn linear(channel: f64) -> f64 {
    let channel = channel / 255.0;
    if channel <= 0.04045 {
        channel / 12.92
    } else {
        ((channel + 0.055) / 1.055).powf(2.4)
    }
}

fn encoded(channel: f64) -> f64 {
    let channel = channel.clamp(0.0, 1.0);
    let encoded = if channel <= 0.003_130_8 {
        channel * 12.92
    } else {
        1.055 * channel.powf(1.0 / 2.4) - 0.055
    };
    encoded * 255.0
}

// The OKLab matrices, from Bjorn Ottosson's
fn to_oklab([r, g, b]: [f64; 3]) -> Lab {
    let [r, g, b] = [r, g, b].map(linear);
    let l = (0.412_221_470_8 * r + 0.536_332_536_3 * g + 0.051_445_992_9 * b).cbrt();
    let m = (0.211_903_498_2 * r + 0.680_699_545_1 * g + 0.107_396_956_6 * b).cbrt();
    let s = (0.088_302_461_9 * r + 0.281_718_837_6 * g + 0.629_978_700_5 * b).cbrt();
    [
        0.210_454_255_3 * l + 0.793_617_785_0 * m - 0.004_072_046_8 * s,
        1.977_998_495_1 * l - 2.428_592_205_0 * m + 0.450_593_709_9 * s,
        0.025_904_037_1 * l + 0.782_771_766_2 * m - 0.808_675_766_0 * s,
    ]
}

fn oklab_to_linear([lightness, a, b]: Lab) -> [f64; 3] {
    let l = (lightness + 0.396_337_777_4 * a + 0.215_803_757_3 * b).powi(3);
    let m = (lightness - 0.105_561_345_8 * a - 0.063_854_172_8 * b).powi(3);
    let s = (lightness - 0.089_484_177_5 * a - 1.291_485_548_0 * b).powi(3);
    [
        4.076_741_662_1 * l - 3.307_711_591_3 * m + 0.230_969_929_2 * s,
        -1.268_438_004_6 * l + 2.609_757_401_1 * m - 0.341_319_396_5 * s,
        -0.004_196_086_3 * l - 0.703_418_614_7 * m + 1.707_614_701_0 * s,
    ]
}

fn from_oklab(color: Lab) -> Rgb {
    oklab_to_linear(color).map(|channel| encoded(channel).round() as u8)
}

fn in_gamut(color: Lab) -> bool {
    oklab_to_linear(color)
        .iter()
        .all(|channel| (-1e-4..=1.0 + 1e-4).contains(channel))
}

fn shade([_, a, b]: Lab, lightness: f64) -> Rgb {
    let fits = (0..=GAMUT_STEPS)
        .map(|step| 1.0 - step as f64 / GAMUT_STEPS as f64)
        .map(|keep| [lightness, a * keep, b * keep])
        .find(|&color| in_gamut(color))
        .unwrap_or([lightness, 0.0, 0.0]);
    from_oklab(fits)
}

pub fn shades(color: Rgb, count: usize) -> Vec<Rgb> {
    if count <= 1 {
        return vec![color];
    }
    let base = to_oklab(color.map(f64::from));
    let darkest =
        (base[0] - SHADE_SPREAD / 2.0).clamp(SHADE_DARKEST, SHADE_LIGHTEST - SHADE_SPREAD);
    let lightest = (darkest + SHADE_SPREAD).min(SHADE_LIGHTEST);
    let mut levels: Vec<f64> = (0..count)
        .map(|step| darkest + (lightest - darkest) * step as f64 / (count - 1) as f64)
        .collect();
    if let Some(closest) = levels
        .iter()
        .enumerate()
        .min_by(|a, b| (a.1 - base[0]).abs().total_cmp(&(b.1 - base[0]).abs()))
        .map(|(index, _)| index)
    {
        levels.remove(closest);
    }
    levels.sort_by(|a, b| (a - base[0]).abs().total_cmp(&(b - base[0]).abs()));
    let mut shades = vec![color];
    for level in levels {
        let shade = shade(base, level);
        if !shades.contains(&shade) {
            shades.push(shade);
        }
    }
    shades
}

fn distance(a: Lab, b: Lab) -> f64 {
    a.iter()
        .zip(b)
        .map(|(a, b)| (a - b).powi(2))
        .sum::<f64>()
        .sqrt()
}

fn chroma([_, a, b]: Lab) -> f64 {
    a.hypot(b)
}

fn nearest(point: Lab, centers: &[Lab]) -> (usize, f64) {
    centers
        .iter()
        .enumerate()
        .map(|(index, &center)| (index, distance(point, center)))
        .min_by(|a, b| a.1.total_cmp(&b.1))
        .unwrap_or((0, f64::MAX))
}

fn first_centers(points: &[(Lab, f64)]) -> Vec<Lab> {
    let Some(&(first, _)) = points.iter().max_by(|a, b| a.1.total_cmp(&b.1)) else {
        return Vec::new();
    };
    let mut centers = vec![first];
    let mut gaps: Vec<f64> = points
        .iter()
        .map(|&(point, _)| distance(point, first))
        .collect();
    while centers.len() < GROUPS {
        let Some((index, _)) = points
            .iter()
            .zip(&gaps)
            .map(|(&(_, weight), &gap)| weight * gap * gap)
            .enumerate()
            .max_by(|a, b| a.1.total_cmp(&b.1))
        else {
            break;
        };
        if gaps[index] <= f64::EPSILON {
            break;
        }
        let center = points[index].0;
        centers.push(center);
        for (gap, &(point, _)) in gaps.iter_mut().zip(points) {
            *gap = gap.min(distance(point, center));
        }
    }
    centers
}

fn groups(points: &[(Lab, f64)]) -> Vec<(Lab, f64)> {
    let mut centers = first_centers(points);
    let mut totals = vec![([0.0; 3], 0.0); centers.len()];
    for round in 0..=GROUPING_ROUNDS {
        totals.iter_mut().for_each(|total| *total = ([0.0; 3], 0.0));
        for &(point, weight) in points {
            let (group, _) = nearest(point, &centers);
            let (sum, total) = &mut totals[group];
            for (sum, value) in sum.iter_mut().zip(point) {
                *sum += value * weight;
            }
            *total += weight;
        }
        if round == GROUPING_ROUNDS {
            break;
        }
        for (center, (sum, total)) in centers.iter_mut().zip(&totals) {
            if *total > 0.0 {
                *center = sum.map(|value| value / total);
            }
        }
    }
    centers
        .into_iter()
        .zip(totals)
        .map(|(center, (_, total))| (center, total))
        .filter(|&(_, total)| total > 0.0)
        .collect()
}

pub fn dominant_colors(rgba: &[u8], stride: usize) -> Vec<Rgb> {
    let levels = 1usize << BUCKET_BITS;
    let mut buckets = vec![(0u32, [0u32; 3]); levels * levels * levels];
    for row in rgba.chunks(stride.max(4)) {
        for pixel in row.chunks_exact(4) {
            if pixel[3] < MIN_ALPHA {
                continue;
            }
            let index = pixel[..3].iter().fold(0, |index, &channel| {
                (index << BUCKET_BITS) | usize::from(channel >> (8 - BUCKET_BITS))
            });
            let (count, sums) = &mut buckets[index];
            *count += 1;
            for (sum, &channel) in sums.iter_mut().zip(pixel) {
                *sum += u32::from(channel);
            }
        }
    }
    let points: Vec<(Lab, f64)> = buckets
        .iter()
        .filter(|(count, _)| *count > 0)
        .map(|&(count, sums)| {
            let color = sums.map(|sum| f64::from(sum) / f64::from(count));
            (to_oklab(color), f64::from(count))
        })
        .collect();
    let groups = groups(&points);
    let total: f64 = groups.iter().map(|&(_, weight)| weight).sum();
    let score =
        |&(center, weight): &(Lab, f64)| (weight / total).sqrt() * (CHROMA_FLOOR + chroma(center));

    let mut picked: Vec<Lab> = Vec::new();
    while picked.len() < MAX_COLORS {
        let neutrals = picked
            .iter()
            .filter(|&&color| chroma(color) < NEUTRAL_CHROMA)
            .count();
        let difference = |center: Lab| {
            picked
                .iter()
                .map(|&color| distance(color, center))
                .fold(f64::MAX, f64::min)
        };
        let next = groups
            .iter()
            .filter(|&&(_, weight)| weight / total >= MIN_SHARE)
            .filter(|&&(center, _)| difference(center) >= MIN_DIFFERENCE)
            .filter(|&&(center, _)| neutrals < MAX_NEUTRALS || chroma(center) >= NEUTRAL_CHROMA)
            .map(|group| {
                (
                    group.0,
                    score(group) * difference(group.0).min(FULL_DIFFERENCE),
                )
            })
            .max_by(|a, b| a.1.total_cmp(&b.1));
        match next {
            Some((center, _)) => picked.push(center),
            None => break,
        }
    }
    picked.into_iter().map(from_oklab).collect()
}

const EPSILON: f64 = 216.0 / 24389.0;
const KAPPA: f64 = 24389.0 / 27.0;

pub fn lightness([r, g, b]: Rgb) -> f64 {
    let [r, g, b] = [r, g, b].map(|channel| linear(f64::from(channel)));
    let luminance = 0.2126 * r + 0.7152 * g + 0.0722 * b;
    let lightness = if luminance <= EPSILON {
        luminance * KAPPA
    } else {
        116.0 * luminance.cbrt() - 16.0
    };
    (lightness / 100.0).clamp(0.0, 1.0)
}

pub fn gray_with_lightness(lightness: f64) -> f64 {
    let lightness = lightness.clamp(0.0, 1.0) * 100.0;
    let luminance = if lightness <= KAPPA * EPSILON {
        lightness / KAPPA
    } else {
        ((lightness + 16.0) / 116.0).powi(3)
    };
    encoded(luminance) / 255.0
}

pub fn within_lightness(palette: &[Rgb], darkest: f64, lightest: f64) -> Vec<Rgb> {
    let (darkest, lightest) = (darkest.min(lightest), darkest.max(lightest));
    let outside = |color: &Rgb| {
        let lightness = lightness(*color);
        (darkest - lightness).max(lightness - lightest).max(0.0)
    };
    let within: Vec<Rgb> = palette
        .iter()
        .filter(|color| outside(color) <= 0.0)
        .copied()
        .collect();
    if !within.is_empty() {
        return within;
    }
    palette
        .iter()
        .min_by(|a, b| outside(a).total_cmp(&outside(b)))
        .into_iter()
        .copied()
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn image(colors: &[(usize, [u8; 4])]) -> Vec<u8> {
        colors
            .iter()
            .flat_map(|&(count, color)| color.repeat(count))
            .collect()
    }

    #[test]
    fn finds_the_colors_of_an_image() {
        let pixels = image(&[
            (500, [220, 30, 30, 255]),
            (300, [30, 200, 40, 255]),
            (100, [50, 80, 230, 255]),
        ]);
        let colors = dominant_colors(&pixels, pixels.len());
        assert_eq!(colors, [[220, 30, 30], [30, 200, 40], [50, 80, 230]]);
    }

    #[test]
    fn finds_all_seven_colors_of_a_colorful_image() {
        let pixels = image(&[
            (100, [220, 30, 30, 255]),
            (100, [30, 200, 40, 255]),
            (100, [50, 80, 230, 255]),
            (100, [230, 220, 40, 255]),
            (100, [200, 40, 200, 255]),
            (100, [40, 200, 210, 255]),
            (100, [240, 130, 30, 255]),
        ]);
        let colors = dominant_colors(&pixels, pixels.len());
        assert_eq!(colors.len(), 7);
    }

    #[test]
    fn describes_a_very_colorful_image_with_at_most_ten_colors() {
        let colors: Vec<(usize, [u8; 4])> = (0..48u8)
            .map(|step| {
                let level = 40 + (step % 4) * 60;
                let hue = step / 4;
                let channel = |offset: u8| ((hue + offset) % 12 * 21).max(level / 4);
                (
                    100,
                    [
                        channel(0),
                        channel(4),
                        channel(8).saturating_add(level / 2),
                        255,
                    ],
                )
            })
            .collect();
        let pixels = image(&colors);
        let colors = dominant_colors(&pixels, pixels.len());
        assert!(
            colors.len() > 7 && colors.len() <= MAX_COLORS,
            "{}",
            colors.len()
        );
    }

    #[test]
    fn leaves_out_more_than_two_shades_of_gray() {
        let pixels = image(&[
            (300, [20, 20, 20, 255]),
            (300, [110, 110, 110, 255]),
            (300, [180, 180, 180, 255]),
            (300, [250, 250, 250, 255]),
        ]);
        let colors = dominant_colors(&pixels, pixels.len());
        assert_eq!(colors.len(), 2);
    }

    #[test]
    fn keeps_a_small_vivid_color_beside_large_dull_ones() {
        let pixels = image(&[
            (600, [90, 80, 70, 255]),
            (390, [150, 140, 120, 255]),
            (10, [230, 40, 40, 255]),
        ]);
        let colors = dominant_colors(&pixels, pixels.len());
        assert!(colors.contains(&[230, 40, 40]), "{:?}", colors);
    }

    #[test]
    fn leaves_out_near_duplicates_and_specks() {
        let pixels = image(&[
            (500, [220, 30, 30, 255]),
            (400, [200, 30, 30, 255]),
            (100, [50, 80, 230, 255]),
            (2, [30, 200, 40, 255]),
        ]);
        let colors = dominant_colors(&pixels, pixels.len());
        assert_eq!(colors, [[220, 30, 30], [50, 80, 230]]);
    }

    #[test]
    fn prefers_vivid_colors_over_a_large_gray_area() {
        let pixels = image(&[(900, [128, 128, 128, 255]), (100, [240, 20, 20, 255])]);
        let colors = dominant_colors(&pixels, pixels.len());
        assert_eq!(colors[0], [240, 20, 20]);
    }

    #[test]
    fn a_single_color_image_has_one_color() {
        let pixels = image(&[(100, [10, 150, 200, 255])]);
        let colors = dominant_colors(&pixels, pixels.len());
        assert_eq!(colors, [[10, 150, 200]]);
    }

    #[test]
    fn keeps_dark_colors_as_they_are() {
        let pixels = image(&[(100, [20, 0, 10, 255])]);
        assert_eq!(dominant_colors(&pixels, pixels.len()), [[20, 0, 10]]);
    }

    #[test]
    fn ignores_transparent_pixels_and_row_padding() {
        assert!(dominant_colors(&image(&[(10, [255, 0, 0, 0])]), 40).is_empty());
        let rows = [[0, 200, 0, 255, 0, 0, 0, 0]; 2].concat();
        let colors = dominant_colors(&rows, 8);
        assert_eq!(colors, [[0, 200, 0]]);
    }

    #[test]
    fn empty_image_has_no_colors() {
        assert!(dominant_colors(&[], 0).is_empty());
    }

    const BLACK: [u8; 3] = [0, 0, 0];
    const WHITE: [u8; 3] = [255, 255, 255];
    const NAVY: [u8; 3] = [20, 20, 90];
    const YELLOW: [u8; 3] = [250, 230, 80];
    const RED: [u8; 3] = [200, 40, 40];

    #[test]
    fn black_is_darkest_and_white_is_lightest() {
        assert_eq!(lightness(BLACK), 0.0);
        assert!((lightness(WHITE) - 1.0).abs() < 1e-3);
        assert!(lightness(NAVY) < lightness(RED));
        assert!(lightness(RED) < lightness(YELLOW));
    }

    #[test]
    fn the_gray_at_a_lightness_has_that_lightness() {
        for step in 0..=20 {
            let wanted = f64::from(step) / 20.0;
            let gray = (gray_with_lightness(wanted) * 255.0).round() as u8;
            assert!((lightness([gray; 3]) - wanted).abs() < 0.01, "{wanted}");
        }
    }

    #[test]
    fn colors_outside_the_range_are_left_out() {
        let palette = [NAVY, RED, YELLOW];
        assert_eq!(within_lightness(&palette, 0.0, 1.0), palette);
        assert_eq!(within_lightness(&palette, 0.3, 1.0), [RED, YELLOW]);
        assert_eq!(within_lightness(&palette, 0.0, 0.7), [NAVY, RED]);
        assert_eq!(within_lightness(&palette, 0.3, 0.7), [RED]);
    }

    #[test]
    fn the_nearest_color_is_kept_when_none_are_in_range() {
        let palette = [NAVY, YELLOW];
        assert_eq!(within_lightness(&palette, 0.4, 0.5), [NAVY]);
        assert_eq!(within_lightness(&palette, 0.95, 1.0), [YELLOW]);
        assert!(within_lightness(&[], 0.0, 1.0).is_empty());
    }

    #[test]
    fn a_single_color_becomes_shades_of_itself() {
        let shades = shades(RED, 5);
        assert_eq!(shades.len(), 5);
        assert_eq!(shades[0], RED);
        let hue = |color: Rgb| {
            let [_, a, b] = to_oklab(color.map(f64::from));
            b.atan2(a)
        };
        let mut levels: Vec<f64> = shades.iter().map(|&color| lightness(color)).collect();
        for &color in &shades[1..] {
            assert!((hue(color) - hue(RED)).abs() < 0.1, "{color:?}");
        }
        levels.sort_by(f64::total_cmp);
        assert!(levels[4] - levels[0] > 0.2, "{levels:?}");
        assert!(
            levels.windows(2).all(|pair| pair[1] > pair[0]),
            "{levels:?}"
        );
    }

    #[test]
    fn shades_of_black_and_white_stay_visible() {
        for color in [BLACK, WHITE] {
            let shades = shades(color, 4);
            assert_eq!(shades.len(), 4, "{color:?}");
            assert!(shades[1..]
                .iter()
                .all(|&shade| shade != BLACK && shade != WHITE));
        }
    }

    #[test]
    fn handles_in_either_order_give_the_same_range() {
        let palette = [NAVY, RED, YELLOW];
        assert_eq!(
            within_lightness(&palette, 0.7, 0.3),
            within_lightness(&palette, 0.3, 0.7)
        );
    }
}
