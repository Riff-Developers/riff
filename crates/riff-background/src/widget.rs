use gtk::prelude::*;
use gtk::subclass::prelude::*;
use gtk::{gdk, glib, graphene, gsk};
use log::{debug, warn};
use riff_config::setting::{BackgroundMovement, BackgroundStyle, NowPlayingBackgroundSettings};
use std::cell::{Cell, OnceCell, RefCell};
use std::f64::consts::{SQRT_2, TAU};
use std::time::Duration;

use super::palette::{dominant_colors, shades, within_lightness};
use super::textures::{background_texture, BackgroundTexture, BACKGROUND_TEXTURE_FALLBACK};

const ZOOM_SECONDS: f64 = 8.0;
const ZOOM_PARTS: f64 = 4.0;
const FRAME_LEAD: f64 = 0.75;
const BLOOM_FAINTEST: f64 = 0.04;
const BLOOM_MIN_RANGE: f64 = 0.02;
const COLOR_SWAP_SECONDS: f64 = 10.0;
const FADE_SECONDS: f32 = 0.6;
const FADES_PER_SWAP: f32 = 8.0;
const SETTLED: f32 = 0.002;

#[derive(Clone, Copy, Default, PartialEq, Debug)]
struct Motion {
    travel: f64,
    zoom: f64,
    color_swap: f64,
    bloom: f64,
}

#[derive(Clone, Copy, Default)]
struct MotionSpeeds {
    travel: f64,
    zoom: f64,
    zoom_hold: f64,
    color_swap: f64,
    bloom: f64,
}

impl MotionSpeeds {
    fn any_moving(&self) -> bool {
        self.travel > 0.0 || self.zoom > 0.0 || self.color_swap > 0.0 || self.bloom > 0.0
    }
}

impl Motion {
    fn advanced(self, seconds: f64, speeds: MotionSpeeds) -> Self {
        Self {
            travel: self.travel + seconds * speeds.travel,
            zoom: advance_zoom(self.zoom, seconds, speeds.zoom, speeds.zoom_hold),
            color_swap: self.color_swap + seconds * speeds.color_swap,
            bloom: self.bloom + seconds * speeds.bloom,
        }
    }
}

struct Layer {
    tile_size: f32,
    reach: f64,
    rate: f64,
    phase: f64,
    random_phase: f64,
}

const LAYER_COUNT: usize = 10;
const STRETCH_FROM: f64 = 1920.0;
const DITHER_SIZE: usize = 128;
const PACING_WINDOW: u32 = 60;
const PACING_MISSED_LIMIT: u32 = 6;
const SLOWED_FRAME_INTERVAL: i64 = 1_000_000 / 30;
const UNSEEN_FOR: i64 = 500_000;
const DITHER_STRENGTH: f64 = 2.0 / 255.0;
const GRADIENT_COLORS: usize = 2;
const SHADES: usize = 5;
const CHANNELS: usize = 3;

const LAYERS: [Layer; LAYER_COUNT] = [
    Layer {
        tile_size: 2400.0,
        reach: 1150.0,
        rate: 0.0165,
        phase: 0.0,
        random_phase: 1.1,
    },
    Layer {
        tile_size: 2912.0,
        reach: 1350.0,
        rate: 0.0137,
        phase: 2.2,
        random_phase: 4.0,
    },
    Layer {
        tile_size: 2640.0,
        reach: 1200.0,
        rate: 0.0167,
        phase: 4.3,
        random_phase: 0.5,
    },
    Layer {
        tile_size: 3168.0,
        reach: 1400.0,
        rate: 0.0134,
        phase: 5.4,
        random_phase: 2.7,
    },
    Layer {
        tile_size: 2768.0,
        reach: 1250.0,
        rate: 0.0156,
        phase: 1.5,
        random_phase: 5.6,
    },
    Layer {
        tile_size: 3040.0,
        reach: 1300.0,
        rate: 0.0142,
        phase: 3.4,
        random_phase: 0.2,
    },
    Layer {
        tile_size: 2704.0,
        reach: 1180.0,
        rate: 0.0161,
        phase: 0.8,
        random_phase: 3.1,
    },
    Layer {
        tile_size: 3104.0,
        reach: 1380.0,
        rate: 0.0139,
        phase: 4.8,
        random_phase: 1.7,
    },
    Layer {
        tile_size: 2496.0,
        reach: 1220.0,
        rate: 0.0152,
        phase: 3.0,
        random_phase: 4.6,
    },
    Layer {
        tile_size: 2848.0,
        reach: 1330.0,
        rate: 0.0147,
        phase: 0.4,
        random_phase: 2.3,
    },
];

fn frame_time(ideal: i64, refresh: i64, presentation: i64) -> i64 {
    if refresh <= 0 || presentation <= 0 {
        return ideal;
    }
    let lead = (refresh as f64 * FRAME_LEAD) as i64;
    let refreshes = ((ideal + lead - presentation) as f64 / refresh as f64).round() as i64;
    presentation + refreshes * refresh - lead
}

type LayerColors = [[f32; 4]; LAYER_COUNT];

#[derive(Clone, Copy)]
struct Crossfade {
    from: LayerColors,
    elapsed: f32,
}

fn crossfaded(from: &LayerColors, to: &LayerColors, progress: f32) -> LayerColors {
    let progress = progress.clamp(0.0, 1.0);
    let eased = progress * progress * (3.0 - 2.0 * progress);
    let mut colors = *to;
    for (color, (from, to)) in colors.iter_mut().zip(from.iter().zip(to)) {
        let start = if from[3] <= 0.0 {
            [to[0], to[1], to[2], 0.0]
        } else {
            *from
        };
        for (channel, (start, end)) in color.iter_mut().zip(start.iter().zip(to)) {
            *channel = start + (end - start) * eased;
        }
    }
    colors
}

fn fade_seconds(swap_speed: f64) -> f32 {
    FADE_SECONDS.min((COLOR_SWAP_SECONDS / swap_speed) as f32 / FADES_PER_SWAP)
}

const LINEAR_DEPTH_FROM: f64 = 2600.0;
const SWAY_RATE: f64 = 3.0;
const SWAY_REACH: f64 = 0.5;
const GOLDEN: f64 = 1.618_033_988_749_895;
const SQRT_3: f64 = 1.732_050_807_568_877_2;
const RANDOM_RATE: f64 = 1.3;

struct Loop {
    size: f64,
    turns: f64,
    phase_mix: f64,
}

const RANDOM_LOOPS: [Loop; 3] = [
    Loop {
        size: 0.62,
        turns: 1.0,
        phase_mix: 0.0,
    },
    Loop {
        size: 0.2,
        turns: -SQRT_2,
        phase_mix: 1.0,
    },
    Loop {
        size: 0.03,
        turns: -GOLDEN * SQRT_3 * 1.5,
        phase_mix: 2.0,
    },
];

#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Path {
    movement: BackgroundMovement,
    direction: f64,
}

impl Path {
    fn heading(movement: BackgroundMovement, compass_degrees: f64) -> Self {
        Self {
            movement,
            direction: (compass_degrees - 90.0).to_radians(),
        }
    }
}

fn layer_offset(index: usize, motion: Motion, path: Path) -> (f64, f64) {
    let layer = &LAYERS[index];
    let time = motion.travel;
    match path.movement {
        BackgroundMovement::None => (0.0, 0.0),
        BackgroundMovement::Linear => linear(layer, time, path.direction),
        BackgroundMovement::Sway => sway(layer, index, time, path.direction),
        BackgroundMovement::Random => random(layer, index, time),
    }
}

fn along(direction: f64, distance: f64) -> (f64, f64) {
    let (sin, cos) = direction.sin_cos();
    (distance * cos, distance * sin)
}

fn linear(layer: &Layer, time: f64, direction: f64) -> (f64, f64) {
    let depth = f64::from(layer.tile_size) / LINEAR_DEPTH_FROM;
    along(direction, layer.reach * layer.rate * depth * time)
}

fn sway(layer: &Layer, index: usize, time: f64, direction: f64) -> (f64, f64) {
    let lag = TAU * index as f64 / LAYER_COUNT as f64;
    let reach = layer.reach * SWAY_REACH * (layer.rate * SWAY_RATE * time - lag).sin();
    along(direction, reach)
}

fn random(layer: &Layer, index: usize, time: f64) -> (f64, f64) {
    let side = if index % 2 == 0 { 1.0 } else { -1.0 };
    let turned = side * layer.rate * RANDOM_RATE * time;
    RANDOM_LOOPS
        .iter()
        .enumerate()
        .fold((0.0, 0.0), |(x, y), (index, random_loop)| {
            let start = if index == 0 {
                layer.phase
            } else {
                layer.random_phase * random_loop.phase_mix
            };
            let (sin, cos) = (random_loop.turns * turned + start).sin_cos();
            let reach = layer.reach * random_loop.size;
            (x + reach * cos, y + reach * sin)
        })
}

fn advance_zoom(position: f64, seconds: f64, speed: f64, hold: f64) -> f64 {
    if speed <= 0.0 {
        return position;
    }
    let zoom = ZOOM_SECONDS / speed;
    let hold = hold.max(0.0);
    let mut left = seconds.max(0.0) % (2.0 * (zoom + hold));
    let mut position = position.rem_euclid(ZOOM_PARTS);
    loop {
        let part = position.floor();
        let duration = if part % 2.0 == 0.0 { zoom } else { hold };
        let remaining = (part + 1.0 - position) * duration;
        if left < remaining {
            return position + left / duration;
        }
        left -= remaining;
        position = (part + 1.0) % ZOOM_PARTS;
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Default)]
struct BloomTiming {
    fade_in: f64,
    hold: f64,
    fade_out: f64,
    rest: f64,
}

impl BloomTiming {
    fn from_seconds(fade_in: f64, hold: f64, fade_out: f64, rest: f64) -> Self {
        Self {
            fade_in: fade_in.max(0.0),
            hold: hold.max(0.0),
            fade_out: fade_out.max(0.0),
            rest: rest.max(0.0),
        }
    }

    fn fades(self) -> bool {
        self.fade_in > 0.0 || self.fade_out > 0.0
    }

    fn cycle(self) -> f64 {
        self.fade_in + self.hold + self.fade_out + self.rest
    }
}

fn bloom(index: usize, layers: usize, time: f64, timing: BloomTiming) -> (f64, f64) {
    let BloomTiming {
        fade_in,
        hold,
        fade_out,
        ..
    } = timing;
    let cycle = timing.cycle();
    let start = cycle * index as f64 / layers.max(1) as f64;
    let mut moment = (time + start).rem_euclid(cycle);
    let eased = |progress: f64| progress * progress * (3.0 - 2.0 * progress);
    if moment < fade_in {
        let opened = eased(moment / fade_in);
        return (1.0 - opened * (1.0 - BLOOM_FAINTEST), opened);
    }
    moment -= fade_in;
    if moment < hold {
        return (BLOOM_FAINTEST, 1.0);
    }
    moment -= hold;
    if moment < fade_out {
        return (BLOOM_FAINTEST, 1.0 - eased(moment / fade_out));
    }
    (BLOOM_FAINTEST, 0.0)
}

fn push_bloom(snapshot: &gtk::Snapshot, [r, g, b, a]: [f32; 4], threshold: f64, strength: f64) {
    let spread = f64::from(a) * strength / (1.0 - threshold).max(BLOOM_MIN_RANGE);
    let mut matrix = [0.0; 16];
    matrix[15] = spread as f32;
    let offset = graphene::Vec4::new(r, g, b, (-spread * threshold) as f32);
    snapshot.push_color_matrix(&graphene::Matrix::from_float(matrix), &offset);
}

fn zoom(position: f64, depth: f64) -> f64 {
    let position = position.rem_euclid(ZOOM_PARTS);
    let progress = position.fract();
    let eased = progress.powi(3) * (progress * (6.0 * progress - 15.0) + 10.0);
    let share = match position.floor() as u32 {
        0 => eased,
        1 => 1.0,
        2 => 1.0 - eased,
        _ => 0.0,
    };
    1.0 + depth * (2.0 * share - 1.0)
}

fn scramble(value: u64) -> u64 {
    let mut value = value.wrapping_add(0x9e37_79b9_7f4a_7c15);
    value = (value ^ (value >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    value = (value ^ (value >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    value ^ (value >> 31)
}

fn shuffled_round(round: usize, layers: usize) -> [usize; LAYER_COUNT] {
    let mut order = std::array::from_fn(|index| index);
    let mut state = scramble(round as u64);
    for last in (1..layers).rev() {
        state = scramble(state);
        order.swap(last, (state % (last as u64 + 1)) as usize);
    }
    order
}

fn swap_order(round: usize, layers: usize) -> [usize; LAYER_COUNT] {
    if layers <= 2 {
        return std::array::from_fn(|index| index);
    }
    let mut order = shuffled_round(round, layers);
    if round > 0 && order[0] == shuffled_round(round - 1, layers)[layers - 1] {
        order.swap(0, 1);
    }
    order
}

fn layer_color(palette: &[[u8; 3]], index: usize, swap: f64, layers: usize) -> [f32; 3] {
    let swaps = swap / COLOR_SWAP_SECONDS;
    let swap_count = swaps.floor();
    let turn = swap_count as usize;
    let (round, place) = (turn / layers, turn % layers);
    let order = swap_order(round, layers);
    let swapping = order[place];
    let position = order[..layers]
        .iter()
        .position(|&layer| layer == index)
        .unwrap_or(layers);
    let finished = round + usize::from(position < place);
    let from = palette[(index + finished) % palette.len()];
    let progress = if index == swapping {
        (swaps - swap_count) as f32
    } else {
        0.0
    };
    let eased = progress * progress * (3.0 - 2.0 * progress);
    let to = palette[(index + finished + 1) % palette.len()];
    [0, 1, 2].map(|channel| {
        let from = f32::from(from[channel]);
        let to = f32::from(to[channel]);
        (from + (to - from) * eased) / 255.0
    })
}

fn view_stretch(width: f32, height: f32) -> f64 {
    (f64::from(width.max(height)) / STRETCH_FROM).max(1.0)
}

fn layer_tile(
    index: usize,
    motion: Motion,
    scale: f64,
    center: (f32, f32),
    stretch: f64,
    zoom_depth: f64,
    path: Path,
) -> graphene::Rect {
    let base = f64::from(LAYERS[index].tile_size) * stretch;
    let device_size = (base * zoom(motion.zoom, zoom_depth) * scale).round();
    let size = device_size / scale;
    let zoom = size / base;
    let (x, y) = layer_offset(index, motion, path);
    let (x, y) = (x * stretch, y * stretch);
    let place = |position: f64, center: f32| {
        let center = f64::from(center);
        let zoomed = center + (position - center) * zoom;
        (zoomed.rem_euclid(size) * scale).round() as f32
    };
    graphene::Rect::new(
        place(x, center.0),
        place(y, center.1),
        device_size as f32,
        device_size as f32,
    )
}

fn tiles_in_view(
    tile: &graphene::Rect,
    bounds: &graphene::Rect,
) -> impl Iterator<Item = (graphene::Rect, graphene::Rect)> {
    let size = tile.width();
    let first_column = ((bounds.x() - tile.x()) / size).floor() as i32;
    let last_column = ((bounds.x() + bounds.width() - tile.x()) / size).ceil() as i32;
    let first_row = ((bounds.y() - tile.y()) / size).floor() as i32;
    let last_row = ((bounds.y() + bounds.height() - tile.y()) / size).ceil() as i32;
    let (origin_x, origin_y, bounds) = (tile.x(), tile.y(), *bounds);
    (first_row..last_row)
        .flat_map(move |row| (first_column..last_column).map(move |column| (row, column)))
        .filter_map(move |(row, column)| {
            let x = origin_x + column as f32 * size;
            let y = origin_y + row as f32 * size;
            let tile = graphene::Rect::new(x, y, size, size);
            tile.intersection(&bounds).map(|in_view| (tile, in_view))
        })
}

fn find_texture(name: &str) -> Option<BackgroundTexture> {
    background_texture(name).or_else(|| {
        warn!("No texture called {name}");
        background_texture(BACKGROUND_TEXTURE_FALLBACK)
    })
}

fn load_masks(texture: &BackgroundTexture) -> Option<[gdk::Texture; CHANNELS]> {
    let path = texture.path();
    match gdk::Texture::from_filename(path) {
        Ok(texture) => Some(channel_masks(&texture)),
        Err(error) => {
            warn!("Could not load texture {}: {error}", path.display());
            None
        }
    }
}

fn channel_masks(texture: &gdk::Texture) -> [gdk::Texture; CHANNELS] {
    let (width, height) = (texture.width(), texture.height());
    let mut downloader = gdk::TextureDownloader::new(texture);
    downloader.set_format(gdk::MemoryFormat::R16g16b16a16);
    let (pixels, stride) = downloader.download_bytes();
    std::array::from_fn(|channel| {
        let coverage: Vec<u8> = pixels
            .chunks(stride)
            .flat_map(|row| row.chunks_exact(8).take(width as usize))
            .flat_map(|pixel| [pixel[channel * 2], pixel[channel * 2 + 1]])
            .collect();
        gdk::MemoryTexture::new(
            width,
            height,
            gdk::MemoryFormat::A16,
            &glib::Bytes::from_owned(coverage),
            width as usize * 2,
        )
        .upcast()
    })
}

fn append_layers(
    snapshot: &gtk::Snapshot,
    masks: &[gdk::Texture; CHANNELS],
    bounds: &graphene::Rect,
    colors: &[[f32; 4]],
    motion: Motion,
    scale: f64,
    zoom_depth: f64,
    path: Path,
    blooms: Option<BloomTiming>,
) {
    let center = (bounds.width() / 2.0, bounds.height() / 2.0);
    let stretch = view_stretch(bounds.width(), bounds.height());
    let device_scale = scale as f32;
    let device_bounds = graphene::Rect::new(
        0.0,
        0.0,
        bounds.width() * device_scale,
        bounds.height() * device_scale,
    );
    snapshot.save();
    snapshot.scale(1.0 / device_scale, 1.0 / device_scale);
    for (index, &rgba) in colors.iter().enumerate() {
        let [r, g, b, a] = rgba;
        let (threshold, strength) = match blooms {
            Some(timing) => bloom(index, colors.len(), motion.bloom, timing),
            None => (0.0, 1.0),
        };
        if strength <= 0.0 {
            continue;
        }
        let color = gdk::RGBA::new(r, g, b, a);
        let grid = layer_tile(index, motion, scale, center, stretch, zoom_depth, path);
        for (tile, in_view) in tiles_in_view(&grid, &device_bounds) {
            snapshot.push_clip(&in_view);
            if blooms.is_some() {
                push_bloom(snapshot, rgba, threshold, strength);
                snapshot.append_texture(&masks[index % CHANNELS], &tile);
                snapshot.pop();
            } else {
                snapshot.push_mask(gsk::MaskMode::Alpha);
                snapshot.append_texture(&masks[index % CHANNELS], &tile);
                snapshot.pop();
                snapshot.append_color(&color, &tile);
                snapshot.pop();
            }
            snapshot.pop();
        }
    }
    snapshot.restore();
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Pacer {
    frames: u32,
    missed: u32,
    slowed: bool,
}

impl Pacer {
    fn frame(&mut self, missed: bool) -> bool {
        if self.slowed {
            return false;
        }
        self.frames += 1;
        self.missed += u32::from(missed);
        if self.missed >= PACING_MISSED_LIMIT {
            self.slowed = true;
            return true;
        }
        if self.frames >= PACING_WINDOW {
            *self = Self::default();
        }
        false
    }

    fn interval(self, chosen: i64) -> i64 {
        if self.slowed {
            chosen.max(SLOWED_FRAME_INTERVAL)
        } else {
            chosen
        }
    }
}

fn dither_texture() -> gdk::Texture {
    let alpha = DITHER_STRENGTH * 65535.0;
    let mut state: u32 = 0x9e37_79b9;
    let pixels: Vec<u8> = (0..DITHER_SIZE * DITHER_SIZE)
        .flat_map(|_| {
            state ^= state << 13;
            state ^= state >> 17;
            state ^= state << 5;
            let gray = (f64::from(state) / f64::from(u32::MAX) * alpha).round() as u16;
            let alpha = alpha.round() as u16;
            [gray, gray, gray, alpha]
        })
        .flat_map(u16::to_ne_bytes)
        .collect();
    gdk::MemoryTexture::new(
        DITHER_SIZE as i32,
        DITHER_SIZE as i32,
        gdk::MemoryFormat::R16g16b16a16Premultiplied,
        &glib::Bytes::from_owned(pixels),
        DITHER_SIZE * 8,
    )
    .upcast()
}

fn append_dither(
    snapshot: &gtk::Snapshot,
    dither: &gdk::Texture,
    bounds: &graphene::Rect,
    scale: f64,
) {
    let scale = scale as f32;
    snapshot.save();
    snapshot.scale(1.0 / scale, 1.0 / scale);
    let device_bounds =
        graphene::Rect::new(0.0, 0.0, bounds.width() * scale, bounds.height() * scale);
    snapshot.push_repeat(&device_bounds, None);
    let size = DITHER_SIZE as f32;
    snapshot.append_texture(dither, &graphene::Rect::new(0.0, 0.0, size, size));
    snapshot.pop();
    snapshot.restore();
}

fn append_gradient(snapshot: &gtk::Snapshot, bounds: &graphene::Rect, colors: &[[f32; 4]]) {
    let rgba = |[r, g, b, a]: [f32; 4]| gdk::RGBA::new(r, g, b, a);
    if colors.len() == 1 {
        snapshot.append_color(&rgba(colors[0]), bounds);
        return;
    }
    let last = (colors.len() - 1) as f32;
    let stops: Vec<gsk::ColorStop> = colors
        .iter()
        .enumerate()
        .map(|(index, &color)| gsk::ColorStop::new(index as f32 / last, rgba(color)))
        .collect();
    snapshot.append_linear_gradient(
        bounds,
        &graphene::Point::new(0.0, 0.0),
        &graphene::Point::new(bounds.width(), bounds.height()),
        &stops,
    );
}

mod imp {
    use super::*;

    #[derive(Default)]
    pub struct AnimatedBackground {
        pub masks: RefCell<Option<Option<[gdk::Texture; CHANNELS]>>>,
        pub texture_name: RefCell<String>,
        pub texture: RefCell<Option<BackgroundTexture>>,
        pub(super) bloom_timing: Cell<BloomTiming>,
        pub palette: RefCell<Vec<[u8; 3]>>,
        pub color_pool: Cell<usize>,
        pub color_intensity: Cell<f32>,
        pub zoom_depth: Cell<f64>,
        pub(super) path: Cell<Path>,
        pub lightness: Cell<(f64, f64)>,
        pub style: Cell<BackgroundStyle>,
        pub gradient_colors: Cell<usize>,
        pub dither: OnceCell<gdk::Texture>,
        pub layers: Cell<usize>,
        pub colors: Cell<LayerColors>,
        pub target: Cell<LayerColors>,
        pub(super) crossfade: Cell<Option<Crossfade>>,
        pub crossfade_seconds: Cell<f32>,
        pub playing: Cell<bool>,
        pub(super) motion: Cell<Motion>,
        pub(super) speeds: Cell<MotionSpeeds>,
        pub last_frame: Cell<Option<i64>>,
        pub frame_pending: Cell<bool>,
        pub frame_interval: Cell<i64>,
        pub(super) pacer: Cell<Pacer>,
        pub last_drawn: Cell<i64>,
        pub timer: RefCell<Option<glib::SourceId>>,
        pub ideal_frame: Cell<i64>,
    }

    #[glib::object_subclass]
    impl ObjectSubclass for AnimatedBackground {
        const NAME: &'static str = "AnimatedBackground";
        type Type = super::AnimatedBackground;
        type ParentType = gtk::Widget;
    }

    impl ObjectImpl for AnimatedBackground {
        fn constructed(&self) {
            self.parent_constructed();
            let widget = self.obj();
            widget.set_can_target(false);
            widget.set_hexpand(true);
            widget.set_vexpand(true);
            let background = widget.downgrade();
            widget
                .settings()
                .connect_gtk_enable_animations_notify(move |_| {
                    if let Some(background) = background.upgrade() {
                        background.update_target();
                    }
                });
        }
    }

    impl WidgetImpl for AnimatedBackground {
        fn map(&self) {
            self.parent_map();
            self.obj().update_timer();
        }

        fn unmap(&self) {
            self.parent_unmap();
            self.obj().update_timer();
        }

        fn snapshot(&self, snapshot: &gtk::Snapshot) {
            self.frame_pending.set(false);
            let now = glib::monotonic_time();
            if now - self.last_drawn.replace(now) > UNSEEN_FOR {
                self.pacer.set(Pacer::default());
            }
            let colors = self.colors.get();
            if colors.iter().all(|color| color[3] <= 0.0) {
                return;
            }
            let widget = self.obj();
            let bounds =
                graphene::Rect::new(0.0, 0.0, widget.width() as f32, widget.height() as f32);
            let scale = widget
                .native()
                .and_then(|native| native.surface())
                .map_or(1.0, |surface| surface.scale());
            let dither = self.dither.get_or_init(dither_texture);
            if self.style.get() == BackgroundStyle::Gradient {
                let count = self.gradient_colors.get().clamp(1, LAYER_COUNT);
                append_gradient(snapshot, &bounds, &colors[..count]);
                append_dither(snapshot, dither, &bounds, scale);
                return;
            }
            let texture = self.texture.borrow();
            let Some(texture) = texture.as_ref() else {
                return;
            };
            let mut masks = self.masks.borrow_mut();
            let Some(masks) = masks.get_or_insert_with(|| load_masks(texture)) else {
                return;
            };
            let layers = self.layers.get();
            append_layers(
                snapshot,
                masks,
                &bounds,
                &colors[..layers],
                self.motion.get(),
                scale,
                self.zoom_depth.get(),
                self.path.get(),
                Some(self.bloom_timing.get()).filter(|timing| timing.fades()),
            );
            append_dither(snapshot, dither, &bounds, scale);
        }
    }
}

glib::wrapper! {
    pub struct AnimatedBackground(ObjectSubclass<imp::AnimatedBackground>)
        @extends gtk::Widget,
        @implements gtk::Accessible, gtk::Buildable, gtk::ConstraintTarget;
}

impl AnimatedBackground {
    pub fn configure(&self, settings: &NowPlayingBackgroundSettings) {
        let imp = self.imp();
        imp.style.set(settings.style);
        self.set_visible(settings.style != BackgroundStyle::Plain);
        if *imp.texture_name.borrow() != settings.texture {
            imp.texture_name.replace(settings.texture.clone());
            imp.texture.replace(find_texture(&settings.texture));
            imp.masks.replace(None);
        }
        let timing = if settings.fade {
            BloomTiming::from_seconds(
                settings.fade_in,
                settings.fade_hold,
                settings.fade_out,
                settings.fade_rest,
            )
        } else {
            BloomTiming::default()
        };
        let blooms = timing.fades();
        imp.speeds.set(MotionSpeeds {
            travel: if settings.movement == BackgroundMovement::None {
                0.0
            } else {
                settings.movement_speed
            },
            zoom: if settings.zoom {
                settings.zoom_speed
            } else {
                0.0
            },
            zoom_hold: settings.zoom_hold,
            color_swap: settings.color_swap_speed,
            bloom: if blooms { 1.0 } else { 0.0 },
        });
        imp.bloom_timing.set(timing);
        imp.path
            .set(Path::heading(settings.movement, settings.direction));
        imp.frame_interval
            .set(1_000_000 / i64::from(settings.frame_rate.max(1)));
        imp.pacer.set(Pacer::default());
        imp.crossfade_seconds
            .set(settings.crossfade.clamp(0.0, 5.0) as f32);
        imp.color_pool.set(settings.color_pool as usize);
        imp.color_intensity
            .set(settings.color_intensity.clamp(0.0, 1.0));
        imp.zoom_depth.set(if settings.zoom {
            (settings.zoom_depth / 100.0).clamp(0.0, 0.5)
        } else {
            0.0
        });
        imp.lightness
            .set((f64::from(settings.darkest), f64::from(settings.lightest)));
        imp.layers
            .set((settings.layers as usize).clamp(1, LAYER_COUNT));
        self.update_target();
    }

    fn set_colors(&self, colors: &[[u8; 3]]) {
        let imp = self.imp();
        imp.palette.replace(colors.to_vec());
        if self.is_mapped() && imp.crossfade_seconds.get() > 0.0 {
            imp.crossfade.set(Some(Crossfade {
                from: imp.colors.get(),
                elapsed: 0.0,
            }));
            self.update_target();
        } else {
            imp.crossfade.set(None);
            self.update_target();
            imp.colors.set(imp.target.get());
        }
    }

    pub fn set_artwork(&self, artwork: Option<&gdk::Texture>) {
        let colors = artwork
            .map(|texture| {
                let mut downloader = gdk::TextureDownloader::new(texture);
                downloader.set_format(gdk::MemoryFormat::R8g8b8a8);
                let (pixels, stride) = downloader.download_bytes();
                dominant_colors(&pixels, stride)
            })
            .unwrap_or_default();
        self.set_colors(&colors);
    }

    fn update_target(&self) {
        self.refresh_target();
        let imp = self.imp();
        if !self.settings().is_gtk_enable_animations() {
            imp.crossfade.set(None);
            imp.colors.set(imp.target.get());
        }
        self.queue_draw();
        self.update_timer();
    }

    fn refresh_target(&self) {
        let imp = self.imp();
        let (darkest, lightest) = imp.lightness.get();
        let palette = within_lightness(&imp.palette.borrow(), darkest, lightest);
        let gradient = imp.style.get() == BackgroundStyle::Gradient;
        let pool = if gradient {
            GRADIENT_COLORS
        } else {
            imp.color_pool.get()
        };
        let colors = &palette[..pool.min(palette.len())];
        let shaded = match colors {
            [only] => within_lightness(&shades(*only, SHADES), darkest, lightest),
            _ => Vec::new(),
        };
        let colors = if shaded.is_empty() { colors } else { &shaded };
        let swap = imp.motion.get().color_swap;
        let layers = imp.layers.get();
        let intensity = imp.color_intensity.get();
        if gradient && !colors.is_empty() {
            imp.gradient_colors.set(colors.len());
        }
        let mut current = imp.colors.get();
        let mut target = imp.target.get();
        for index in 0..LAYER_COUNT {
            if colors.is_empty() {
                target[index][3] = 0.0;
                continue;
            }
            let [r, g, b] = if gradient {
                let [r, g, b] = colors[index % colors.len()];
                [r, g, b].map(|channel| f32::from(channel) / 255.0)
            } else {
                layer_color(colors, index, swap, layers)
            };
            target[index] = [r, g, b, intensity];
            if current[index][3] <= 0.0 {
                current[index] = [r, g, b, 0.0];
            }
        }
        imp.colors.set(current);
        imp.target.set(target);
    }

    fn is_animated(&self) -> bool {
        self.imp().style.get() == BackgroundStyle::Animated
    }

    pub fn set_playing(&self, playing: bool) {
        self.imp().playing.set(playing);
        self.update_timer();
    }

    fn wants_frames(&self) -> bool {
        let imp = self.imp();
        self.is_mapped()
            && self.settings().is_gtk_enable_animations()
            && ((imp.playing.get()
                && self.is_animated()
                && imp.speeds.get().any_moving()
                && !imp.palette.borrow().is_empty())
                || imp.crossfade.get().is_some()
                || imp.colors.get() != imp.target.get())
    }

    fn update_timer(&self) {
        let imp = self.imp();
        if self.wants_frames() == imp.timer.borrow().is_some() {
            return;
        }
        if let Some(timer) = imp.timer.take() {
            timer.remove();
            return;
        }
        imp.last_frame.set(None);
        imp.frame_pending.set(false);
        imp.ideal_frame.set(glib::monotonic_time());
        self.schedule_frame();
    }

    fn schedule_frame(&self) {
        let imp = self.imp();
        let now = glib::monotonic_time();
        let interval = imp.pacer.get().interval(imp.frame_interval.get());
        let ideal = (imp.ideal_frame.get() + interval).max(now);
        imp.ideal_frame.set(ideal);
        let (refresh, presentation) = self
            .frame_clock()
            .map_or((0, 0), |clock| clock.refresh_info(now));
        let at = frame_time(ideal, refresh, presentation);
        let background = self.downgrade();
        let timer = glib::timeout_add_local_once(
            Duration::from_micros((at - now).max(0) as u64),
            move || {
                let Some(background) = background.upgrade() else {
                    return;
                };
                background.imp().timer.take();
                background.advance();
                if background.wants_frames() {
                    background.schedule_frame();
                }
            },
        );
        imp.timer.replace(Some(timer));
    }

    fn advance(&self) {
        let imp = self.imp();
        let mut pacer = imp.pacer.get();
        let missed = imp.frame_pending.get();
        if pacer.frame(missed) {
            debug!("background: frames are late, so it slows to 30 a second");
        }
        imp.pacer.set(pacer);
        if missed {
            self.queue_draw();
            return;
        }
        let now = glib::monotonic_time();
        let elapsed = imp
            .last_frame
            .replace(Some(now))
            .map_or(0.0, |last| (now - last) as f64 / 1_000_000.0);
        if imp.playing.get() && self.is_animated() {
            imp.motion
                .set(imp.motion.get().advanced(elapsed, imp.speeds.get()));
            self.refresh_target();
        }

        if let Some(mut crossfade) = imp.crossfade.get() {
            crossfade.elapsed += elapsed as f32;
            let seconds = imp.crossfade_seconds.get();
            let progress = if seconds > 0.0 {
                crossfade.elapsed / seconds
            } else {
                1.0
            };
            let target = imp.target.get();
            if progress >= 1.0 {
                imp.crossfade.set(None);
                imp.colors.set(target);
            } else {
                imp.crossfade.set(Some(crossfade));
                imp.colors
                    .set(crossfaded(&crossfade.from, &target, progress));
            }
            imp.frame_pending.set(true);
            self.queue_draw();
            return;
        }

        let swap_speed = if self.is_animated() {
            imp.speeds.get().color_swap
        } else {
            0.0
        };
        let fade = fade_seconds(swap_speed);
        let step = 1.0 - (-elapsed as f32 / fade).exp();
        let target = imp.target.get();
        let mut colors = imp.colors.get();
        let mut settled = true;
        for (color, target) in colors.iter_mut().zip(&target) {
            for (channel, target) in color.iter_mut().zip(target) {
                *channel += (target - *channel) * step;
                if (target - *channel).abs() < SETTLED {
                    *channel = *target;
                } else {
                    settled = false;
                }
            }
        }
        imp.colors.set(if settled { target } else { colors });
        imp.frame_pending.set(true);
        self.queue_draw();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const DEPTH: f64 = 0.07;
    const RANDOM: Path = Path {
        movement: BackgroundMovement::Random,
        direction: 0.0,
    };

    fn moving(movement: BackgroundMovement) -> Path {
        Path::heading(movement, 110.0)
    }

    fn motion_at(time: f64) -> Motion {
        Motion {
            travel: time,
            zoom: time,
            color_swap: time,
            bloom: time,
        }
    }

    const PALETTE: [[u8; 3]; 4] = [[255, 0, 0], [0, 255, 0], [0, 0, 255], [255, 255, 255]];

    fn color_after(index: usize, count: u32, layers: usize) -> [f32; 3] {
        let swap = f64::from(count) * COLOR_SWAP_SECONDS;
        layer_color(&PALETTE, index, swap, layers)
    }

    fn palette_color(index: usize) -> [f32; 3] {
        PALETTE[index % PALETTE.len()].map(|channel| f32::from(channel) / 255.0)
    }

    fn swapping_at(count: u32, layers: usize) -> Vec<usize> {
        let halfway = COLOR_SWAP_SECONDS * (f64::from(count) + 0.5);
        (0..layers)
            .filter(|&index| {
                layer_color(&PALETTE, index, halfway, layers) != color_after(index, count, layers)
            })
            .collect()
    }

    #[test]
    fn layers_swap_colors_one_at_a_time() {
        for layers in [1, 2, 3, 6, LAYER_COUNT] {
            for count in 0..(layers as u32 * 20) {
                assert_eq!(swapping_at(count, layers).len(), 1, "swap {count}");
            }
        }
    }

    #[test]
    fn every_layer_swaps_once_a_round_in_a_random_order() {
        let layers = 6;
        let rounds: Vec<Vec<usize>> = (0..20)
            .map(|round| {
                (0..layers as u32)
                    .map(|place| swapping_at(round * layers as u32 + place, layers)[0])
                    .collect()
            })
            .collect();
        for round in &rounds {
            let mut sorted = round.clone();
            sorted.sort_unstable();
            assert_eq!(sorted, (0..layers).collect::<Vec<_>>());
        }
        assert!(rounds.windows(2).any(|pair| pair[0] != pair[1]));
        assert!(rounds
            .iter()
            .any(|round| *round != (0..layers).collect::<Vec<_>>()));
    }

    #[test]
    fn no_layer_swaps_twice_in_a_row() {
        for layers in [2, 3, 6, LAYER_COUNT] {
            let swaps: Vec<usize> = (0..(layers as u32 * 30))
                .map(|count| swapping_at(count, layers)[0])
                .collect();
            assert!(
                swaps.windows(2).all(|pair| pair[0] != pair[1]),
                "{layers} layers"
            );
        }
    }

    #[test]
    fn each_layer_goes_through_every_color_and_back_to_the_first() {
        for layers in [1, 2, 3, 6] {
            for index in 0..layers {
                for round in 0..9 {
                    assert_eq!(
                        color_after(index, round * layers as u32, layers),
                        palette_color(index + round as usize)
                    );
                }
            }
        }
    }

    #[test]
    fn a_swap_blends_gradually() {
        let first = swap_order(0, 3)[0];
        let halfway = layer_color(&PALETTE, first, COLOR_SWAP_SECONDS / 2.0, 3);
        let (from, to) = (palette_color(first), palette_color(first + 1));
        assert_eq!(
            halfway,
            [0, 1, 2].map(|channel| (from[channel] + to[channel]) / 2.0)
        );

        let distance = |a: [f32; 3], b: [f32; 3]| (0..3).map(|i| (a[i] - b[i]).abs()).sum::<f32>();
        for index in 0..3 {
            let mut last = layer_color(&PALETTE, index, 0.0, 3);
            for tenth in 1..2000 {
                let color = layer_color(&PALETTE, index, f64::from(tenth) / 10.0, 3);
                assert!(distance(color, last) < 0.1);
                last = color;
            }
        }
    }

    #[test]
    fn frames_keep_in_step_with_the_monitor() {
        let refresh = 16_667;
        let presentation = 1_000_000;
        let lead = (refresh as f64 * FRAME_LEAD) as i64;
        for ideal in [1_000_000, 1_033_333, 1_050_000, 987_654_321] {
            let at = frame_time(ideal, refresh, presentation);
            assert_eq!((at + lead - presentation).rem_euclid(refresh), 0);
            assert!((at - ideal).abs() <= refresh / 2 + 1);
        }
    }

    #[test]
    fn frames_are_on_time_when_the_monitor_is_not_known() {
        assert_eq!(frame_time(1234, 0, 0), 1234);
        assert_eq!(frame_time(1234, 16_667, 0), 1234);
    }

    #[test]
    fn frames_keep_their_rate_on_any_monitor() {
        for (hz, rate, expected) in [
            (60, 30, 30),
            (60, 60, 60),
            (75, 30, 30),
            (75, 60, 60),
            (120, 30, 30),
            (120, 60, 60),
            (144, 30, 30),
            (144, 60, 60),
            (240, 30, 30),
            (240, 60, 60),
            (30, 60, 30),
        ] {
            let (refresh, interval) = (1_000_000 / hz, 1_000_000 / rate);
            let mut frames: Vec<i64> = (1..=rate * 10)
                .map(|n| frame_time(i64::from(n) * i64::from(interval), i64::from(refresh), 7))
                .collect();
            frames.dedup();
            let shown = frames.len() as f64 / 10.0;
            assert!(
                (shown - f64::from(expected)).abs() <= 1.0,
                "{} Hz at {} fps: {}",
                hz,
                rate,
                shown
            );
        }
    }

    #[test]
    fn the_fade_only_shortens_for_fast_swaps() {
        assert_eq!(fade_seconds(0.0), FADE_SECONDS);
        assert_eq!(fade_seconds(1.0), FADE_SECONDS);
        assert!(fade_seconds(100.0) < 0.03);
    }

    #[test]
    fn a_crossfade_eases_from_the_old_colors_to_the_new() {
        let mut from = [[0.0; 4]; LAYER_COUNT];
        from[0] = [0.0, 0.0, 0.0, 1.0];
        let to = [[1.0, 0.5, 0.25, 1.0]; LAYER_COUNT];
        assert_eq!(crossfaded(&from, &to, 0.0)[0], from[0]);
        assert_eq!(crossfaded(&from, &to, 1.0), to);
        let early = crossfaded(&from, &to, 0.1)[0][0];
        let middle = crossfaded(&from, &to, 0.5)[0];
        assert!(early < 0.1);
        assert_eq!(middle, [0.5, 0.25, 0.125, 1.0]);
    }

    #[test]
    fn a_crossfade_fades_new_layers_in_with_their_own_color() {
        let from = [[0.0; 4]; LAYER_COUNT];
        let to = [[1.0, 0.5, 0.25, 0.8]; LAYER_COUNT];
        assert_eq!(crossfaded(&from, &to, 0.5)[3], [1.0, 0.5, 0.25, 0.4]);
    }

    #[test]
    fn a_single_color_stays_put_while_swapping() {
        let palette = [[10, 20, 30]];
        let color = |swap| layer_color(&palette, 3, swap, 6);
        assert_eq!(color(0.0), color(COLOR_SWAP_SECONDS * 2.5));
    }

    #[test]
    fn a_new_speed_continues_from_the_current_position() {
        let speeds = MotionSpeeds {
            travel: 2.0,
            zoom: 0.5,
            zoom_hold: 0.0,
            color_swap: 3.0,
            bloom: 1.0,
        };
        let motion = motion_at(10.0).advanced(4.0, speeds);
        assert_eq!(
            motion,
            Motion {
                travel: 18.0,
                zoom: 2.25,
                color_swap: 22.0,
                bloom: 14.0,
            }
        );
    }

    const FADE_IN: f64 = 3.0;
    const HOLD: f64 = 1.5;
    const FADE_OUT: f64 = 2.0;
    const REST: f64 = 1.0;
    const TIMING: BloomTiming = BloomTiming {
        fade_in: FADE_IN,
        hold: HOLD,
        fade_out: FADE_OUT,
        rest: REST,
    };
    const CYCLE: f64 = FADE_IN + HOLD + FADE_OUT + REST;

    #[test]
    fn a_bloom_opens_from_the_strongest_values_and_fades_out() {
        assert_eq!(bloom(0, 1, 0.0, TIMING), (1.0, 0.0));
        let (opening, strength) = bloom(0, 1, FADE_IN / 2.0, TIMING);
        assert!(opening < 1.0 && opening > BLOOM_FAINTEST);
        assert!(strength > 0.0 && strength < 1.0);
        let opened = FADE_IN + HOLD / 2.0;
        assert_eq!(bloom(0, 1, opened, TIMING), (BLOOM_FAINTEST, 1.0));
        let fading = bloom(0, 1, FADE_IN + HOLD + 1.0, TIMING).1;
        assert!(fading > 0.0 && fading < 1.0);
        assert_eq!(bloom(0, 1, CYCLE - 0.1, TIMING).1, 0.0);
        assert_eq!(bloom(0, 1, CYCLE, TIMING), (1.0, 0.0));
    }

    #[test]
    fn the_thresholds_fall_steadily_while_opening() {
        let mut last = 1.0;
        for tenth in 1..=(FADE_IN as u32 * 10) {
            let (threshold, _) = bloom(0, 1, f64::from(tenth) / 10.0, TIMING);
            assert!(threshold <= last);
            last = threshold;
        }
    }

    #[test]
    fn the_fades_take_as_long_as_set() {
        let slow = BloomTiming::from_seconds(10.0, 4.0, 6.0, 3.0);
        assert!(bloom(0, 1, 9.0, slow).0 > BLOOM_FAINTEST);
        assert_eq!(bloom(0, 1, 13.5, slow), (BLOOM_FAINTEST, 1.0));
        let fading = 10.0 + 4.0 + 5.0;
        assert!(bloom(0, 1, fading, slow).1 > 0.0);
        assert_eq!(bloom(0, 1, fading + 1.5, slow).1, 0.0);
        assert_eq!(bloom(0, 1, 22.9, slow), (BLOOM_FAINTEST, 0.0));
        assert_eq!(bloom(0, 1, 23.0, slow), (1.0, 0.0));
    }

    #[test]
    fn fading_stops_only_without_either_fade() {
        assert!(!BloomTiming::from_seconds(0.0, 5.0, 0.0, 5.0).fades());
        assert!(BloomTiming::from_seconds(0.0, 1.5, 2.0, 1.0).fades());
        assert!(
            BloomTiming::from_seconds(-3.0, -1.0, 2.0, -1.0)
                == BloomTiming::from_seconds(0.0, 0.0, 2.0, 0.0)
        );
    }

    #[test]
    fn a_fade_that_is_off_happens_at_once() {
        let instant_in = BloomTiming::from_seconds(0.0, HOLD, 1.0, REST);
        assert_eq!(bloom(0, 1, 0.0, instant_in), (BLOOM_FAINTEST, 1.0));
        let instant_out = BloomTiming::from_seconds(1.0, HOLD, 0.0, REST);
        let after_hold = 1.0 + HOLD + 0.01;
        assert_eq!(bloom(0, 1, after_hold, instant_out).1, 0.0);
    }

    #[test]
    fn layers_bloom_at_different_times() {
        let moments: Vec<(f64, f64)> = (0..4).map(|index| bloom(index, 4, 0.0, TIMING)).collect();
        for pair in moments.windows(2) {
            assert_ne!(pair[0], pair[1]);
        }
    }

    fn mask_levels(file: &str) -> usize {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../..")
            .join("data/hicolor/texture")
            .join(file);
        let texture = gdk::Texture::from_filename(path).unwrap();
        let mask = &channel_masks(&texture)[0];
        let mut downloader = gdk::TextureDownloader::new(mask);
        downloader.set_format(gdk::MemoryFormat::A16);
        let (bytes, _) = downloader.download_bytes();
        let mut levels: Vec<u16> = bytes
            .chunks_exact(2)
            .map(|pair| u16::from_ne_bytes([pair[0], pair[1]]))
            .collect();
        levels.sort_unstable();
        levels.dedup();
        levels.len()
    }

    #[test]
    fn gradients_keep_more_than_8_bits_in_their_masks() {
        assert!(mask_levels("medium-blobs_blobs.png") > 1000);
    }

    #[test]
    fn textures_with_8_bits_still_load() {
        let levels = mask_levels("truchet_patterns.png");
        assert!(levels > 1 && levels <= 256);
    }

    #[test]
    fn the_dither_is_faint_and_varied() {
        let texture = dither_texture();
        let mut downloader = gdk::TextureDownloader::new(&texture);
        downloader.set_format(gdk::MemoryFormat::R16g16b16a16Premultiplied);
        let (bytes, _) = downloader.download_bytes();
        let values: Vec<u16> = bytes
            .chunks_exact(2)
            .map(|pair| u16::from_ne_bytes([pair[0], pair[1]]))
            .collect();
        let alpha = (DITHER_STRENGTH * 65535.0).round() as u16;
        let mut grays: Vec<u16> = values.chunks_exact(4).map(|pixel| pixel[0]).collect();
        assert!(values.chunks_exact(4).all(|pixel| pixel[3] == alpha));
        assert!(grays.iter().all(|&gray| gray <= alpha));
        grays.sort_unstable();
        grays.dedup();
        assert!(grays.len() > 100);
    }

    #[test]
    fn frames_slow_down_once_too_many_are_late() {
        let mut pacer = Pacer::default();
        for _ in 0..PACING_MISSED_LIMIT - 1 {
            assert!(!pacer.frame(true));
        }
        assert_eq!(pacer.interval(1_000_000 / 60), 1_000_000 / 60);
        assert!(pacer.frame(true));
        assert_eq!(pacer.interval(1_000_000 / 60), SLOWED_FRAME_INTERVAL);
        assert_eq!(pacer.interval(1_000_000 / 24), 1_000_000 / 24);
        assert!(!pacer.frame(true));
    }

    #[test]
    fn a_few_late_frames_now_and_then_are_forgiven() {
        let mut pacer = Pacer::default();
        for frame in 0..PACING_WINDOW * 20 {
            pacer.frame(frame % PACING_WINDOW < PACING_MISSED_LIMIT - 1);
        }
        assert!(!pacer.slowed);
    }

    #[test]
    fn the_view_only_stretches_past_its_reference_size() {
        assert_eq!(view_stretch(1280.0, 800.0), 1.0);
        assert_eq!(view_stretch(1920.0, 1080.0), 1.0);
        assert_eq!(view_stretch(3840.0, 2160.0), 2.0);
        assert_eq!(view_stretch(1440.0, 2880.0), 1.5);
    }

    #[test]
    fn a_stretched_view_looks_like_a_larger_copy_of_the_reference() {
        for index in 0..LAYER_COUNT {
            for second in [0.0, 37.0, 412.0] {
                let motion = motion_at(second);
                let reference = layer_tile(index, motion, 1.0, (960.0, 540.0), 1.0, DEPTH, RANDOM);
                let stretched =
                    layer_tile(index, motion, 1.0, (1920.0, 1080.0), 2.0, DEPTH, RANDOM);
                let size = stretched.width();
                let apart = |a: f32, b: f32| {
                    let gap = (a - b).rem_euclid(size);
                    gap.min(size - gap)
                };
                assert!((size - 2.0 * reference.width()).abs() <= 1.0);
                assert!(apart(stretched.x(), 2.0 * reference.x()) <= 2.0);
                assert!(apart(stretched.y(), 2.0 * reference.y()) <= 2.0);
            }
        }
    }

    #[test]
    fn zooms_in_and_out_around_the_tile_size() {
        let (mut smallest, mut largest) = (f64::MAX, 0.0_f64);
        for tenth in 0..=(ZOOM_PARTS as u32 * 10) {
            let zoom = zoom(f64::from(tenth) / 10.0, DEPTH);
            smallest = smallest.min(zoom);
            largest = largest.max(zoom);
        }
        assert!((largest - (1.0 + DEPTH)).abs() < 0.001);
        assert!((smallest - (1.0 - DEPTH)).abs() < 0.001);
        assert_eq!(zoom(0.5, DEPTH), 1.0);
    }

    #[test]
    fn a_zoom_slows_down_as_it_nears_full_zoom() {
        let speed = |position: f64| (zoom(position + 0.001, DEPTH) - zoom(position, DEPTH)).abs();
        let peak = speed(0.5);
        assert!(speed(0.9) < peak * 0.15);
        assert!(speed(0.95) < peak * 0.05);
        assert!(speed(2.9) < peak * 0.15);
        assert!(speed(0.05) < peak * 0.05);
    }

    #[test]
    fn a_zoom_holds_its_zoom_before_turning() {
        let zoomed_in = advance_zoom(0.0, ZOOM_SECONDS, 1.0, 3.0);
        assert_eq!(zoomed_in, 1.0);
        let held = advance_zoom(zoomed_in, 2.9, 1.0, 3.0);
        assert_eq!(zoom(held, DEPTH), 1.0 + DEPTH);
        let turning = advance_zoom(held, 0.2, 1.0, 3.0);
        assert!(zoom(turning, DEPTH) < 1.0 + DEPTH);
    }

    #[test]
    fn the_hold_does_not_follow_the_speed() {
        let held = advance_zoom(1.0, 2.0, 4.0, 3.0);
        assert!((held - (1.0 + 2.0 / 3.0)).abs() < 1e-9);
        let zooming = advance_zoom(0.0, 1.0, 4.0, 3.0);
        assert!((zooming - 0.5).abs() < 1e-9);
    }

    #[test]
    fn without_a_hold_the_zoom_turns_at_once() {
        assert!((advance_zoom(0.5, ZOOM_SECONDS, 1.0, 0.0) - 2.5).abs() < 1e-9);
        assert_eq!(advance_zoom(1.5, 1.0, 0.0, 3.0), 1.5);
    }

    #[test]
    fn tiles_stay_on_device_pixels_while_zooming() {
        for scale in [1.0, 1.25, 160.0 / 120.0, 1.5, 1.75, 2.0] {
            for index in 0..LAYER_COUNT {
                for tenth in 0..2000 {
                    let time = f64::from(tenth) / 10.0;
                    let tile = layer_tile(
                        index,
                        motion_at(time),
                        scale,
                        (701.0, 450.5),
                        1.0,
                        DEPTH,
                        RANDOM,
                    );
                    assert_eq!(tile.x().fract(), 0.0);
                    assert_eq!(tile.y().fract(), 0.0);
                    assert_eq!(tile.width().fract(), 0.0);
                    assert_eq!(tile.width(), tile.height());
                }
            }
        }
    }

    #[test]
    fn every_movement_but_none_moves_the_layers() {
        for movement in BackgroundMovement::ALL {
            for index in 0..LAYER_COUNT {
                let at = |second: u32| {
                    layer_offset(index, motion_at(f64::from(second)), moving(movement))
                };
                let moved: f64 = (1..=60)
                    .map(|second| {
                        let (from, to) = (at(second - 1), at(second));
                        (to.0 - from.0).hypot(to.1 - from.1)
                    })
                    .sum();
                if movement == BackgroundMovement::None {
                    assert_eq!(at(60), (0.0, 0.0));
                } else {
                    assert!(moved > 100.0, "{movement:?} layer {index}: {moved}");
                }
            }
        }
    }

    #[test]
    fn linear_keeps_going_while_the_others_stay_near_home() {
        for index in 0..LAYER_COUNT {
            let reach = |movement, time| {
                let (x, y) = layer_offset(index, motion_at(time), moving(movement));
                x.hypot(y)
            };
            assert!(
                reach(BackgroundMovement::Linear, 3600.0)
                    > 10.0 * reach(BackgroundMovement::Linear, 60.0)
            );
            for movement in [BackgroundMovement::Sway, BackgroundMovement::Random] {
                for minute in 0..600 {
                    let limit = LAYERS[index].reach * SQRT_2 * 1.01;
                    assert!(reach(movement, f64::from(minute) * 60.0) <= limit);
                }
            }
        }
    }

    #[test]
    fn linear_and_sway_travel_in_the_chosen_direction() {
        let away = |movement, degrees: f64, time: f64| {
            let (x, y) = layer_offset(0, motion_at(time), Path::heading(movement, degrees));
            let (sin, cos) = (degrees - 90.0).to_radians().sin_cos();
            let along = x * cos + y * sin;
            let across = -x * sin + y * cos;
            (along, across)
        };
        for degrees in [0.0, 90.0, 135.0, 180.0, 270.0] {
            let (along, across) = away(BackgroundMovement::Linear, degrees, 60.0);
            assert!(along > 100.0 && across.abs() < 1e-6, "linear at {degrees}°");
            for second in 0..600 {
                let (_, across) = away(BackgroundMovement::Sway, degrees, f64::from(second));
                assert!(across.abs() < 1e-6, "sway at {degrees}°");
            }
        }
        let (x, y) = layer_offset(
            0,
            motion_at(60.0),
            Path::heading(BackgroundMovement::Linear, 90.0),
        );
        assert!(x > 100.0 && y.abs() < 1e-6);
        let (x, y) = layer_offset(
            0,
            motion_at(60.0),
            Path::heading(BackgroundMovement::Linear, 180.0),
        );
        assert!(y > 100.0 && x.abs() < 1e-6);
    }

    #[test]
    fn tiles_in_view_cover_the_bounds_without_overlap() {
        let bounds = graphene::Rect::new(0.0, 0.0, 3000.0, 1000.0);
        for (x, y, size) in [
            (0.0, 0.0, 2400.0),
            (2399.0, 2399.0, 2400.0),
            (700.0, 300.0, 900.0),
            (3000.0, 1000.0, 3000.0),
        ] {
            let grid = graphene::Rect::new(x, y, size, size);
            let tiles: Vec<_> = tiles_in_view(&grid, &bounds).collect();
            let area: f32 = tiles
                .iter()
                .map(|(_, in_view)| in_view.width() * in_view.height())
                .sum();
            assert_eq!(area, bounds.width() * bounds.height());
            for (tile, in_view) in tiles {
                assert!((tile.x() - x).rem_euclid(size) == 0.0);
                assert!((tile.y() - y).rem_euclid(size) == 0.0);
                assert!(tile.contains_rect(&in_view) && bounds.contains_rect(&in_view));
            }
        }
    }

    #[test]
    fn zooming_keeps_the_center_in_place() {
        let center = (700.0, 450.0);
        // A point at the window's center in the unzoomed picture stays there:
        // its position within the tile grid is the same fraction of a tile
        for time in [2.0, 4.0, 10.0, 12.0] {
            let plain = layer_offset(0, motion_at(time), RANDOM);
            let tile = layer_tile(0, motion_at(time), 1.0, center, 1.0, DEPTH, RANDOM);
            let zoom = f64::from(tile.width()) / f64::from(LAYERS[0].tile_size);
            let in_grid =
                |point: f64, origin: f64, size: f64| (point - origin).rem_euclid(size) / size;
            let expected = in_grid(f64::from(center.0), plain.0, f64::from(LAYERS[0].tile_size));
            let actual = in_grid(
                f64::from(center.0),
                f64::from(tile.x()),
                f64::from(tile.width()),
            );
            assert!((expected - actual).abs() < 0.001, "zoom {}", zoom);
        }
    }

    #[test]
    fn layers_keep_changing_direction_slowly() {
        for index in 0..LAYERS.len() {
            let mut turning_left = 0;
            let mut turning_right = 0;
            let mut fastest: f64 = 0.0;
            let mut slowest = f64::MAX;
            let mut last = layer_offset(index, motion_at(0.0), RANDOM);
            let mut last_step = (0.0, 0.0);
            for second in 1..=3600 {
                let now = layer_offset(index, motion_at(f64::from(second)), RANDOM);
                let step = (now.0 - last.0, now.1 - last.1);
                fastest = fastest.max(step.0.hypot(step.1));
                slowest = slowest.min(step.0.hypot(step.1));
                let turn = last_step.0 * step.1 - last_step.1 * step.0;
                if turn > 0.0 {
                    turning_left += 1;
                } else if turn < 0.0 {
                    turning_right += 1;
                }
                last = now;
                last_step = step;
            }
            assert!(turning_left > 0 && turning_right > 0, "layer {}", index);
            assert!(fastest < 50.0, "layer {}: {} px/s", index, fastest);
            assert!(slowest > 4.0, "layer {} stalls: {} px/s", index, slowest);
        }
    }
}
