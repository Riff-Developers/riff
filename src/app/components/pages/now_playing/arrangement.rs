use gtk::prelude::*;
use gtk::subclass::prelude::*;
use gtk::{gdk, glib, graphene};
use std::cell::{Cell, RefCell};
use std::time::Duration;

use crate::app::components::utils::window_middle;
use crate::app::components::{FLAT_SEEK_BAR_HEIGHT, SEEK_BAR_HEIGHT, SEEK_BAR_MIN_WIDTH};

const SPACING: i32 = 32;
const TABS_SPACING: i32 = 24;
const CONTROLS_SPACING: i32 = 24;
const COLUMN_SPACING: i32 = 64;
const INSET: i32 = 16;
const SMALL_SPACING: i32 = 16;
const MIN_TWO_COLUMNS_SP: f64 = 712.0;
const MIN_WIDTH: i32 = 312;
const MIN_ARTWORK: i32 = 96;
const MAX_ARTWORK: i32 = 800;
const MAX_SEEK_PERCENT: i32 = 120;
const MAX_DETAILS_WIDTH: i32 = MAX_ARTWORK * MAX_SEEK_PERCENT / 100;

const FLAT_SEEK_BAR_PAGE: i32 = 560;
const FULL_SEEK_BAR_PAGE: i32 = 800;

const NO_TEXT_WINDOW: i32 = 590;

type LayoutHandler = Box<dyn Fn()>;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum WindowHeight {
    #[default]
    Tall,
    WithoutTabs,
    WithoutTabsOrText,
}

impl WindowHeight {
    fn of(height: i32, tabs_fit: bool) -> Self {
        if height < NO_TEXT_WINDOW {
            Self::WithoutTabsOrText
        } else if !tabs_fit {
            Self::WithoutTabs
        } else {
            Self::Tall
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Shown {
    #[default]
    Both,
    Track,
    SmallTrack,
    Details,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Place {
    x: i32,
    y: i32,
    width: i32,
    height: i32,
}

#[derive(Debug, Default, PartialEq)]
struct Places {
    art: Place,
    seek: Place,
    labels: Place,
    controls: Place,
    tabs: Place,
    details: Place,
}

fn shown_for(details: bool, narrow: bool, details_picked: bool, short: bool) -> Shown {
    if details && !narrow {
        Shown::Both
    } else if details && details_picked {
        Shown::Details
    } else if short {
        Shown::SmallTrack
    } else {
        Shown::Track
    }
}

fn column_width(width: i32, side: i32) -> i32 {
    ((width - 2 * side - COLUMN_SPACING) / 2).max(0)
}

fn unit_top(unit: i32, end: i32, center: i32) -> i32 {
    (center - unit / 2).clamp(0, (end - unit).max(0))
}

fn margin(shown: Shown) -> i32 {
    match shown {
        Shown::Both | Shown::SmallTrack => 0,
        Shown::Track | Shown::Details => INSET,
    }
}

fn track_width(shown: Shown, width: i32) -> i32 {
    if shown == Shown::Both {
        return column_width(width, 0);
    }
    (width - 2 * margin(shown)).max(0)
}

fn tabs_fit(height: i32) -> bool {
    height > FLAT_SEEK_BAR_PAGE
}

fn reserved_for_tabs(height: i32, tabs_height: i32) -> i32 {
    if tabs_fit(height) {
        tabs_height + TABS_SPACING
    } else {
        0
    }
}

fn unit_room(height: i32, center: i32, above: i32, under: i32) -> i32 {
    2 * (center - above).min(height - center - under) - SPACING
}

fn least_seek_height(height: i32) -> i32 {
    let range = FULL_SEEK_BAR_PAGE - FLAT_SEEK_BAR_PAGE;
    let page = (height - FLAT_SEEK_BAR_PAGE).clamp(0, range);
    FLAT_SEEK_BAR_HEIGHT + (SEEK_BAR_HEIGHT - FLAT_SEEK_BAR_HEIGHT) * page / range
}

fn seek_width(room: i32, art: i32, labels: i32) -> i32 {
    room.min((art * MAX_SEEK_PERCENT / 100).max(labels))
}

fn artwork_size(widest: i32, room: i32) -> i32 {
    widest.min(room).max(MIN_ARTWORK.min(widest))
}

fn grow(from: i32, to: i32, growth: f64) -> i32 {
    from + (f64::from(to - from) * growth.clamp(0.0, 1.0)).round() as i32
}

fn side_margin(height: i32, tabs_height: i32, (captions, tail): (i32, i32), center: i32) -> i32 {
    let above = reserved_for_tabs(height, tabs_height);
    let tallest = MAX_ARTWORK + SEEK_BAR_HEIGHT + captions;
    let room = unit_room(height, center, above, tail).min(tallest);
    (height - tail - center - (room + SPACING + 1) / 2).max(0)
}

fn one_column(
    (width, height): (i32, i32),
    min_two_columns: i32,
    tabs_height: i32,
    text: (i32, i32),
    center: i32,
) -> bool {
    let (captions, tail) = text;
    let above = reserved_for_tabs(height, tabs_height);
    let room = unit_room(height, center, above, tail) - captions;
    let size = artwork_size(MAX_ARTWORK, room - least_seek_height(height));
    let side = side_margin(height, tabs_height, text, center);
    width - 2 * side < min_two_columns || column_width(width, side) < size
}

fn stays_one_column(is_one: bool, fits_one: bool, widened: bool) -> bool {
    fits_one || (is_one && !widened)
}

fn centered((width, height): (i32, i32), x: i32, room: i32, y: i32) -> Place {
    Place {
        x: x + (room - width) / 2,
        y,
        width,
        height,
    }
}

fn widened(place: Place, min_width: i32) -> Place {
    centered(
        (place.width.max(min_width), place.height),
        place.x,
        place.width,
        place.y,
    )
}

fn details_places(
    (width, height): (i32, i32),
    tabs: (i32, i32),
    center: i32,
    growth: f64,
) -> Places {
    let above_page = (height - 2 * center).max(0);
    let margin = above_page.max(INSET);
    let tabs_y = margin - above_page;
    let top = tabs_y + grow(reserved_for_tabs(height, tabs.1), 0, growth);
    let details_width = track_width(Shown::Details, width).min(MAX_DETAILS_WIDTH);
    Places {
        tabs: centered(tabs, 0, width, tabs_y),
        details: centered(
            (details_width, (height - top - margin).max(0)),
            0,
            width,
            top,
        ),
        ..Places::default()
    }
}

fn small_places((width, height): (i32, i32), tail: i32, growth: f64) -> Places {
    let room = height - SMALL_SPACING - FLAT_SEEK_BAR_HEIGHT - tail;
    let size = artwork_size(width, room);
    let y = (room - size).max(0) / 2;
    let seek_y = y + size + SMALL_SPACING;
    let controls = (width, tail - SMALL_SPACING);
    let controls_y = seek_y + FLAT_SEEK_BAR_HEIGHT + SMALL_SPACING;
    Places {
        art: centered((size, size), 0, width, y),
        seek: Place {
            x: 0,
            y: seek_y,
            width,
            height: FLAT_SEEK_BAR_HEIGHT + grow(0, tail, growth),
        },
        controls: centered(controls, 0, width, controls_y),
        ..Places::default()
    }
}

fn places(
    shown: Shown,
    (width, height): (i32, i32),
    tabs: (i32, i32),
    text: (i32, i32),
    center: i32,
    growth: f64,
) -> Places {
    if shown == Shown::Details {
        return details_places((width, height), tabs, center, growth);
    }
    if shown == Shown::SmallTrack {
        return small_places((width, height), text.1, growth);
    }
    let margin = margin(shown);
    let (track, x) = if shown == Shown::Both {
        let side = side_margin(height, tabs.1, text, center);
        (column_width(width, side), side)
    } else {
        (track_width(shown, width), margin)
    };
    let (captions, tail) = text;
    let above = reserved_for_tabs(height, tabs.1);
    let room = |under| unit_room(height, center, above, under) - captions;
    let least = least_seek_height(height);
    let size = artwork_size(track.min(MAX_ARTWORK), room(tail + margin) - least);
    let unit = |under, least| {
        let seek = (room(under) - size).clamp(least, SEEK_BAR_HEIGHT);
        let y = unit_top(size + SPACING + seek + captions, height - under, center);
        (y, seek)
    };
    let (rest_y, shrunk) = unit(tail + margin, least);
    let (full_y, full) = unit(margin, shrunk);
    let rest_end = rest_y + size + SPACING + shrunk + captions;

    let art = centered((size, size), x, track, grow(rest_y, full_y, growth));
    let tabs = centered(tabs, x, track, rest_y - tabs.1 - TABS_SPACING);
    let details = if shown == Shown::Both {
        let column_x = (width + COLUMN_SPACING) / 2;
        let column = width - column_x - x;
        let y = if tabs_fit(height) { tabs.y } else { rest_y };
        centered(
            (column.min(MAX_DETAILS_WIDTH), rest_end + tail - y),
            column_x,
            column,
            y,
        )
    } else {
        Place::default()
    };
    let seek = Place {
        x,
        y: art.y + size + SPACING,
        width: track,
        height: grow(shrunk, full, growth),
    };
    Places {
        art,
        seek,
        labels: Place {
            x,
            y: seek.y + seek.height + SPACING,
            width: track,
            height: (captions - SPACING).max(0),
        },
        controls: Place {
            x,
            y: rest_end + CONTROLS_SPACING,
            width: track,
            height: tail - CONTROLS_SPACING,
        },
        tabs,
        details,
    }
}

mod imp {
    use super::*;

    #[derive(Default)]
    pub struct Arrangement {
        pub details: Cell<bool>,
        pub details_picked: Cell<bool>,
        pub one_column: Cell<bool>,
        pub last_width: Cell<i32>,
        pub window_height: Cell<WindowHeight>,
        pub seek: Cell<Option<Place>>,
        pub growth: Cell<f64>,
        pub slide: Cell<f64>,
        pub layout_handlers: RefCell<Vec<LayoutHandler>>,
    }

    #[glib::object_subclass]
    impl ObjectSubclass for Arrangement {
        const NAME: &'static str = "NowPlayingArrangement";
        type Type = super::Arrangement;
        type ParentType = gtk::Widget;
    }

    impl ObjectImpl for Arrangement {
        fn constructed(&self) {
            self.parent_constructed();
            self.one_column.set(true);
        }

        fn dispose(&self) {
            while let Some(child) = self.obj().first_child() {
                child.unparent();
            }
        }
    }

    impl WidgetImpl for Arrangement {
        fn request_mode(&self) -> gtk::SizeRequestMode {
            gtk::SizeRequestMode::HeightForWidth
        }

        fn measure(&self, orientation: gtk::Orientation, for_size: i32) -> (i32, i32, i32, i32) {
            let widget = self.obj();
            let Some([_, _, _, tabs, details]) = widget.parts() else {
                return (0, 0, -1, -1);
            };
            let shown = widget.shown();
            if orientation == gtk::Orientation::Horizontal {
                let tabs_min = tabs.measure(orientation, -1).0;
                let min = if shown == Shown::Details {
                    (details.measure(orientation, -1).0 + 2 * INSET).max(tabs_min)
                } else {
                    let text_min = widget.text_min_width();
                    text_min.max(tabs_min).clamp(MIN_ARTWORK, MIN_WIDTH)
                };
                return (min, min, -1, -1);
            }
            let tabs_height = tabs.measure(orientation, -1).1;
            let details_min = details.measure(orientation, -1).0;
            let text_width = if for_size < 0 {
                -1
            } else {
                track_width(shown, for_size)
            };
            let (captions, tail) = widget.text_heights(shown, text_width);
            let track_min = MIN_ARTWORK + SPACING + FLAT_SEEK_BAR_HEIGHT + captions + tail;
            let content_min = match shown {
                Shown::Details => details_min,
                Shown::Track | Shown::SmallTrack => track_min,
                Shown::Both => track_min.max(details_min),
            };
            let min = tabs_height + TABS_SPACING + content_min + margin(shown);
            (min, min, -1, -1)
        }

        fn size_allocate(&self, width: i32, height: i32, baseline: i32) {
            let widget = self.obj();
            let Some([art, labels, controls, tabs, details]) = widget.parts() else {
                return;
            };
            let (horizontal, vertical) = (gtk::Orientation::Horizontal, gtk::Orientation::Vertical);
            let tabs_size = (tabs.measure(horizontal, -1).1, tabs.measure(vertical, -1).1);
            let center = window_middle(&*widget).unwrap_or(height / 2);
            let before = widget.layout();
            widget.check_window_height(height);
            let column_text = widget.column_text_heights((width, height), tabs_size.1, center);
            widget.check_one_column((width, height), tabs_size.1, column_text, center);
            let changed = widget.layout() != before;

            let shown = widget.shown();
            let text = if shown == Shown::Both {
                column_text
            } else {
                widget.text_heights(shown, track_width(shown, width))
            };
            let places = places(
                shown,
                (width, height),
                tabs_size,
                text,
                center,
                self.growth.get(),
            );
            let track_shown = shown != Shown::Details;
            let labels_shown = track_shown && !widget.without_text();
            let text_min = widget.text_min_width();
            let labels_width = if labels_shown {
                labels.measure(horizontal, -1).1
            } else {
                0
            };
            let room = places.seek.width.max(text_min);
            let seek = centered(
                (
                    seek_width(room, places.art.width, labels_width),
                    places.seek.height,
                ),
                places.seek.x,
                places.seek.width,
                places.seek.y,
            );
            self.seek.set(track_shown.then_some(seek));

            let slide = self.slide.get() as f32;
            let tabs_shown = widget.tabs_shown();
            let details_shown = matches!(shown, Shown::Both | Shown::Details);
            for (part, place, slide, visible) in [
                (art, places.art, slide, track_shown),
                (
                    labels,
                    widened(places.labels, text_min),
                    slide,
                    labels_shown,
                ),
                (controls, places.controls, slide, track_shown),
                (tabs, places.tabs, 0.0, tabs_shown),
                (details, places.details, slide, details_shown),
            ] {
                part.set_child_visible(visible);
                if visible {
                    let place = widened(place, part.measure(horizontal, -1).0);
                    let min_height = part.measure(vertical, place.width).0;
                    let at = gtk::gsk::Transform::new().translate(&graphene::Point::new(
                        place.x as f32 + slide,
                        place.y as f32,
                    ));
                    part.allocate(
                        place.width,
                        place.height.max(min_height),
                        baseline,
                        Some(at),
                    );
                }
            }
            if changed {
                widget.notify_layout_later();
            }
        }
    }
}

glib::wrapper! {
    pub struct Arrangement(ObjectSubclass<imp::Arrangement>)
        @extends gtk::Widget,
        @implements gtk::Accessible, gtk::Buildable, gtk::ConstraintTarget;
}

impl Arrangement {
    pub fn shown(&self) -> Shown {
        let imp = self.imp();
        shown_for(
            imp.details.get(),
            imp.one_column.get(),
            imp.details_picked.get(),
            self.without_text(),
        )
    }

    pub fn one_column(&self) -> bool {
        self.imp().one_column.get()
    }

    pub fn tabs_shown(&self) -> bool {
        self.imp().window_height.get() == WindowHeight::Tall
    }

    pub fn without_text(&self) -> bool {
        self.imp().window_height.get() == WindowHeight::WithoutTabsOrText
    }

    pub fn pick(&self, details: bool) {
        self.imp().details.set(details);
        self.imp().details_picked.set(details);
        self.queue_resize();
        self.notify_layout();
    }

    pub fn connect_layout_changed<F: Fn() + 'static>(&self, f: F) {
        self.imp().layout_handlers.borrow_mut().push(Box::new(f));
    }

    fn notify_layout(&self) {
        for handler in self.imp().layout_handlers.borrow().iter() {
            handler();
        }
    }

    pub fn seek_bounds(&self, target: &impl IsA<gtk::Widget>) -> Option<gdk::Rectangle> {
        let seek = self.imp().seek.get()?;
        let x = seek.x as f32 + self.imp().slide.get() as f32;
        let at = self.compute_point(target, &graphene::Point::new(x, seek.y as f32))?;
        Some(gdk::Rectangle::new(
            at.x() as i32,
            at.y() as i32,
            seek.width,
            seek.height,
        ))
    }

    pub fn growth(&self) -> f64 {
        self.imp().growth.get()
    }

    pub fn set_growth(&self, growth: f64) {
        if self.imp().growth.replace(growth) != growth {
            self.queue_allocate();
        }
    }

    pub fn set_slide(&self, slide: f64) {
        if self.imp().slide.replace(slide) != slide {
            self.queue_allocate();
        }
    }

    fn check_one_column(&self, size: (i32, i32), tabs_height: i32, text: (i32, i32), center: i32) {
        let min_two_columns = libadwaita::LengthUnit::Sp
            .to_px(MIN_TWO_COLUMNS_SP, gtk::Settings::default().as_ref())
            as i32;
        let fits_one = one_column(size, min_two_columns, tabs_height, text, center);
        let imp = self.imp();
        let widened = size.0 > imp.last_width.replace(size.0);
        let one = stays_one_column(imp.one_column.get(), fits_one, widened);
        if imp.one_column.replace(one) != one {
            imp.details_picked.set(false);
        }
    }

    fn check_window_height(&self, height: i32) {
        if let Some(window) = self.root() {
            let height = WindowHeight::of(window.height(), tabs_fit(height));
            self.imp().window_height.set(height);
        }
    }

    fn layout(&self) -> (Shown, bool, WindowHeight) {
        let imp = self.imp();
        (self.shown(), imp.one_column.get(), imp.window_height.get())
    }

    fn notify_layout_later(&self) {
        let arrangement = self.downgrade();
        glib::timeout_add_local_once(Duration::ZERO, move || {
            if let Some(arrangement) = arrangement.upgrade() {
                arrangement.queue_resize();
                arrangement.notify_layout();
            }
        });
    }

    fn text_min_width(&self) -> i32 {
        let Some([_, labels, controls, _, _]) = self.parts() else {
            return 0;
        };
        let min_width = |part: &gtk::Widget| part.measure(gtk::Orientation::Horizontal, -1).0;
        let labels = if self.without_text() {
            0
        } else {
            min_width(&labels)
        };
        labels.max(min_width(&controls)).max(SEEK_BAR_MIN_WIDTH)
    }

    fn text_heights(&self, shown: Shown, width: i32) -> (i32, i32) {
        let Some([_, labels, controls, _, _]) = self.parts() else {
            return (0, 0);
        };
        let controls = controls.measure(gtk::Orientation::Vertical, -1).1;
        if shown == Shown::SmallTrack {
            return (0, SMALL_SPACING + controls);
        }
        let captions = if self.without_text() {
            SPACING - CONTROLS_SPACING
        } else {
            let width = if width < 0 {
                -1
            } else {
                width.max(self.text_min_width())
            };
            SPACING + labels.measure(gtk::Orientation::Vertical, width).1
        };
        (captions, CONTROLS_SPACING + controls)
    }

    fn column_text_heights(
        &self,
        (width, height): (i32, i32),
        tabs_height: i32,
        center: i32,
    ) -> (i32, i32) {
        let text = self.text_heights(Shown::Both, column_width(width, 0));
        let side = side_margin(height, tabs_height, text, center);
        self.text_heights(Shown::Both, column_width(width, side))
    }

    fn parts(&self) -> Option<[gtk::Widget; 5]> {
        let art = self.first_child()?;
        let labels = art.next_sibling()?;
        let controls = labels.next_sibling()?;
        let tabs = controls.next_sibling()?;
        let details = tabs.next_sibling()?;
        Some([art, labels, controls, tabs, details])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const TABS: (i32, i32) = (276, 34);
    const CAPTIONS: i32 = 37;
    const TAIL: i32 = 40;
    const TEXT: (i32, i32) = (CAPTIONS, TAIL);
    const WINDOWS: [(i32, i32); 7] = [
        (312, 652),
        (412, 812),
        (412, 472),
        (712, 852),
        (1452, 952),
        (952, 592),
        (1931, 1531),
    ];

    const ABOVE_PAGE: i32 = 23;

    fn window_center(height: i32) -> i32 {
        (height - ABOVE_PAGE) / 2
    }

    fn grown_places(shown: Shown, (width, height): (i32, i32), growth: f64) -> Places {
        let center = window_center(height);
        places(shown, (width, height), TABS, TEXT, center, growth)
    }

    fn page_places(shown: Shown, window: (i32, i32)) -> Places {
        grown_places(shown, window, 0.0)
    }

    fn unit_end(page: &Places) -> i32 {
        page.labels.y + page.labels.height
    }

    #[test]
    fn the_artwork_waveform_and_text_are_centered_on_the_window() {
        for shown in [Shown::Both, Shown::Track] {
            for (width, height) in WINDOWS {
                for growth in [0.0, 0.5, 1.0] {
                    let page = grown_places(shown, (width, height), growth);
                    let end = unit_end(&page);
                    assert!((page.art.y + end - 2 * window_center(height)).abs() <= 1);
                }
            }
        }
    }

    #[test]
    fn the_artwork_of_a_short_single_column_takes_all_the_room() {
        for height in [300, 400, 472] {
            let page = page_places(Shown::SmallTrack, (800, height));
            assert_eq!(page.art.y, 0);
            assert_eq!(
                page.art.width,
                height - SMALL_SPACING - FLAT_SEEK_BAR_HEIGHT - TAIL
            );
            assert_eq!(page.controls.y + page.controls.height, height);
        }
        assert_eq!(page_places(Shown::SmallTrack, (312, 540)).art.width, 312);
    }

    #[test]
    fn the_controls_always_stay_on_the_page() {
        for shown in [Shown::Both, Shown::Track, Shown::SmallTrack] {
            for window in WINDOWS {
                let page = page_places(shown, window);
                assert!(page.art.y >= 0);
                assert!(page.controls.y + page.controls.height <= window.1 - margin(shown));
            }
        }
    }

    #[test]
    fn the_controls_tabs_and_details_stay_put_while_the_waveform_grows() {
        for shown in [Shown::Both, Shown::Track] {
            for window in WINDOWS {
                let rest = page_places(shown, window);
                let faded = grown_places(shown, window, 1.0);
                assert_eq!(rest.controls, faded.controls);
                assert_eq!(rest.tabs, faded.tabs);
                assert_eq!(rest.details, faded.details);
            }
        }
    }

    #[test]
    fn the_tabs_have_room_above_the_unit_unless_the_page_is_short() {
        for shown in [Shown::Both, Shown::Track] {
            for window in WINDOWS {
                let page = page_places(shown, window);
                if tabs_fit(window.1) {
                    assert!(page.tabs.y >= 0);
                }
            }
        }
    }

    #[test]
    fn the_artwork_is_as_large_as_fits() {
        let least = least_seek_height(700) + CAPTIONS;
        let tabs = TABS.1 + TABS_SPACING;
        let page = page_places(Shown::Track, (412 + 2 * INSET, 900));
        assert_eq!(page.art.width, 412);
        let page = places(Shown::Track, (800, 700), TABS, TEXT, 330, 0.0);
        assert_eq!(page.art.width, 2 * (330 - tabs) - SPACING - least);
        let page = places(Shown::Track, (800, 700), TABS, TEXT, 400, 0.0);
        assert_eq!(
            page.art.width,
            2 * (700 - 400 - TAIL - INSET) - SPACING - least
        );
        let page = places(Shown::Track, (1400, 2000), TABS, TEXT, 1000, 0.0);
        assert_eq!(page.art.width, MAX_ARTWORK);
        let page = places(Shown::Track, (800, 100), TABS, TEXT, 50, 0.0);
        assert_eq!(page.art.width, MIN_ARTWORK);
    }

    #[test]
    fn two_columns_have_the_same_margin_on_the_sides_as_below_the_controls() {
        for window in [
            (800, 400),
            (1200, 592),
            (1800, 900),
            (2560, 1000),
            (2560, 1400),
        ] {
            let (width, height) = window;
            let center = window_center(height);
            assert!(!one_column(window, 712, TABS.1, TEXT, center));
            let page = page_places(Shown::Both, window);
            let below = height - page.controls.y - page.controls.height;
            assert_eq!(page.labels.x, below);
            let column_x = page.labels.x + page.labels.width + COLUMN_SPACING;
            let (before, after) = (
                page.details.x - column_x,
                width - below - page.details.x - page.details.width,
            );
            assert!((before - after).abs() <= 2);
            if page.details.width < MAX_DETAILS_WIDTH {
                assert_eq!(after, 0);
            }
        }
    }

    #[test]
    fn a_window_loses_the_tabs_when_they_do_not_fit_and_the_text_when_it_is_short() {
        assert_eq!(WindowHeight::of(NO_TEXT_WINDOW, true), WindowHeight::Tall);
        assert_eq!(
            WindowHeight::of(NO_TEXT_WINDOW, false),
            WindowHeight::WithoutTabs
        );
        assert_eq!(
            WindowHeight::of(NO_TEXT_WINDOW - 1, true),
            WindowHeight::WithoutTabsOrText
        );
    }

    fn art_size(window: (i32, i32)) -> i32 {
        let center = window_center(window.1);
        let one = one_column(window, 712, TABS.1, TEXT, center);
        let shown = if one { Shown::Track } else { Shown::Both };
        page_places(shown, window).art.width
    }

    #[test]
    fn the_artwork_keeps_its_size_going_to_one_column() {
        for height in [760, 860, 960, 1100] {
            let mut last = art_size((1800, height));
            for width in (800..1800).rev() {
                let size = art_size((width, height));
                assert!(
                    (last - size).abs() <= 1,
                    "{}x{}: from {} to {}",
                    width,
                    height,
                    last,
                    size
                );
                last = size;
            }
        }
    }

    #[test]
    fn the_second_column_only_comes_back_from_widening() {
        assert!(stays_one_column(true, false, false));
        assert!(!stays_one_column(true, false, true));
        assert!(!stays_one_column(false, false, false));
        assert!(stays_one_column(false, true, false));
        assert!(stays_one_column(false, true, true));
        assert!(stays_one_column(true, true, true));
    }

    #[test]
    fn details_alone_fill_the_page_below_the_tabs_inside_their_inset() {
        let page = places(Shown::Details, (412, 812), TABS, TEXT, 406, 0.0);
        assert_eq!(page.tabs.y, INSET);
        assert_eq!(page.details.y, INSET + TABS.1 + TABS_SPACING);
        assert_eq!(page.details.x, INSET);
        assert_eq!(page.details.width, 412 - 2 * INSET);
        assert_eq!(page.details.y + page.details.height, 812 - INSET);
    }

    #[test]
    fn a_narrow_window_only_shows_the_details_of_a_pressed_tab() {
        assert_eq!(shown_for(true, true, false, false), Shown::Track);
        assert_eq!(shown_for(true, true, false, true), Shown::SmallTrack);
        assert_eq!(shown_for(true, true, true, false), Shown::Details);
        assert_eq!(shown_for(true, false, false, false), Shown::Both);
        assert_eq!(shown_for(false, false, false, false), Shown::Track);
    }
}
