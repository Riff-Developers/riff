use gtk::prelude::*;
use gtk::subclass::prelude::*;
use gtk::{glib, graphene};
use std::cell::Cell;
use std::time::Duration;

const TABS_SPACING: i32 = 24;
const TEXT_SPACING: i32 = 16;
const COLUMN_SPACING: i32 = 32;
const MIN_TWO_COLUMNS_SP: f64 = 712.0;
const MIN_WIDTH: i32 = 312;
const MIN_ARTWORK: i32 = 96;
const MAX_TRACK_WIDTH: i32 = 800;

const FLAT_SEEK_BAR_PAGE: i32 = 560;
const FULL_SEEK_BAR_PAGE: i32 = 800;

const NO_TABS_WINDOW: i32 = 635;
const NO_TEXT_WINDOW: i32 = 590;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, glib::Enum)]
#[enum_type(name = "NowPlayingWindowHeight")]
pub enum WindowHeight {
    #[default]
    Tall,
    WithoutTabs,
    WithoutTabsOrText,
}

impl WindowHeight {
    fn of(height: i32) -> Self {
        if height < NO_TEXT_WINDOW {
            Self::WithoutTabsOrText
        } else if height < NO_TABS_WINDOW {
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
    Details,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Place {
    x: i32,
    y: i32,
    width: i32,
    height: i32,
}

#[derive(Debug, Default, PartialEq)]
struct Places {
    art: Place,
    text: Place,
    tabs: Place,
    details: Place,
}

fn one_column(
    (width, height): (i32, i32),
    min_two_columns: i32,
    tabs_height: i32,
    text_heights: (i32, i32),
) -> bool {
    let column = (width - COLUMN_SPACING) / 2;
    let others = block_without_artwork(least_text_height(height, text_heights), tabs_height);
    width < min_two_columns || column < (height - others).min(MAX_TRACK_WIDTH)
}

fn stays_one_column(is_one: bool, fits_one: bool, widened: bool) -> bool {
    fits_one || (is_one && !widened)
}

fn track_span(shown: Shown, width: i32) -> (i32, i32) {
    let room = match shown {
        Shown::Both => (width - COLUMN_SPACING) / 2,
        _ => width,
    };
    let track = room.min(MAX_TRACK_WIDTH);
    (track, (room - track) / 2)
}

fn tabs_room(tabs_height: i32) -> i32 {
    if tabs_height > 0 {
        tabs_height + TABS_SPACING
    } else {
        0
    }
}

fn block_without_artwork(text_height: i32, tabs_height: i32) -> i32 {
    tabs_room(tabs_height) + TEXT_SPACING + text_height
}

fn least_text_height(height: i32, (text_min, text_natural): (i32, i32)) -> i32 {
    let range = FULL_SEEK_BAR_PAGE - FLAT_SEEK_BAR_PAGE;
    let page = (height - FLAT_SEEK_BAR_PAGE).clamp(0, range);
    text_min + (text_natural - text_min) * page / range
}

fn places(
    shown: Shown,
    (width, height): (i32, i32),
    (tabs_width, tabs_height): (i32, i32),
    (text_min, text_natural): (i32, i32),
    center: i32,
) -> Places {
    let centered_tabs = |x: i32, room: i32, y: i32| Place {
        x: x + (room - tabs_width) / 2,
        y,
        width: tabs_width,
        height: tabs_height,
    };
    if shown == Shown::Details {
        let top = tabs_room(tabs_height);
        return Places {
            tabs: centered_tabs(0, width, 0),
            details: Place {
                x: 0,
                y: top,
                width,
                height: height - top,
            },
            ..Places::default()
        };
    }
    let (track, track_x) = track_span(shown, width);
    let least_text = least_text_height(height, (text_min, text_natural));
    let others = block_without_artwork(least_text, tabs_height);
    let size = track.min(height - others).max(MIN_ARTWORK.min(track));
    let text_height =
        (height - size - block_without_artwork(0, tabs_height)).clamp(least_text, text_natural);
    let block = block_without_artwork(text_height, tabs_height) + size;
    let tabs_y = (center - block / 2).clamp(0, (height - block).max(0));
    let art = Place {
        x: track_x + (track - size) / 2,
        y: tabs_y + tabs_room(tabs_height),
        width: size,
        height: size,
    };
    let text = Place {
        x: track_x,
        y: art.y + size + TEXT_SPACING,
        width: track,
        height: text_height,
    };
    if shown == Shown::Track {
        return Places {
            art,
            text,
            tabs: centered_tabs(0, width, tabs_y),
            ..Places::default()
        };
    }

    let x = (width + COLUMN_SPACING) / 2;
    let details_width = width - x - art.x;
    Places {
        art,
        text,
        tabs: centered_tabs(x, details_width, tabs_y),
        details: Place {
            x,
            y: art.y,
            width: details_width,
            height: height - art.y,
        },
    }
}

fn text_heights(text: &gtk::Widget, width: i32) -> (i32, i32) {
    let width = width.max(text.measure(gtk::Orientation::Horizontal, -1).0);
    let (min, natural, _, _) = text.measure(gtk::Orientation::Vertical, width);
    (min, natural)
}

mod imp {
    use super::*;

    #[derive(Default, glib::Properties)]
    #[properties(wrapper_type = super::Arrangement)]
    pub struct Arrangement {
        pub shown: Cell<Shown>,
        #[property(get)]
        pub one_column: Cell<bool>,
        pub last_width: Cell<i32>,
        #[property(get, builder(WindowHeight::Tall))]
        pub window_height: Cell<WindowHeight>,
    }

    #[glib::object_subclass]
    impl ObjectSubclass for Arrangement {
        const NAME: &'static str = "NowPlayingArrangement";
        type Type = super::Arrangement;
        type ParentType = gtk::Widget;
    }

    #[glib::derived_properties]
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
            let Some([_, text, tabs, details]) = self.obj().parts() else {
                return (0, 0, -1, -1);
            };
            let shown = self.shown.get();
            if orientation == gtk::Orientation::Horizontal {
                let (text_min, text_natural, _, _) = text.measure(orientation, -1);
                let (tabs_min, tabs_natural, _, _) = tabs.measure(orientation, -1);
                let (details_min, details_natural, _, _) = details.measure(orientation, -1);
                let track = |text: i32, tabs: i32| text.max(tabs).max(MIN_ARTWORK);
                let (track_min, track_natural) =
                    (track(text_min, tabs_min), track(text_natural, tabs_natural));
                let (min, natural) = match shown {
                    Shown::Details => {
                        (details_min.max(tabs_min), details_natural.max(tabs_natural))
                    }
                    Shown::Track => (track_min.min(MIN_WIDTH), track_natural),
                    Shown::Both => (
                        track_min.min(MIN_WIDTH),
                        2 * track_natural.max(details_natural) + COLUMN_SPACING,
                    ),
                };
                return (min, natural, -1, -1);
            }
            let tabs_height = tabs.measure(orientation, -1).1;
            let details_min = details.measure(orientation, -1).0;
            let text_min = if for_size < 0 {
                text.measure(orientation, -1).0
            } else {
                text_heights(&text, track_span(shown, for_size).0).0
            };
            let min = if shown == Shown::Details {
                tabs_room(tabs_height) + details_min
            } else {
                let track_min = block_without_artwork(text_min, tabs_height) + MIN_ARTWORK;
                if shown == Shown::Both {
                    track_min.max(tabs_room(tabs_height) + details_min)
                } else {
                    track_min
                }
            };
            (min, min, -1, -1)
        }

        fn size_allocate(&self, width: i32, height: i32, baseline: i32) {
            let height_changed = self.obj().check_window_height();
            let Some([art, text, tabs, details]) = self.obj().parts() else {
                return;
            };
            if !height_changed {
                self.obj().check_one_column((width, height), &text, &tabs);
            }
            let shown = self.shown.get();
            let vertical = gtk::Orientation::Vertical;
            let tabs_size = (
                tabs.measure(gtk::Orientation::Horizontal, -1).1,
                tabs.measure(vertical, -1).1,
            );
            let center = self.obj().window_middle().unwrap_or(height / 2);
            let heights = text_heights(&text, track_span(shown, width).0);
            let places = places(shown, (width, height), tabs_size, heights, center);
            for (part, place) in [
                (art, places.art),
                (text, places.text),
                (tabs, places.tabs),
                (details, places.details),
            ] {
                if part.is_visible() {
                    let min_width = part.measure(gtk::Orientation::Horizontal, -1).0;
                    let min_height = part.measure(vertical, place.width.max(min_width)).0;
                    let at = gtk::gsk::Transform::new()
                        .translate(&graphene::Point::new(place.x as f32, place.y as f32));
                    part.allocate(
                        place.width.max(min_width),
                        place.height.max(min_height),
                        baseline,
                        Some(at),
                    );
                }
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
    pub fn set_shown(&self, shown: Shown) {
        self.imp().shown.set(shown);
        if let Some([art, text, _, details]) = self.parts() {
            art.set_visible(shown != Shown::Details);
            text.set_visible(shown != Shown::Details);
            details.set_visible(shown != Shown::Track);
        }
        self.queue_resize();
    }

    fn check_one_column(&self, size: (i32, i32), text: &gtk::Widget, tabs: &gtk::Widget) {
        let vertical = gtk::Orientation::Vertical;
        let column = (size.0 - COLUMN_SPACING) / 2;
        let min_two_columns = libadwaita::LengthUnit::Sp
            .to_px(MIN_TWO_COLUMNS_SP, gtk::Settings::default().as_ref())
            as i32;
        let fits_one = one_column(
            size,
            min_two_columns,
            tabs.measure(vertical, -1).1,
            text_heights(text, column),
        );
        let imp = self.imp();
        let widened = size.0 > imp.last_width.replace(size.0);
        let one = stays_one_column(imp.one_column.get(), fits_one, widened);
        if imp.one_column.replace(one) != one {
            self.notify_later("one-column");
        }
    }

    fn notify_later(&self, property: &'static str) {
        let arrangement = self.downgrade();
        glib::timeout_add_local_once(Duration::ZERO, move || {
            if let Some(arrangement) = arrangement.upgrade() {
                arrangement.notify(property);
            }
        });
    }

    fn check_window_height(&self) -> bool {
        let Some(window) = self.root() else {
            return false;
        };
        let height = WindowHeight::of(window.height());
        if self.imp().window_height.replace(height) == height {
            return false;
        }
        self.notify_later("window-height");
        true
    }

    fn window_middle(&self) -> Option<i32> {
        let window = self.root()?;
        let origin = self.compute_point(&window, &graphene::Point::zero())?;
        Some(window.height() / 2 - origin.y() as i32)
    }

    fn parts(&self) -> Option<[gtk::Widget; 4]> {
        let art = self.first_child()?;
        let text = art.next_sibling()?;
        let tabs = text.next_sibling()?;
        let details = tabs.next_sibling()?;
        Some([art, text, tabs, details])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const TABS: (i32, i32) = (276, 34);
    const TEXT: (i32, i32) = (54, 90);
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

    fn page_places(shown: Shown, (width, height): (i32, i32)) -> Places {
        let center = (height - ABOVE_PAGE) / 2;
        places(shown, (width, height), TABS, TEXT, center)
    }

    #[test]
    fn the_tabs_are_always_the_same_distance_from_the_artwork() {
        for shown in [Shown::Both, Shown::Track] {
            for window in WINDOWS {
                let page = page_places(shown, window);
                assert_eq!(page.art.y - page.tabs.y - TABS.1, TABS_SPACING);
            }
        }
    }

    #[test]
    fn the_text_is_always_the_same_distance_from_the_artwork() {
        for shown in [Shown::Both, Shown::Track] {
            for window in WINDOWS {
                let page = page_places(shown, window);
                assert_eq!(page.text.y - page.art.y - page.art.height, TEXT_SPACING);
            }
        }
    }

    #[test]
    fn the_artwork_is_a_square_in_the_middle_of_the_width() {
        for (width, height) in WINDOWS {
            let art = page_places(Shown::Track, (width, height)).art;
            assert_eq!(art.width, art.height);
            assert!((2 * art.x + art.width - width).abs() <= 1);
        }
    }

    #[test]
    fn the_block_is_centered_on_the_window_when_it_has_room() {
        let (width, height) = (412, 812);
        let page = page_places(Shown::Track, (width, height));
        let center = (height - ABOVE_PAGE) / 2;
        let block_end = page.text.y + page.text.height;
        assert!((page.tabs.y + block_end - 2 * center).abs() <= 1);
    }

    #[test]
    fn the_block_stays_on_the_page_rather_than_centered() {
        for shown in [Shown::Both, Shown::Track] {
            for window in WINDOWS {
                let page = page_places(shown, window);
                assert!(page.tabs.y >= 0);
                assert!(page.text.y + page.text.height <= window.1);
            }
        }
    }

    #[test]
    fn a_short_page_leaves_nothing_unused_below_the_block() {
        for height in [472, 520, 560] {
            let page = page_places(Shown::Track, (412, height));
            assert_eq!(page.tabs.y, 0);
            assert_eq!(page.text.y + page.text.height, height);
        }
    }

    #[test]
    fn a_block_with_no_room_stays_on_the_page() {
        let page = places(Shown::Track, (800, 100), TABS, TEXT, 40);
        assert_eq!(page.tabs.y, 0);
    }

    #[test]
    fn the_seek_bar_keeps_its_height_on_a_tall_page_and_its_artwork_limited_by_height() {
        let page = places(Shown::Track, (1400, FULL_SEEK_BAR_PAGE), TABS, TEXT, 400);
        assert_eq!(page.text.height, TEXT.1);
        assert!(page.art.width < MAX_TRACK_WIDTH);
    }

    #[test]
    fn a_short_page_flattens_the_seek_bar_before_shrinking_the_artwork() {
        let flat_from = 412 + block_without_artwork(TEXT.0, TABS.1);
        let full_from = 412 + block_without_artwork(TEXT.1, TABS.1);
        let page = |height| page_places(Shown::Track, (412, height));
        assert_eq!(page(full_from).text.height, TEXT.1);
        assert_eq!(page(full_from).art.width, 412);
        assert_eq!(page(full_from - 10).text.height, TEXT.1 - 10);
        assert_eq!(page(full_from - 10).art.width, 412);
        assert_eq!(page(flat_from).text.height, TEXT.0);
        assert_eq!(page(flat_from).art.width, 412);
        assert_eq!(page(flat_from - 10).text.height, TEXT.0);
        assert_eq!(page(flat_from - 10).art.width, 402);
    }

    #[test]
    fn the_text_keeps_the_width_of_the_track_however_short_the_page() {
        for height in [300, 472, 600, 900] {
            let text = page_places(Shown::Track, (412, height)).text;
            assert_eq!((text.x, text.width), (0, 412));
        }
    }

    #[test]
    fn the_artwork_is_as_large_as_fits() {
        assert_eq!(
            places(Shown::Track, (412, 860), TABS, TEXT, 430).art.width,
            412
        );
        assert_eq!(
            places(Shown::Track, (800, 700), TABS, TEXT, 350).art.width,
            700 - block_without_artwork(least_text_height(700, TEXT), TABS.1)
        );
        assert_eq!(
            places(Shown::Track, (800, 700), TABS, TEXT, 330).art.width,
            700 - block_without_artwork(least_text_height(700, TEXT), TABS.1)
        );
        assert_eq!(
            places(Shown::Track, (1400, 2000), TABS, TEXT, 1000)
                .art
                .width,
            MAX_TRACK_WIDTH
        );
        assert_eq!(
            places(Shown::Track, (800, 100), TABS, TEXT, 50).art.width,
            MIN_ARTWORK
        );
    }

    #[test]
    fn the_details_start_level_with_the_artwork_and_reach_the_bottom_of_the_page() {
        for window in WINDOWS {
            let page = page_places(Shown::Both, window);
            assert_eq!(page.details.y, page.art.y);
            assert_eq!(window.0 - page.details.x - page.details.width, page.art.x);
            assert_eq!(page.details.y + page.details.height, window.1);
            assert_eq!(
                2 * page.tabs.x + page.tabs.width,
                2 * page.details.x + page.details.width
            );
        }
    }

    #[test]
    fn without_tabs_their_room_goes_to_the_rest() {
        let no_tabs = (0, 0);
        let page = places(Shown::Track, (412, 300), no_tabs, TEXT, 150);
        assert_eq!(page.art.y, 0);
        assert_eq!(page.art.width, 300 - TEXT_SPACING - TEXT.0);
        let page = places(Shown::Details, (412, 300), no_tabs, TEXT, 150);
        assert_eq!((page.details.y, page.details.height), (0, 300));
    }

    #[test]
    fn a_window_loses_the_tabs_first_and_then_the_text() {
        assert_eq!(WindowHeight::of(NO_TABS_WINDOW), WindowHeight::Tall);
        assert_eq!(
            WindowHeight::of(NO_TABS_WINDOW - 1),
            WindowHeight::WithoutTabs
        );
        assert_eq!(WindowHeight::of(NO_TEXT_WINDOW), WindowHeight::WithoutTabs);
        assert_eq!(
            WindowHeight::of(NO_TEXT_WINDOW - 1),
            WindowHeight::WithoutTabsOrText
        );
    }

    fn art_size(window: (i32, i32)) -> i32 {
        let one = one_column(window, 712, TABS.1, TEXT);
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
    fn a_low_window_keeps_two_columns_as_long_as_they_fit() {
        assert!(!one_column((800, 400), 712, TABS.1, TEXT));
        assert!(one_column((700, 400), 712, TABS.1, TEXT));
    }

    #[test]
    fn a_high_window_goes_to_one_column_before_the_artwork_shrinks() {
        let (width, height) = (1000, 900);
        assert!(one_column((width, height), 712, TABS.1, TEXT));
        assert!(!one_column((1800, height), 712, TABS.1, TEXT));
    }

    #[test]
    fn details_alone_fill_the_page_below_the_tabs() {
        let page = places(Shown::Details, (412, 812), TABS, TEXT, 406);
        assert_eq!(page.tabs.y, 0);
        assert_eq!(page.details.y, TABS.1 + TABS_SPACING);
        assert_eq!(page.details.width, 412);
        assert_eq!(page.details.y + page.details.height, 812);
    }
}
