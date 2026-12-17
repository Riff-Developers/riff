use gtk::prelude::*;
use gtk::subclass::prelude::*;
use gtk::{glib, graphene, pango, CompositeTemplate};
use libadwaita::prelude::*;
use libadwaita::subclass::prelude::*;
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::{Duration, Instant};

use riff_api::models::{Lyrics, LyricsLine};
use riff_core::lyrics;

use crate::app::components::display_add_css_provider;
use crate::app::components::utils::{set_css_class, window_middle, Clock};

const SCROLL_MS: u32 = 600;
const LEAD_MS: u32 = 300;
const FOLLOW_MS: u32 = 100;
const LINE_CLASS: &str = "lyrics-view__line";
const UPCOMING_CLASS: &str = "lyrics-view__line--upcoming";
const FIGURE_SPACE: &str = "\u{2007}";
const SKELETON_LINES: [usize; 16] = [
    20, 14, 24, 11, 22, 17, 13, 23, 19, 12, 24, 15, 21, 10, 18, 22,
];
const FOLLOWING_CLASS: &str = "lyrics-view--following";
const ELAPSED_CLASS: &str = "lyrics-view__line--elapsed";
const EMPTY: &str = "empty";
const INSTRUMENTAL: &str = "instrumental";
const FAILED: &str = "failed";
const LYRICS: &str = "lyrics";
const DRAG_START: f64 = 12.0;
const NEAR_SHARE_OF_VIEW: f64 = 1.0 / 3.0;
const DONE_BROWSING: Duration = Duration::from_secs(1);

type SeekHandler = Box<dyn Fn(u32)>;
type PositionSource = Box<dyn Fn() -> f64>;

fn scale_text(label: &gtk::Label, scale: f64) {
    let attributes = pango::AttrList::new();
    attributes.insert(pango::AttrFloat::new_scale(scale));
    label.set_attributes(Some(&attributes));
}

fn align_text(label: &gtk::Label, centered: bool) {
    let (halign, xalign, justify) = if centered {
        (gtk::Align::Center, 0.5, gtk::Justification::Center)
    } else {
        (gtk::Align::Start, 0.0, gtk::Justification::Left)
    };
    if label.has_css_class("skeleton") {
        label.set_halign(halign);
    } else {
        label.set_xalign(xalign);
        label.set_justify(justify);
    }
}

fn line_button(line: &LyricsLine, synced: bool) -> gtk::Button {
    let text = line.text.trim_end();
    let direction = match pango::find_base_dir(text) {
        pango::Direction::Rtl => gtk::TextDirection::Rtl,
        pango::Direction::Ltr => gtk::TextDirection::Ltr,
        _ => gtk::TextDirection::None,
    };
    let label = gtk::Label::builder()
        .label(text)
        .wrap(true)
        .wrap_mode(pango::WrapMode::WordChar)
        .build();
    label.set_direction(direction);
    let button = gtk::Button::builder()
        .child(&label)
        .focus_on_click(false)
        .can_target(synced)
        .focusable(synced)
        .css_classes(["flat", LINE_CLASS])
        .build();
    if synced {
        button.add_css_class(UPCOMING_CLASS);
    }
    button
}

fn skeleton_line(length: usize) -> libadwaita::Bin {
    let label = gtk::Label::builder()
        .label(FIGURE_SPACE.repeat(length))
        .ellipsize(pango::EllipsizeMode::End)
        .css_classes(["skeleton"])
        .build();
    libadwaita::Bin::builder()
        .child(&label)
        .css_classes([LINE_CLASS])
        .build()
}

mod imp {
    use super::*;

    #[derive(Default, CompositeTemplate)]
    #[template(resource = "/dev/diegovsky/Riff/components/lyrics_view.ui")]
    pub struct LyricsView {
        #[template_child]
        pub stack: TemplateChild<gtk::Stack>,
        #[template_child]
        pub scroller: TemplateChild<gtk::ScrolledWindow>,
        #[template_child]
        pub rows: TemplateChild<gtk::Box>,
        #[template_child]
        pub wheel: TemplateChild<gtk::EventControllerScroll>,
        #[template_child]
        pub drag: TemplateChild<gtk::GestureDrag>,
        #[template_child]
        pub sync: TemplateChild<gtk::Revealer>,
        #[template_child]
        pub sync_button: TemplateChild<gtk::Button>,
        pub text_scale: Cell<f64>,
        pub centered: Cell<bool>,
        pub line_spacing: Cell<f64>,
        pub lines: RefCell<Vec<gtk::Button>>,
        pub lyrics: RefCell<Lyrics>,
        pub current: Cell<Option<usize>>,
        pub finished: Cell<bool>,
        pub playing: Cell<bool>,
        pub browsing: Cell<bool>,
        pub browsed_at: Cell<Option<Instant>>,
        pub clock: RefCell<Option<Clock>>,
        pub recenter: RefCell<Option<glib::SourceId>>,
        pub scrolling: RefCell<Option<libadwaita::TimedAnimation>>,
        pub position: RefCell<Option<PositionSource>>,
        pub on_seek: RefCell<Option<SeekHandler>>,
    }

    #[glib::object_subclass]
    impl ObjectSubclass for LyricsView {
        const NAME: &'static str = "LyricsView";
        type Type = super::LyricsView;
        type ParentType = libadwaita::Bin;

        fn class_init(klass: &mut Self::Class) {
            klass.bind_template();
        }

        fn instance_init(obj: &glib::subclass::InitializingObject<Self>) {
            obj.init_template();
        }
    }

    impl ObjectImpl for LyricsView {
        fn constructed(&self) {
            self.parent_constructed();
            self.text_scale.set(1.0);
            self.centered.set(true);
            display_add_css_provider(resource!("/components/lyrics_view.css"));
            let view = self.obj();
            view.connect_sync_button();
            view.watch_shown();
            view.watch_browsing();
        }

        fn dispose(&self) {
            if let Some(recenter) = self.recenter.take() {
                recenter.remove();
            }
        }
    }

    impl WidgetImpl for LyricsView {}
    impl BinImpl for LyricsView {}
}

glib::wrapper! {
    pub struct LyricsView(ObjectSubclass<imp::LyricsView>)
        @extends gtk::Widget, libadwaita::Bin,
        @implements gtk::Accessible, gtk::Buildable, gtk::ConstraintTarget;
}

impl LyricsView {
    pub fn set_lyrics(&self, lyrics: Option<Lyrics>) {
        let shown = match &lyrics {
            Some(lyrics) if lyrics.instrumental => INSTRUMENTAL,
            Some(lyrics) if !lyrics.lines.is_empty() => LYRICS,
            _ => EMPTY,
        };
        self.show_lines(lyrics.unwrap_or_default());
        self.imp().stack.set_visible_child_name(shown);
    }

    pub fn clear(&self) {
        self.show_lines(Lyrics::default());
        self.imp().stack.set_visible_child_name(LYRICS);
    }

    pub fn set_failed(&self) {
        self.show_lines(Lyrics::default());
        self.imp().stack.set_visible_child_name(FAILED);
    }

    fn show_lines(&self, lyrics: Lyrics) {
        let imp = self.imp();
        self.stop_scrolling();
        imp.current.set(None);
        imp.finished.set(false);
        while let Some(line) = imp.rows.first_child() {
            imp.rows.remove(&line);
        }
        imp.scroller.set_can_target(true);
        let synced = lyrics::synced(&lyrics);
        let lines: Vec<gtk::Button> = lyrics
            .lines
            .iter()
            .map(|line| {
                let row = line_button(line, synced);
                if let Some(start) = line.start_ms {
                    let view = self.downgrade();
                    row.connect_clicked(move |_| {
                        if let Some(view) = view.upgrade() {
                            view.seek_to(start);
                        }
                    });
                }
                imp.rows.append(&row);
                row
            })
            .collect();
        imp.lines.replace(lines);
        imp.lyrics.replace(lyrics);
        self.restyle();
        self.set_browsing(false);
        imp.scroller.vadjustment().set_value(0.0);
        self.update_clock();
        self.follow();
    }

    pub fn set_loading(&self) {
        let imp = self.imp();
        self.clear();
        imp.scroller.set_can_target(false);
        set_css_class(&*imp.scroller, FOLLOWING_CLASS, true);
        for length in SKELETON_LINES {
            imp.rows.append(&skeleton_line(length));
        }
        self.restyle();
    }

    pub fn set_text_scale(&self, scale: f64) {
        if self.imp().text_scale.replace(scale) != scale {
            self.restyle();
        }
    }

    pub fn set_centered(&self, centered: bool) {
        if self.imp().centered.replace(centered) != centered {
            self.restyle();
        }
    }

    pub fn set_line_spacing(&self, spacing: f64) {
        self.imp().line_spacing.set(spacing);
        self.update_spacing();
    }

    fn labels(&self) -> impl Iterator<Item = gtk::Label> {
        std::iter::successors(self.imp().rows.first_child(), |line| line.next_sibling())
            .filter_map(|line| line.first_child().and_downcast::<gtk::Label>())
    }

    fn restyle(&self) {
        let imp = self.imp();
        for label in self.labels() {
            scale_text(&label, imp.text_scale.get());
            align_text(&label, imp.centered.get());
        }
        self.update_spacing();
    }

    fn update_spacing(&self) {
        let imp = self.imp();
        let Some(font) = self
            .labels()
            .next()
            .and_then(|label| label.pango_context().font_description())
        else {
            return;
        };
        let size = f64::from(font.size()) / f64::from(pango::SCALE) * imp.text_scale.get();
        imp.rows
            .set_spacing((2.0 * imp.line_spacing.get() * size).round() as i32);
    }

    pub fn sync_button(&self) -> gtk::Button {
        self.imp().sync_button.get()
    }

    pub fn set_playing(&self, playing: bool) {
        self.imp().playing.set(playing);
        self.update_clock();
        self.follow();
    }

    pub fn set_position_source<F: Fn() -> f64 + 'static>(&self, f: F) {
        self.imp().position.replace(Some(Box::new(f)));
    }

    pub fn connect_seek<F: Fn(u32) + 'static>(&self, f: F) {
        self.imp().on_seek.replace(Some(Box::new(f)));
    }

    pub fn seeked(&self) {
        self.follow();
    }

    fn seek_to(&self, position: u32) {
        self.set_browsing(false);
        if let Some(on_seek) = self.imp().on_seek.borrow().as_ref() {
            on_seek(position);
        }
        self.center_current(true);
    }

    fn update_clock(&self) {
        let imp = self.imp();
        let follows =
            imp.playing.get() && imp.scroller.is_mapped() && lyrics::synced(&imp.lyrics.borrow());
        if !follows {
            if let Some(clock) = imp.clock.take() {
                clock.stop();
            }
        } else if imp.clock.borrow().is_none() {
            let clock = Clock::new(FOLLOW_MS);
            let view = self.downgrade();
            clock.start(move || {
                if let Some(view) = view.upgrade() {
                    view.follow();
                }
            });
            imp.clock.replace(Some(clock));
        }
    }

    fn follow(&self) {
        let imp = self.imp();
        if !imp.scroller.is_mapped() {
            return;
        }
        let position = imp.position.borrow().as_ref().map_or(0.0, |at| at()) as u32;
        let lyrics = imp.lyrics.borrow();
        let lines = imp.lines.borrow();
        let current = lyrics::current_line(&lyrics, position + LEAD_MS);
        let finished = lyrics::finished(&lyrics, position);
        let was_near = self.is_near_current();
        let previous = imp.current.replace(current);
        let was_finished = imp.finished.replace(finished);
        if current != previous || finished != was_finished {
            let synced = lyrics::synced(&lyrics);
            for (index, line) in lines.iter().enumerate() {
                let elapsed =
                    synced && (finished || current.is_some_and(|current| index < current));
                let upcoming = synced && !finished && current.is_none_or(|current| index > current);
                set_css_class(line, ELAPSED_CLASS, elapsed);
                set_css_class(line, UPCOMING_CLASS, upcoming);
            }
        }
        if current != previous {
            let done_browsing = imp
                .browsed_at
                .get()
                .is_none_or(|at| at.elapsed() >= DONE_BROWSING);
            if done_browsing && (was_near || self.is_near_current()) {
                self.set_browsing(false);
            }
            self.update_sync_button();
            self.center_current(true);
        }
    }

    fn watch_shown(&self) {
        let scroller = &self.imp().scroller;
        let view = self.downgrade();
        scroller.connect_map(move |_| {
            if let Some(view) = view.upgrade() {
                view.set_browsing(false);
                view.update_clock();
                view.follow();
            }
        });
        let view = self.downgrade();
        scroller.connect_unmap(move |_| {
            if let Some(view) = view.upgrade() {
                view.update_clock();
            }
        });
        let view = self.downgrade();
        scroller.vadjustment().connect_changed(move |_| {
            if let Some(view) = view.upgrade() {
                view.recenter_later();
            }
        });
    }

    fn connect_sync_button(&self) {
        let view = self.downgrade();
        self.imp().sync_button.connect_clicked(move |_| {
            if let Some(view) = view.upgrade() {
                view.set_browsing(false);
                view.center_current(true);
            }
        });
    }

    fn set_browsing(&self, browsing: bool) {
        let imp = self.imp();
        if imp.browsing.replace(browsing) && !browsing {
            imp.scroller.set_kinetic_scrolling(false);
            imp.scroller.set_kinetic_scrolling(true);
        }
        let following = !browsing && lyrics::synced(&imp.lyrics.borrow());
        set_css_class(&*imp.scroller, FOLLOWING_CLASS, following);
        self.update_sync_button();
    }

    fn update_sync_button(&self) {
        let imp = self.imp();
        let away = imp.browsing.get() && !self.is_near_current();
        imp.sync.set_reveal_child(away);
        imp.sync.set_can_target(away);
    }

    fn is_near_current(&self) -> bool {
        let adjustment = self.imp().scroller.vadjustment();
        self.centered_value().is_none_or(|centered| {
            (adjustment.value() - centered).abs() <= adjustment.page_size() * NEAR_SHARE_OF_VIEW
        })
    }

    fn watch_browsing(&self) {
        let imp = self.imp();
        let scroller = &imp.scroller;
        let view = self.downgrade();
        imp.wheel.connect_scroll(move |_, _, y| {
            if let Some(view) = view.upgrade().filter(|_| y != 0.0) {
                view.browse();
            }
            glib::Propagation::Proceed
        });

        let adjustment = scroller.vadjustment();
        let dragged_from = Rc::new(Cell::new(0.0));
        imp.drag.connect_drag_begin(clone!(
            #[strong]
            adjustment,
            #[strong]
            dragged_from,
            move |_, _, _| dragged_from.set(adjustment.value())
        ));
        let view = self.downgrade();
        imp.drag.connect_drag_update(move |_, _, y| {
            let scrolled = adjustment.value() != dragged_from.get();
            if let Some(view) = view.upgrade().filter(|_| scrolled && y.abs() >= DRAG_START) {
                view.browse();
            }
        });

        let view = self.downgrade();
        scroller.vadjustment().connect_value_changed(move |_| {
            if let Some(view) = view.upgrade().filter(|view| view.imp().browsing.get()) {
                view.imp().browsed_at.set(Some(Instant::now()));
                view.update_sync_button();
            }
        });
    }

    fn browse(&self) {
        let imp = self.imp();
        let adjustment = imp.scroller.vadjustment();
        let scrolls = adjustment.upper() > adjustment.page_size();
        if scrolls && lyrics::synced(&imp.lyrics.borrow()) {
            self.stop_scrolling();
            imp.browsed_at.set(Some(Instant::now()));
            self.set_browsing(true);
        }
    }

    fn stop_scrolling(&self) {
        if let Some(scrolling) = self.imp().scrolling.take() {
            scrolling.pause();
        }
    }

    fn recenter_later(&self) {
        let imp = self.imp();
        if imp.recenter.borrow().is_some() {
            return;
        }
        let view = self.downgrade();
        let recenter = glib::idle_add_local_once(move || {
            if let Some(view) = view.upgrade() {
                let imp = view.imp();
                imp.recenter.take();
                view.center_current(false);
            }
        });
        imp.recenter.replace(Some(recenter));
    }

    fn centered_value(&self) -> Option<f64> {
        let imp = self.imp();
        let adjustment = imp.scroller.vadjustment();
        let lines = imp.lines.borrow();
        let value = match imp.current.get().and_then(|index| lines.get(index)) {
            Some(line) => {
                let top = line.compute_point(&*imp.rows, &graphene::Point::zero())?;
                let middle = f64::from(top.y()) + f64::from(line.height()) / 2.0;
                let window_middle =
                    window_middle(&*imp.scroller).map_or(adjustment.page_size() / 2.0, f64::from);
                middle - window_middle
            }
            None if lyrics::synced(&imp.lyrics.borrow()) => 0.0,
            None => return None,
        };
        Some(value.clamp(0.0, (adjustment.upper() - adjustment.page_size()).max(0.0)))
    }

    fn center_current(&self, animated: bool) {
        let imp = self.imp();
        if imp.browsing.get() {
            return;
        }
        let Some(to) = self.centered_value() else {
            return;
        };
        let adjustment = imp.scroller.vadjustment();
        self.stop_scrolling();
        if !animated {
            adjustment.set_value(to);
            return;
        }
        let target = libadwaita::PropertyAnimationTarget::new(&adjustment, "value");
        let scrolling =
            libadwaita::TimedAnimation::new(self, adjustment.value(), to, SCROLL_MS, target);
        scrolling.set_easing(libadwaita::Easing::EaseOutCubic);
        scrolling.play();
        imp.scrolling.replace(Some(scrolling));
    }
}
