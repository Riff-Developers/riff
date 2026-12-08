use gtk::prelude::*;
use gtk::subclass::prelude::*;
use gtk::{gdk, glib, graphene};
use std::cell::{Cell, RefCell};
use std::time::Duration;

use crate::app::components::labels;
use crate::app::components::utils::format_duration;

const BAR_WIDTH: i32 = 2;
const BAR_SPACING: i32 = 2;
const UPCOMING_OPACITY: f32 = 0.2;
const HOVERED_OPACITY: f32 = 0.45;
const HIGH_CONTRAST_UPCOMING_OPACITY: f32 = 0.4;
const HIGH_CONTRAST_HOVERED_OPACITY: f32 = 0.7;
const KEY_STEP_MS: f64 = 5000.0;
const KEY_SEEK_DELAY: Duration = Duration::from_millis(300);
const GROW_MS: u32 = 250;
const HEIGHT: i32 = 64;
const BAR_PERCENTILE: f32 = 0.75;
const QUIET_PERCENTILE: f32 = 0.05;
const TYPICAL_HEIGHT: f32 = 0.6;
const MIN_RISE_DB: f32 = 3.0;
const MIN_FALL_DB: f32 = 6.0;
const FLAT_HEIGHT: i32 = 12;
const MIN_WIDTH: i32 = 120;
const SKELETON: &str = "skeleton";

type SeekHandler = Box<dyn Fn(u32)>;
type PositionHandler = Box<dyn Fn(f64, f64)>;

pub(super) fn seek_bar_size(orientation: gtk::Orientation) -> (i32, i32, i32, i32) {
    match orientation {
        gtk::Orientation::Vertical => (FLAT_HEIGHT, HEIGHT, -1, -1),
        _ => (MIN_WIDTH, MIN_WIDTH, -1, -1),
    }
}

fn bar_peak(peaks: &[f32], index: usize, bars: usize) -> f32 {
    if peaks.is_empty() || bars == 0 {
        return 0.0;
    }
    let from = index * peaks.len() / bars;
    let to = ((index + 1) * peaks.len() / bars).min(peaks.len());
    if to <= from {
        let middle = (2 * index + 1) * peaks.len() / (2 * bars);
        return peaks[middle.min(peaks.len() - 1)];
    }
    percentile(&mut peaks[from..to].to_vec(), BAR_PERCENTILE)
}

fn percentile(values: &mut [f32], share: f32) -> f32 {
    let rank = ((values.len() - 1) as f32 * share).round() as usize;
    *values.select_nth_unstable_by(rank, f32::total_cmp).1
}

fn bar_heights(peaks: &[f32], bars: usize) -> Vec<f32> {
    let decibels: Vec<Option<f32>> = (0..bars)
        .map(|index| {
            let peak = bar_peak(peaks, index, bars);
            (peak > 0.0).then(|| 20.0 * peak.log10())
        })
        .collect();
    let mut heard: Vec<f32> = decibels.iter().flatten().copied().collect();
    if heard.is_empty() {
        return vec![0.0; bars];
    }
    let loudest = heard.iter().copied().fold(f32::NEG_INFINITY, f32::max);
    let typical = percentile(&mut heard, 0.5);
    let quiet = percentile(&mut heard, QUIET_PERCENTILE);
    let rise = (loudest - typical).max(MIN_RISE_DB);
    let fall = (typical - quiet).max(MIN_FALL_DB);
    decibels
        .iter()
        .map(|level| match level {
            None => 0.0,
            Some(level) if *level >= typical => {
                TYPICAL_HEIGHT + (1.0 - TYPICAL_HEIGHT) * (level - typical) / rise
            }
            Some(level) => TYPICAL_HEIGHT * (1.0 - (typical - level) / fall),
        })
        .map(|height| height.clamp(0.0, 1.0))
        .collect()
}

fn bar_extent(peak: f32, growth: f32, height: f32, scale: f32) -> (f32, f32) {
    let bar_height = (peak * growth * height).max(BAR_WIDTH as f32);
    let top = ((height - bar_height) / 2.0 * scale).floor() / scale;
    let bottom = ((height + bar_height) / 2.0 * scale).ceil() / scale;
    (top, bottom - top)
}

fn bar_opacity(fraction: f64, position: f64, hover: Option<f64>, high_contrast: bool) -> f32 {
    let hover = hover.unwrap_or(position);
    if fraction <= position.min(hover) {
        1.0
    } else if fraction <= position.max(hover) {
        if high_contrast {
            HIGH_CONTRAST_HOVERED_OPACITY
        } else {
            HOVERED_OPACITY
        }
    } else if high_contrast {
        HIGH_CONTRAST_UPCOMING_OPACITY
    } else {
        UPCOMING_OPACITY
    }
}

fn bar_x(index: usize, width: i32, rtl: bool) -> i32 {
    let start = index as i32 * (BAR_WIDTH + BAR_SPACING);
    if rtl {
        width - start - BAR_WIDTH
    } else {
        start
    }
}

fn fraction_at(x: f64, width: i32, rtl: bool) -> f64 {
    let fraction = (x / f64::from(width.max(1))).clamp(0.0, 1.0);
    if rtl {
        1.0 - fraction
    } else {
        fraction
    }
}

fn key_step(key: gdk::Key, rtl: bool) -> Option<f64> {
    let forward = match key {
        gdk::Key::Right | gdk::Key::KP_Right => true,
        gdk::Key::Left | gdk::Key::KP_Left => false,
        _ => return None,
    };
    Some(if forward != rtl {
        KEY_STEP_MS
    } else {
        -KEY_STEP_MS
    })
}

mod imp {
    use super::*;

    #[derive(Default)]
    pub struct WaveformSeekBar {
        pub peaks: RefCell<Vec<f32>>,
        pub heights: RefCell<Vec<f32>>,
        pub duration_ms: Cell<f64>,
        pub position_ms: Cell<f64>,
        /// Where the pointer is, as a share of the track.
        pub hover: Cell<Option<f64>>,
        /// How far new peaks have grown, from 0 to 1.
        pub growth: Cell<f64>,
        pub growing: RefCell<Option<libadwaita::TimedAnimation>>,
        pub on_seek: RefCell<Option<SeekHandler>>,
        pub on_position: RefCell<Option<PositionHandler>>,
        /// A seek from the keyboard waiting for the keys to rest.
        pub key_seek: RefCell<Option<glib::SourceId>>,
        /// Redraws when high contrast is turned on or off.
        pub contrast_handler: RefCell<Option<glib::SignalHandlerId>>,
    }

    #[glib::object_subclass]
    impl ObjectSubclass for WaveformSeekBar {
        const NAME: &'static str = "WaveformSeekBar";
        type Type = super::WaveformSeekBar;
        type ParentType = gtk::Widget;

        fn class_init(klass: &mut Self::Class) {
            klass.set_css_name("waveformview");
            klass.set_accessible_role(gtk::AccessibleRole::Slider);
        }
    }

    impl ObjectImpl for WaveformSeekBar {
        fn constructed(&self) {
            self.parent_constructed();
            let widget = self.obj();
            self.growth.set(1.0);
            widget.set_focusable(true);
            widget.update_property(&[gtk::accessible::Property::Label(&labels::seek_bar_label())]);
            widget.update_value();
            widget.set_loading(true);

            let motion = gtk::EventControllerMotion::new();
            let hovered = widget.downgrade();
            motion.connect_motion(move |_, x, _| {
                if let Some(widget) = hovered.upgrade() {
                    widget.set_hover(Some(widget.fraction_at(x)));
                }
            });
            let left = widget.downgrade();
            motion.connect_leave(move |_| {
                if let Some(widget) = left.upgrade() {
                    widget.set_hover(None);
                }
            });
            widget.add_controller(motion);

            let click = gtk::GestureClick::new();
            let pressed = widget.downgrade();
            click.connect_pressed(move |_, _, _, _| {
                if let Some(widget) = pressed.upgrade() {
                    // For the arrow keys to go on from there
                    widget.grab_focus();
                }
            });
            let clicked = widget.downgrade();
            click.connect_released(move |_, _, x, _| {
                if let Some(widget) = clicked.upgrade() {
                    widget.seek_to(widget.fraction_at(x));
                }
            });
            widget.add_controller(click);

            let keys = gtk::EventControllerKey::new();
            let keyed = widget.downgrade();
            keys.connect_key_pressed(move |_, key, _, _| {
                let Some(widget) = keyed.upgrade() else {
                    return glib::Propagation::Proceed;
                };
                match key_step(key, widget.is_rtl()) {
                    Some(step) => {
                        widget.step(step);
                        glib::Propagation::Stop
                    }
                    None => glib::Propagation::Proceed,
                }
            });
            widget.add_controller(keys);

            let style = libadwaita::StyleManager::default();
            let contrasted = widget.downgrade();
            let handler = style.connect_high_contrast_notify(move |_| {
                if let Some(widget) = contrasted.upgrade() {
                    widget.queue_draw();
                }
            });
            self.contrast_handler.replace(Some(handler));
        }

        fn dispose(&self) {
            if let Some(seek) = self.key_seek.take() {
                seek.remove();
            }
            if let Some(handler) = self.contrast_handler.take() {
                libadwaita::StyleManager::default().disconnect(handler);
            }
        }
    }

    impl WidgetImpl for WaveformSeekBar {
        fn direction_changed(&self, previous: gtk::TextDirection) {
            self.parent_direction_changed(previous);
            self.obj().queue_draw();
        }

        fn measure(&self, orientation: gtk::Orientation, _for_size: i32) -> (i32, i32, i32, i32) {
            seek_bar_size(orientation)
        }

        fn snapshot(&self, snapshot: &gtk::Snapshot) {
            let widget = self.obj();
            let (width, height) = (widget.width(), widget.height());
            let peaks = self.peaks.borrow();
            let duration = self.duration_ms.get();
            if width <= 0 || height <= 0 || duration <= 0.0 {
                return;
            }
            let position = self.position_ms.get() / duration;
            let hover = self.hover.get();
            let growth = self.growth.get() as f32;
            let color = widget.color();
            let rtl = widget.is_rtl();
            let high_contrast = libadwaita::StyleManager::default().is_high_contrast();
            let bars = (width / (BAR_WIDTH + BAR_SPACING)) as usize;
            let scale = widget.scale_factor() as f32;
            let mut heights = self.heights.borrow_mut();
            if heights.len() != bars {
                *heights = bar_heights(&peaks, bars);
            }
            for (index, bar) in heights.iter().enumerate() {
                let fraction = (index as f64 + 0.5) / bars as f64;
                let opacity = bar_opacity(fraction, position, hover, high_contrast);
                let (top, bar_height) = bar_extent(*bar, growth, height as f32, scale);
                snapshot.append_color(
                    &gdk::RGBA::new(
                        color.red(),
                        color.green(),
                        color.blue(),
                        color.alpha() * opacity,
                    ),
                    &graphene::Rect::new(
                        bar_x(index, width, rtl) as f32,
                        top,
                        BAR_WIDTH as f32,
                        bar_height,
                    ),
                );
            }
        }
    }
}

glib::wrapper! {
    pub struct WaveformSeekBar(ObjectSubclass<imp::WaveformSeekBar>)
        @extends gtk::Widget,
        @implements gtk::Accessible, gtk::Buildable, gtk::ConstraintTarget;
}

impl WaveformSeekBar {
    pub fn set_track(&self, duration_ms: f64) {
        let imp = self.imp();
        if let Some(growing) = imp.growing.take() {
            libadwaita::prelude::AnimationExt::pause(&growing);
        }
        if let Some(seek) = imp.key_seek.take() {
            seek.remove();
        }
        imp.peaks.replace(Vec::new());
        imp.heights.borrow_mut().clear();
        imp.growth.set(1.0);
        imp.duration_ms.set(duration_ms);
        imp.position_ms.set(0.0);
        self.set_loading(false);
        self.position_changed();
        self.queue_draw();
    }

    pub fn set_peaks(&self, peaks: Vec<f32>) {
        self.imp().heights.borrow_mut().clear();
        self.imp().peaks.replace(peaks);
        self.grow();
        self.queue_draw();
    }

    pub fn clear(&self) {
        let imp = self.imp();
        imp.peaks.replace(Vec::new());
        imp.heights.borrow_mut().clear();
        imp.duration_ms.set(0.0);
        self.set_loading(true);
        self.queue_draw();
    }

    fn set_loading(&self, loading: bool) {
        if loading {
            self.add_css_class(SKELETON);
        } else {
            self.remove_css_class(SKELETON);
        }
        self.set_can_target(!loading);
        self.set_focusable(!loading);
    }

    pub fn set_position_ms(&self, position: f64) {
        if self.imp().key_seek.borrow().is_none() {
            self.show_position(position);
        }
    }

    fn show_position(&self, position: f64) {
        let imp = self.imp();
        imp.position_ms
            .set(position.clamp(0.0, imp.duration_ms.get().max(0.0)));
        self.position_changed();
        self.queue_draw();
    }

    pub fn connect_position_changed<F: Fn(f64, f64) + 'static>(&self, f: F) {
        self.imp().on_position.replace(Some(Box::new(f)));
        self.position_changed();
    }

    fn position_changed(&self) {
        let imp = self.imp();
        if let Some(changed) = &*imp.on_position.borrow() {
            changed(imp.position_ms.get(), imp.duration_ms.get());
        }
        self.update_value();
    }

    fn update_value(&self) {
        let imp = self.imp();
        let (position, duration) = (imp.position_ms.get(), imp.duration_ms.get());
        self.update_property(&[
            gtk::accessible::Property::ValueMin(0.0),
            gtk::accessible::Property::ValueMax(duration.max(0.0) / 1000.0),
            gtk::accessible::Property::ValueNow(position / 1000.0),
            gtk::accessible::Property::ValueText(&labels::position_of_duration_label(
                &format_duration(position),
                &format_duration(duration),
            )),
        ]);
    }

    fn is_rtl(&self) -> bool {
        self.direction() == gtk::TextDirection::Rtl
    }

    fn fraction_at(&self, x: f64) -> f64 {
        fraction_at(x, self.width(), self.is_rtl())
    }

    pub fn connect_seek<F: Fn(u32) + 'static>(&self, f: F) {
        self.imp().on_seek.replace(Some(Box::new(f)));
    }

    fn set_hover(&self, hover: Option<f64>) {
        self.imp().hover.set(hover);
        self.queue_draw();
    }

    fn seek_to(&self, fraction: f64) {
        let imp = self.imp();
        if let Some(pending) = imp.key_seek.take() {
            pending.remove();
        }
        self.show_position(fraction.clamp(0.0, 1.0) * imp.duration_ms.get());
        self.seek();
    }

    fn step(&self, step_ms: f64) {
        let imp = self.imp();
        if imp.duration_ms.get() <= 0.0 {
            return;
        }
        self.show_position(imp.position_ms.get() + step_ms);
        if let Some(pending) = imp.key_seek.take() {
            pending.remove();
        }
        let widget = self.downgrade();
        let pending = glib::timeout_add_local_once(KEY_SEEK_DELAY, move || {
            if let Some(widget) = widget.upgrade() {
                widget.imp().key_seek.take();
                widget.seek();
            }
        });
        imp.key_seek.replace(Some(pending));
    }

    fn seek(&self) {
        let imp = self.imp();
        if let Some(seek) = &*imp.on_seek.borrow() {
            seek(imp.position_ms.get() as u32);
        }
    }

    fn grow(&self) {
        let imp = self.imp();
        if let Some(growing) = imp.growing.take() {
            libadwaita::prelude::AnimationExt::pause(&growing);
        }
        let widget = self.downgrade();
        let target = libadwaita::CallbackAnimationTarget::new(move |growth| {
            if let Some(widget) = widget.upgrade() {
                widget.imp().growth.set(growth);
                widget.queue_draw();
            }
        });
        let growing = libadwaita::TimedAnimation::new(self, 0.0, 1.0, GROW_MS, target);
        growing.set_easing(libadwaita::Easing::EaseOutCubic);
        libadwaita::prelude::AnimationExt::play(&growing);
        imp.growing.replace(Some(growing));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bars_show_the_upper_quarter_of_the_peaks_they_cover() {
        let peaks = [0.2, 0.9, 0.6, 0.4];
        assert_eq!(bar_peak(&peaks, 0, 2), 0.9);
        assert_eq!(bar_peak(&peaks, 1, 2), 0.6);
        assert_eq!(bar_peak(&peaks, 0, 1), 0.6);
        let mut spiked = [0.5; 10];
        spiked[3] = 1.0;
        assert_eq!(bar_peak(&spiked, 0, 1), 0.5);
        assert_eq!(bar_peak(&peaks, 0, 8), 0.2);
        assert_eq!(bar_peak(&peaks, 7, 8), 0.4);
    }

    #[test]
    fn bars_are_flat_without_peaks() {
        assert_eq!(bar_peak(&[], 3, 10), 0.0);
    }

    #[test]
    fn bars_grow_out_from_the_middle() {
        assert_eq!(bar_extent(0.5, 1.0, 100.0, 1.0), (25.0, 50.0));
        assert_eq!(bar_extent(1.0, 1.0, 100.0, 1.0), (0.0, 100.0));
        assert_eq!(bar_extent(1.0, 0.5, 100.0, 1.0), (25.0, 50.0));
        assert_eq!(bar_extent(0.0, 1.0, 100.0, 1.0), (49.0, 2.0));
    }

    #[test]
    fn played_bars_show_fully_and_upcoming_ones_dimmed() {
        assert_eq!(bar_opacity(0.2, 0.5, None, false), 1.0);
        assert_eq!(bar_opacity(0.8, 0.5, None, false), UPCOMING_OPACITY);
        assert_eq!(bar_opacity(0.6, 0.5, Some(0.7), false), HOVERED_OPACITY);
        assert_eq!(bar_opacity(0.8, 0.5, Some(0.7), false), UPCOMING_OPACITY);
        assert_eq!(bar_opacity(0.4, 0.5, Some(0.3), false), HOVERED_OPACITY);
        assert_eq!(bar_opacity(0.2, 0.5, Some(0.3), false), 1.0);
    }

    #[test]
    fn dimmed_bars_show_more_with_high_contrast() {
        assert_eq!(bar_opacity(0.2, 0.5, None, true), 1.0);
        assert_eq!(
            bar_opacity(0.8, 0.5, None, true),
            HIGH_CONTRAST_UPCOMING_OPACITY
        );
        assert_eq!(
            bar_opacity(0.6, 0.5, Some(0.7), true),
            HIGH_CONTRAST_HOVERED_OPACITY
        );
    }

    #[test]
    fn right_to_left_the_track_starts_at_the_right() {
        assert_eq!(bar_x(0, 300, false), 0);
        assert_eq!(bar_x(1, 300, false), 4);
        assert_eq!(bar_x(0, 300, true), 298);
        assert_eq!(bar_x(1, 300, true), 294);
        assert_eq!(fraction_at(75.0, 300, false), 0.25);
        assert_eq!(fraction_at(75.0, 300, true), 0.75);
        assert_eq!(fraction_at(-10.0, 300, false), 0.0);
        assert_eq!(fraction_at(400.0, 300, true), 0.0);
    }

    #[test]
    fn arrow_keys_move_the_way_the_waveform_runs() {
        assert_eq!(key_step(gdk::Key::Right, false), Some(KEY_STEP_MS));
        assert_eq!(key_step(gdk::Key::KP_Left, false), Some(-KEY_STEP_MS));
        assert_eq!(key_step(gdk::Key::Right, true), Some(-KEY_STEP_MS));
        assert_eq!(key_step(gdk::Key::Left, true), Some(KEY_STEP_MS));
        assert_eq!(key_step(gdk::Key::Up, false), None);
    }
}
