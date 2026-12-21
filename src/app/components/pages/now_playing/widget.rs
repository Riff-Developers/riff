use gtk::prelude::*;
use gtk::subclass::prelude::*;
use gtk::{gdk, glib, CompositeTemplate};
use libadwaita::subclass::prelude::*;
use std::cell::{Cell, RefCell};
use std::time::Duration;

use crate::app::components::utils::{set_css_class, set_missing_art, volume_icon, Debouncer};
use crate::app::components::{
    display_add_css_provider, labels, LyricsView, PlaybackControlsWidget, WaveformSeekRow,
};
use crate::app::models::Track;
use crate::app::state::Details;

use super::arrangement::{Arrangement, Shown};
use super::baked_bin::BakedBin;
use crate::app::components::utils::window_middle;

const FADES: &str = "now-playing__fades";
const IDLE: &str = "now-playing__faded";
const SKELETON: &str = "skeleton";
const OPAQUE: &str = "opaque";
const IDLE_TIME: Duration = Duration::from_secs(3);

type FadedHandler = Box<dyn Fn()>;
const FADE_OUT_MS: u32 = 1000;
const SEEK_GROW_MS: u32 = 400;
const SEEK_SHRINK_MS: u32 = 200;
const DRAG_START: f64 = 12.0;
const DRAG_TO_TURN: f64 = 64.0;
const TURN_MS: u32 = 350;

mod imp {
    use super::*;

    #[derive(Default, CompositeTemplate)]
    #[template(resource = "/dev/diegovsky/Riff/components/now_playing.ui")]
    pub struct NowPlayingWidget {
        #[template_child]
        pub root: TemplateChild<gtk::Overlay>,
        #[template_child]
        pub baked_page: TemplateChild<BakedBin>,
        #[template_child]
        pub stack: TemplateChild<gtk::Stack>,
        #[template_child]
        pub seek_row: TemplateChild<WaveformSeekRow>,
        #[template_child]
        pub back_handle: TemplateChild<gtk::Button>,
        #[template_child]
        pub forward_handle: TemplateChild<gtk::Button>,
        #[template_child]
        pub arrangement: TemplateChild<Arrangement>,
        #[template_child]
        pub art: TemplateChild<gtk::Picture>,
        #[template_child]
        pub track_labels: TemplateChild<gtk::Box>,
        #[template_child]
        pub title: TemplateChild<gtk::Label>,
        #[template_child]
        pub album: TemplateChild<gtk::Label>,
        #[template_child]
        pub artists: TemplateChild<gtk::Label>,
        #[template_child]
        pub controls: TemplateChild<PlaybackControlsWidget>,
        #[template_child]
        pub like: TemplateChild<gtk::Button>,
        #[template_child]
        pub volume_button: TemplateChild<gtk::MenuButton>,
        #[template_child]
        pub volume: TemplateChild<gtk::Scale>,
        #[template_child]
        pub tabs: TemplateChild<gtk::Box>,
        #[template_child]
        pub lyrics_tab: TemplateChild<gtk::ToggleButton>,
        #[template_child]
        pub queue_tab: TemplateChild<gtk::ToggleButton>,
        #[template_child]
        pub track_tab: TemplateChild<gtk::ToggleButton>,
        #[template_child]
        pub details: TemplateChild<gtk::Stack>,
        #[template_child]
        pub lyrics: TemplateChild<LyricsView>,
        #[template_child]
        pub queue_stack: TemplateChild<gtk::Stack>,
        #[template_child]
        pub queue_scroller: TemplateChild<gtk::ScrolledWindow>,

        pub empty: Cell<bool>,
        pub current_tab: Cell<&'static str>,
        pub idle: Cell<bool>,
        pub header_held: Cell<bool>,
        pub idle_timer: RefCell<Option<glib::SourceId>>,
        pub last_active: Cell<i64>,
        pub seek_growing: RefCell<Option<libadwaita::TimedAnimation>>,
        pub dragging_page: Cell<bool>,
        pub turning: RefCell<Option<libadwaita::TimedAnimation>>,
        pub pointer: Cell<Option<(f64, f64)>>,
        pub fading_with: RefCell<Vec<gtk::Widget>>,
        pub faded: Cell<bool>,
        pub faded_handlers: RefCell<Vec<FadedHandler>>,
        pub tab_handlers: RefCell<Vec<FadedHandler>>,
        pub watched_window:
            RefCell<Option<(glib::WeakRef<gtk::Window>, gtk::EventControllerLegacy)>>,
    }

    #[glib::object_subclass]
    impl ObjectSubclass for NowPlayingWidget {
        const NAME: &'static str = "NowPlayingWidget";
        type Type = super::NowPlayingWidget;
        type ParentType = libadwaita::Bin;

        fn class_init(klass: &mut Self::Class) {
            PlaybackControlsWidget::ensure_type();
            Arrangement::ensure_type();
            BakedBin::ensure_type();
            LyricsView::ensure_type();
            WaveformSeekRow::ensure_type();
            klass.bind_template();
        }

        fn instance_init(obj: &glib::subclass::InitializingObject<Self>) {
            obj.init_template();
        }
    }

    impl ObjectImpl for NowPlayingWidget {
        fn constructed(&self) {
            self.parent_constructed();
            display_add_css_provider(resource!("/components/now_playing.css"));
            let widget = self.obj();
            self.current_tab.set(TRACK);
            self.lyrics.sync_button().add_css_class(FADES);
            for (tab, name) in widget.tabs() {
                let layout = widget.downgrade();
                tab.connect_clicked(move |_| {
                    if let Some(layout) = layout.upgrade() {
                        layout.tab_pressed(name);
                    }
                });
            }
            let layout = widget.downgrade();
            self.arrangement.connect_layout_changed(move || {
                if let Some(layout) = layout.upgrade() {
                    layout.arrange();
                }
            });

            self.controls
                .reorder_child_after(&*self.like, None::<&gtk::Widget>);
            let volume_button = self.volume_button.downgrade();
            self.volume.connect_value_changed(move |scale| {
                if let Some(button) = volume_button.upgrade() {
                    button.set_icon_name(volume_icon(scale.value()));
                }
            });
            self.volume_button
                .set_icon_name(volume_icon(self.volume.value()));
            widget.setup_turn_handles();

            let page = widget.downgrade();
            self.root.connect_get_child_position(move |_, child| {
                let page = page.upgrade()?;
                if child == page.imp().seek_row.upcast_ref::<gtk::Widget>() {
                    page.seek_row_position()
                } else {
                    page.turn_handle_position(child)
                }
            });
            widget.arrange();
        }
    }

    impl WidgetImpl for NowPlayingWidget {
        fn map(&self) {
            self.parent_map();
            self.obj().show_tab(TRACK);
            self.obj().watch_window();
        }

        fn unmap(&self) {
            self.obj().unwatch_window();
            self.parent_unmap();
            self.obj().let_panels_slide_out(true);
        }
    }

    impl BinImpl for NowPlayingWidget {}
}

const LYRICS: &str = "lyrics";
const QUEUE: &str = "queue";
const TRACK: &str = "track";

glib::wrapper! {
    pub struct NowPlayingWidget(ObjectSubclass<imp::NowPlayingWidget>)
        @extends gtk::Widget, libadwaita::Bin,
        @implements gtk::Accessible, gtk::Buildable, gtk::ConstraintTarget;
}

fn tab_beside(tab: &str, forward: bool) -> Option<&'static str> {
    match (tab, forward) {
        (TRACK, true) | (QUEUE, false) => Some(LYRICS),
        (LYRICS, true) => Some(QUEUE),
        (LYRICS, false) => Some(TRACK),
        _ => None,
    }
}

fn turning_slide(from: f64, width: f64, progress: f64) -> (f64, bool) {
    let travelled = from.abs() + (2.0 * width - from.abs()) * progress;
    let turned = travelled >= width;
    let slide = if turned {
        travelled - 2.0 * width
    } else {
        travelled
    };
    (slide * from.signum(), turned)
}

fn link_markup(id: &str, name: &str) -> String {
    format!(
        "<a href=\"{}\">{}</a>",
        glib::markup_escape_text(id),
        glib::markup_escape_text(name)
    )
}

fn artists_markup(track: &Track) -> String {
    track
        .artists
        .iter()
        .map(|artist| link_markup(&artist.rri.id, &artist.name))
        .collect::<Vec<_>>()
        .join(", ")
}

impl NowPlayingWidget {
    fn tabs(&self) -> [(gtk::ToggleButton, &'static str); 3] {
        let imp = self.imp();
        [
            (imp.track_tab.get(), TRACK),
            (imp.lyrics_tab.get(), LYRICS),
            (imp.queue_tab.get(), QUEUE),
        ]
    }

    fn fading(&self, with_header: bool) -> Vec<gtk::Widget> {
        let imp = self.imp();
        let mut widgets = vec![
            imp.controls.get().upcast(),
            imp.tabs.get().upcast(),
            imp.back_handle.get().upcast(),
            imp.forward_handle.get().upcast(),
            imp.lyrics.sync_button().upcast(),
        ];
        if with_header {
            widgets.extend(imp.fading_with.borrow().iter().cloned());
        }
        widgets
    }

    pub fn hold_header(&self, held: bool) {
        let imp = self.imp();
        if imp.header_held.replace(held) != held && imp.idle.get() {
            self.wake();
        }
    }

    pub fn fade_with(&self, widget: &impl IsA<gtk::Widget>) {
        let widget = widget.as_ref().clone();
        widget.add_css_class(FADES);
        self.imp().fading_with.borrow_mut().push(widget);
    }

    pub fn track_shown(&self) -> bool {
        self.imp().arrangement.shown() != Shown::Details
    }

    pub fn faded(&self) -> bool {
        self.imp().faded.get()
    }

    pub fn connect_faded<F: Fn() + 'static>(&self, f: F) {
        self.imp().faded_handlers.borrow_mut().push(Box::new(f));
    }

    fn notify_faded(&self, faded: bool) {
        self.imp().faded.set(faded);
        for handler in self.imp().faded_handlers.borrow().iter() {
            handler();
        }
    }

    fn watch_window(&self) {
        self.unwatch_window();
        let Some(window) = self.root().and_downcast::<gtk::Window>() else {
            return;
        };
        let events = gtk::EventControllerLegacy::new();
        events.set_propagation_phase(gtk::PropagationPhase::Capture);
        let page = self.downgrade();
        events.connect_event(move |_, event| {
            if let Some(page) = page.upgrade() {
                page.input(event);
            }
            glib::Propagation::Proceed
        });
        window.add_controller(events.clone());
        self.imp()
            .watched_window
            .replace(Some((window.downgrade(), events)));
        self.imp().pointer.set(None);
        self.wake();
    }

    fn unwatch_window(&self) {
        let imp = self.imp();
        if let Some((window, events)) = imp.watched_window.take() {
            if let Some(window) = window.upgrade() {
                window.remove_controller(&events);
            }
        }
        if let Some(timer) = imp.idle_timer.take() {
            timer.remove();
        }
        self.show_fading();
    }

    fn input(&self, event: &gdk::Event) {
        match event.event_type() {
            gdk::EventType::MotionNotify => {
                let Some((x, y)) = event.position() else {
                    return;
                };
                let moved =
                    self.imp()
                        .pointer
                        .replace(Some((x, y)))
                        .is_none_or(|(last_x, last_y)| {
                            (last_x - x).abs() >= 0.5 || (last_y - y).abs() >= 0.5
                        });
                if moved {
                    self.wake();
                }
            }
            gdk::EventType::ButtonPress
            | gdk::EventType::TouchBegin
            | gdk::EventType::KeyPress
            | gdk::EventType::Scroll => self.wake(),
            _ => {}
        }
    }

    fn wake(&self) {
        self.show_fading();
        let imp = self.imp();
        imp.last_active.set(glib::monotonic_time());
        if imp.idle_timer.borrow().is_none() {
            self.fade_after(IDLE_TIME);
        }
    }

    fn fade_after(&self, delay: Duration) {
        let page = self.downgrade();
        let timer = glib::timeout_add_local_once(delay, move || {
            let Some(page) = page.upgrade() else {
                return;
            };
            let imp = page.imp();
            imp.idle_timer.take();
            let still_for = glib::monotonic_time() - imp.last_active.get();
            let still_for = Duration::from_micros(still_for.max(0) as u64);
            match IDLE_TIME.checked_sub(still_for) {
                Some(left) if !left.is_zero() => page.fade_after(left),
                _ => page.fade_out(),
            }
        });
        self.imp().idle_timer.replace(Some(timer));
    }

    fn show_fading(&self) {
        if self.imp().idle.replace(false) {
            for widget in self.fading(true) {
                widget.remove_css_class(IDLE);
                widget.set_can_target(true);
            }
            self.imp().seek_row.set_times_hidden(false);
            self.grow_seek_row(false);
            self.notify_faded(false);
        }
    }

    fn in_use(&self) -> bool {
        let imp = self.imp();
        let fading = self.fading(true);
        let hovered = fading
            .iter()
            .any(|widget| widget.state_flags().contains(gtk::StateFlags::PRELIGHT));
        let focused = self
            .root()
            .and_downcast::<gtk::Window>()
            .filter(|window| window.gets_focus_visible())
            .and_then(|window| gtk::prelude::GtkWindowExt::focus(&window))
            .is_some_and(|focus| {
                fading
                    .iter()
                    .any(|widget| focus == *widget || focus.is_ancestor(widget))
            });
        hovered || focused || imp.volume_button.is_active()
    }

    fn fade_out(&self) {
        if self.in_use() {
            self.wake();
            return;
        }
        if !self.imp().idle.replace(true) {
            for widget in self.fading(!self.imp().header_held.get()) {
                widget.add_css_class(IDLE);
                widget.set_can_target(false);
            }
            self.imp().seek_row.set_times_hidden(true);
            self.grow_seek_row(true);
            let page = self.downgrade();
            glib::timeout_add_local_once(Duration::from_millis(FADE_OUT_MS.into()), move || {
                let page = page.upgrade().filter(|page| {
                    let imp = page.imp();
                    imp.idle.get() && !imp.header_held.get()
                });
                if let Some(page) = page {
                    page.notify_faded(true);
                }
            });
        }
    }

    fn grow_seek_row(&self, grown: bool) {
        let imp = self.imp();
        if let Some(growing) = imp.seek_growing.take() {
            libadwaita::prelude::AnimationExt::pause(&growing);
        }
        let from = imp.arrangement.growth();
        let (to, wait, duration, easing) = if grown {
            (
                1.0,
                FADE_OUT_MS,
                SEEK_GROW_MS,
                libadwaita::Easing::EaseOutCubic,
            )
        } else {
            (0.0, 0, SEEK_SHRINK_MS, libadwaita::Easing::EaseInCubic)
        };
        let total = f64::from(wait + duration);
        let (wait, duration) = (f64::from(wait), f64::from(duration));
        let page = self.downgrade();
        let target = libadwaita::CallbackAnimationTarget::new(move |time| {
            if let Some(page) = page.upgrade() {
                let progress = ((time * total - wait) / duration).clamp(0.0, 1.0);
                let growth = from + (to - from) * easing.ease(progress);
                page.imp().arrangement.set_growth(growth);
                page.imp().root.queue_allocate();
            }
        });
        let growing = libadwaita::TimedAnimation::new(&*imp.root, 0.0, 1.0, total as u32, target);
        growing.set_easing(libadwaita::Easing::Linear);
        libadwaita::prelude::AnimationExt::play(&growing);
        imp.seek_growing.replace(Some(growing));
    }

    fn active_tab(&self) -> &'static str {
        match self.imp().arrangement.shown() {
            Shown::Track | Shown::SmallTrack => TRACK,
            Shown::Both | Shown::Details => self.imp().current_tab.get(),
        }
    }

    fn tab_pressed(&self, name: &'static str) {
        self.show_tab(name);
        for handler in self.imp().tab_handlers.borrow().iter() {
            handler();
        }
    }

    fn show_tab(&self, name: &'static str) {
        let imp = self.imp();
        imp.current_tab.set(name);
        imp.arrangement.pick(name != TRACK);
    }

    pub fn connect_tab_picked<F: Fn() + 'static>(&self, f: F) {
        self.imp().tab_handlers.borrow_mut().push(Box::new(f));
    }

    pub fn details(&self) -> Option<Details> {
        match self.imp().current_tab.get() {
            LYRICS => Some(Details::Lyrics),
            QUEUE => Some(Details::Queue),
            _ => None,
        }
    }

    pub fn show_details(&self, details: Option<Details>) {
        self.show_tab(match details {
            Some(Details::Lyrics) => LYRICS,
            Some(Details::Queue) => QUEUE,
            None => TRACK,
        });
    }

    fn turn_handles(&self) -> [(gtk::Button, bool); 2] {
        let imp = self.imp();
        [
            (imp.back_handle.get(), false),
            (imp.forward_handle.get(), true),
        ]
    }

    fn turn_handle_position(&self, handle: &gtk::Widget) -> Option<gdk::Rectangle> {
        let root = &*self.imp().root;
        let width = handle.measure(gtk::Orientation::Horizontal, -1).1;
        let height = handle.measure(gtk::Orientation::Vertical, width).1;
        let forward = handle == self.imp().forward_handle.upcast_ref::<gtk::Widget>();
        let x = if self.turn_side(forward) < 0.0 {
            root.width() - width
        } else {
            0
        };
        let y = window_middle(root)? - height / 2;
        Some(gdk::Rectangle::new(x, y, width, height))
    }

    fn turn_side(&self, forward: bool) -> f64 {
        let rtl = self.direction() == gtk::TextDirection::Rtl;
        if forward != rtl {
            -1.0
        } else {
            1.0
        }
    }

    fn setup_turn_handles(&self) {
        for (handle, forward) in self.turn_handles() {
            handle.set_cursor_from_name(Some("grab"));
            let page = self.downgrade();
            handle.connect_clicked(move |_| {
                if let Some(page) = page.upgrade() {
                    page.finish_turning();
                    page.turn_page(forward, 1.0, true);
                }
            });

            let drag = gtk::GestureDrag::new();
            drag.set_propagation_phase(gtk::PropagationPhase::Capture);
            let page = self.downgrade();
            drag.connect_drag_update(move |drag, x, _| {
                let Some(page) = page.upgrade() else {
                    return;
                };
                let side = page.turn_side(forward);
                let dragging = &page.imp().dragging_page;
                if !dragging.get() && x * side >= DRAG_START {
                    drag.set_state(gtk::EventSequenceState::Claimed);
                    page.finish_turning();
                    dragging.set(true);
                }
                if dragging.get() {
                    page.set_slide(side * (x * side).max(0.0));
                }
            });
            let page = self.downgrade();
            drag.connect_drag_end(move |_, x, _| {
                let Some(page) = page.upgrade() else {
                    return;
                };
                if page.imp().dragging_page.replace(false) {
                    let dragged = (x * page.turn_side(forward)).max(0.0);
                    page.turn_page(forward, dragged, dragged >= DRAG_TO_TURN);
                }
            });
            handle.add_controller(drag);
        }
    }

    fn let_panels_slide_out(&self, allowed: bool) {
        let mut ancestor = self.parent();
        while let Some(widget) = ancestor {
            if let Some(split) = widget.downcast_ref::<libadwaita::OverlaySplitView>() {
                split.set_enable_show_gesture(allowed);
            }
            ancestor = widget.parent();
        }
    }

    fn show_turn_handles(&self) {
        let imp = self.imp();
        let tabs_hidden = !imp.arrangement.tabs_shown();
        for (handle, forward) in self.turn_handles() {
            let beside = tab_beside(self.active_tab(), forward);
            handle.set_visible(tabs_hidden && !imp.empty.get() && beside.is_some());
            let label = self
                .tabs()
                .iter()
                .find(|(_, name)| Some(*name) == beside)
                .and_then(|(tab, _)| tab.label());
            handle.set_tooltip_text(label.as_deref());
        }
        let handles_shown = self
            .turn_handles()
            .iter()
            .any(|(handle, _)| handle.is_mapped());
        self.let_panels_slide_out(!handles_shown);
    }

    fn set_slide(&self, slide: f64) {
        self.imp().arrangement.set_slide(slide);
        self.imp().root.queue_allocate();
    }

    fn finish_turning(&self) {
        let turning = self.imp().turning.take();
        if let Some(turning) = turning {
            libadwaita::prelude::AnimationExt::skip(&turning);
        }
    }

    fn turn_page(&self, forward: bool, dragged: f64, turns: bool) {
        let tab = tab_beside(self.active_tab(), forward).filter(|_| turns);
        let from = self.turn_side(forward) * dragged;
        let root = &*self.imp().root;
        let width = f64::from(root.width());
        let page = self.downgrade();
        let target = libadwaita::CallbackAnimationTarget::new(move |progress| {
            let Some(page) = page.upgrade() else {
                return;
            };
            let Some(tab) = tab else {
                page.set_slide(from * (1.0 - progress));
                return;
            };
            let (slide, turned) = turning_slide(from, width, progress);
            if turned && page.active_tab() != tab {
                page.tab_pressed(tab);
            }
            page.set_slide(slide);
        });
        let turning = libadwaita::TimedAnimation::new(root, 0.0, 1.0, TURN_MS, target);
        turning.set_easing(libadwaita::Easing::EaseOutCubic);
        libadwaita::prelude::AnimationExt::play(&turning);
        self.imp().turning.replace(Some(turning));
    }

    fn arrange(&self) {
        let imp = self.imp();
        let narrow = imp.arrangement.one_column();
        imp.controls.set_spacing(if narrow { 4 } else { 8 });
        self.show_turn_handles();
        let current = imp.current_tab.get();
        if current != TRACK {
            imp.details.set_visible_child_name(current);
        }
        let active = self.active_tab();
        for (tab, name) in self.tabs() {
            tab.set_active(active == name);
        }
    }

    pub fn lyrics_shown(&self) -> bool {
        self.active_tab() == LYRICS
    }

    pub fn lyrics(&self) -> LyricsView {
        self.imp().lyrics.get()
    }

    pub fn queue_scroller(&self) -> gtk::ScrolledWindow {
        self.imp().queue_scroller.get()
    }

    pub fn seek_row(&self) -> WaveformSeekRow {
        self.imp().seek_row.get()
    }

    pub fn without_text(&self) -> bool {
        self.imp().arrangement.without_text()
    }

    pub fn connect_layout_changed<F: Fn() + 'static>(&self, f: F) {
        f();
        self.imp().arrangement.connect_layout_changed(f);
    }

    fn seek_row_position(&self) -> Option<gdk::Rectangle> {
        let imp = self.imp();
        let seek = imp.arrangement.seek_bounds(&*imp.root);
        imp.seek_row.set_child_visible(seek.is_some());
        let seek = seek?;
        let times = imp.seek_row.times_height(seek.width());
        Some(gdk::Rectangle::new(
            seek.x(),
            seek.y(),
            seek.width(),
            seek.height() + times,
        ))
    }

    pub fn set_empty(&self, empty: bool) {
        let imp = self.imp();
        imp.stack
            .set_visible_child_name(if empty { "empty" } else { "content" });
        imp.empty.set(empty);
        imp.seek_row.set_visible(!empty);
        self.arrange();
    }

    pub fn set_queue_empty(&self, empty: bool) {
        self.imp()
            .queue_stack
            .set_visible_child_name(if empty { "empty" } else { "list" });
    }

    pub fn set_transparent(&self, transparent: bool) {
        let imp = self.imp();
        for (tab, _) in self.tabs() {
            set_css_class(&tab, OPAQUE, !transparent);
        }
        set_css_class(&imp.lyrics.sync_button(), OPAQUE, !transparent);
    }

    pub fn set_baking(&self, baking: bool) {
        self.imp().baked_page.set_baking(baking);
    }

    pub fn controls(&self) -> PlaybackControlsWidget {
        self.imp().controls.get()
    }

    pub fn set_track(&self, track: Option<&Track>) {
        let imp = self.imp();
        let loading = track.is_none();
        for label in [&*imp.title, &*imp.album, &*imp.artists] {
            set_css_class(label, SKELETON, loading);
            label.set_halign(if loading {
                gtk::Align::Center
            } else {
                gtk::Align::Fill
            });
        }
        let Some(track) = track else {
            imp.title.set_label("");
            imp.title.set_tooltip_text(None);
            imp.album.set_label("");
            imp.album.set_visible(true);
            imp.artists.set_label("");
            return;
        };
        let album = track.album.as_ref();
        imp.title.set_label(&track.title);
        imp.title.set_tooltip_text(Some(&track.title));
        imp.album.set_label(&album.map_or(String::new(), |album| {
            link_markup(&album.rri.id, &album.name)
        }));
        imp.album.set_visible(album.is_some());
        imp.artists.set_label(&artists_markup(track));
    }

    pub fn set_artwork(&self, texture: Option<&gdk::Texture>) {
        let art = &*self.imp().art;
        art.set_paintable(texture);
        art.remove_css_class(SKELETON);
        set_missing_art(art, texture.is_none());
    }

    pub fn set_artwork_loading(&self) {
        let art = &*self.imp().art;
        art.set_paintable(None::<&gdk::Texture>);
        set_missing_art(art, false);
        art.add_css_class(SKELETON);
    }

    pub fn set_volume(&self, volume: f64) {
        self.imp().volume.set_value(volume);
    }

    pub fn set_liked(&self, liked: bool) {
        let like = &*self.imp().like;
        like.set_icon_name(if liked {
            "starred-symbolic"
        } else {
            "non-starred-symbolic"
        });
        like.set_tooltip_text(Some(if liked {
            labels::UNLIKE.as_str()
        } else {
            labels::LIKE.as_str()
        }));
    }

    pub fn connect_liked<F: Fn() + 'static>(&self, f: F) {
        self.imp().like.connect_clicked(move |_| f());
    }

    pub fn connect_volume_changed<F: Fn(f64) + Clone + 'static>(&self, f: F) {
        let debouncer = Debouncer::new();
        self.imp().volume.connect_value_changed(move |scale| {
            let value = scale.value();
            let f = f.clone();
            debouncer.debounce(100, move || f(value));
        });
    }

    pub fn connect_album_activated<F: Fn() + 'static>(&self, f: F) {
        self.imp().album.connect_activate_link(move |_, _| {
            f();
            glib::Propagation::Stop
        });
    }

    pub fn connect_artist_activated<F: Fn(&str) + 'static>(&self, f: F) {
        self.imp().artists.connect_activate_link(move |_, id| {
            f(id);
            glib::Propagation::Stop
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_tabs_are_turned_one_at_a_time_and_end_at_the_track_and_the_queue() {
        assert_eq!(tab_beside(TRACK, true), Some(LYRICS));
        assert_eq!(tab_beside(LYRICS, true), Some(QUEUE));
        assert_eq!(tab_beside(QUEUE, true), None);
        assert_eq!(tab_beside(QUEUE, false), Some(LYRICS));
        assert_eq!(tab_beside(LYRICS, false), Some(TRACK));
        assert_eq!(tab_beside(TRACK, false), None);
    }

    #[test]
    fn a_turned_page_leaves_on_the_side_it_was_dragged_to_and_the_next_comes_from_the_other() {
        for from in [-80.0, 80.0_f64] {
            let side = from.signum();
            assert_eq!(turning_slide(from, 400.0, 0.0), (from, false));
            assert_eq!(turning_slide(from, 400.0, 0.25), (side * 260.0, false));
            assert_eq!(turning_slide(from, 400.0, 0.5), (side * -360.0, true));
            assert_eq!(turning_slide(from, 400.0, 1.0).0.abs(), 0.0);
        }
    }
}
