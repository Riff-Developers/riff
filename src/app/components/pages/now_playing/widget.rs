use gtk::prelude::*;
use gtk::subclass::prelude::*;
use gtk::{gdk, glib, graphene, CompositeTemplate};
use libadwaita::subclass::prelude::*;
use std::cell::{Cell, RefCell};
use std::time::Duration;

use crate::app::components::utils::{set_css_class, set_missing_art, volume_icon, Debouncer};
use crate::app::components::{
    display_add_css_provider, labels, PlaybackControlsWidget, WaveformSeekRow, WaveformSeekSpacer,
};
use crate::app::models::Track;

use super::arrangement::{Arrangement, Shown, WindowHeight};
use super::baked_bin::BakedBin;
use super::sliding_bin::SlidingBin;

const WITHOUT_TABS: &str = "now-playing-layout--without-tabs";
const FADES: &str = "now-playing__fades";
const IDLE: &str = "now-playing__faded";
const SKELETON: &str = "skeleton";
const IDLE_TIME: Duration = Duration::from_secs(3);
const FADE_OUT_TIME: Duration = Duration::from_secs(1);

type FadedHandler = Box<dyn Fn(bool)>;
const FADE_OUT_MS: u32 = 1000;
const SEEK_GROW_MS: u32 = 400;
const SEEK_SHRINK_MS: u32 = 200;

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
        pub arrangement: TemplateChild<Arrangement>,
        #[template_child]
        pub art: TemplateChild<gtk::Picture>,
        #[template_child]
        pub track_labels: TemplateChild<SlidingBin>,
        #[template_child]
        pub title: TemplateChild<gtk::Label>,
        #[template_child]
        pub album: TemplateChild<gtk::Label>,
        #[template_child]
        pub artists: TemplateChild<gtk::Label>,
        #[template_child]
        pub seek_slot: TemplateChild<gtk::Box>,
        #[template_child]
        pub controls: TemplateChild<PlaybackControlsWidget>,
        #[template_child]
        pub like: TemplateChild<gtk::Button>,
        #[template_child]
        pub extra_controls: TemplateChild<gtk::Box>,
        #[template_child]
        pub volume_button: TemplateChild<gtk::MenuButton>,
        #[template_child]
        pub volume: TemplateChild<gtk::Scale>,
        #[template_child]
        pub tabs: TemplateChild<gtk::Box>,
        #[template_child]
        pub credits_tab: TemplateChild<gtk::ToggleButton>,
        #[template_child]
        pub lyrics_tab: TemplateChild<gtk::ToggleButton>,
        #[template_child]
        pub queue_tab: TemplateChild<gtk::ToggleButton>,
        #[template_child]
        pub track_tab: TemplateChild<gtk::ToggleButton>,
        #[template_child]
        pub details: TemplateChild<gtk::Stack>,
        #[template_child]
        pub queue_scroller: TemplateChild<gtk::ScrolledWindow>,

        pub tab_selector: gtk::DropDown,
        pub empty: Cell<bool>,
        pub narrow: Cell<bool>,
        pub details_picked: Cell<bool>,
        pub current_tab: RefCell<String>,
        pub idle: Cell<bool>,
        pub idle_timer: RefCell<Option<glib::SourceId>>,
        pub last_active: Cell<i64>,
        pub seek_growth: Cell<f64>,
        pub seek_growing: RefCell<Option<libadwaita::TimedAnimation>>,
        pub pointer: Cell<Option<(f64, f64)>>,
        pub hovers: RefCell<Vec<gtk::EventControllerMotion>>,
        pub fading_with: RefCell<Vec<gtk::Widget>>,
        pub faded_handlers: RefCell<Vec<FadedHandler>>,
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
            SlidingBin::ensure_type();
            WaveformSeekRow::ensure_type();
            WaveformSeekSpacer::ensure_type();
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
            self.current_tab.replace(DEFAULT_TAB.to_string());
            for (tab, name) in widget.tabs() {
                let layout = widget.downgrade();
                tab.connect_clicked(move |_| {
                    if let Some(layout) = layout.upgrade() {
                        layout.tab_pressed(name);
                    }
                });
            }
            let layout = widget.downgrade();
            self.arrangement
                .connect_one_column_notify(move |arrangement| {
                    if let Some(layout) = layout.upgrade() {
                        layout.set_narrow(arrangement.one_column());
                    }
                });

            self.extra_controls.remove(&*self.like);
            self.extra_controls.remove(&*self.volume_button);
            self.extra_controls.unparent();
            self.controls.prepend(&*self.like);
            self.controls.append(&*self.volume_button);
            let volume_button = self.volume_button.downgrade();
            self.volume.connect_value_changed(move |scale| {
                if let Some(button) = volume_button.upgrade() {
                    button.set_icon_name(volume_icon(scale.value()));
                }
            });
            self.volume_button
                .set_icon_name(volume_icon(self.volume.value()));
            widget.setup_tab_selector();
            widget.setup_fading();
            let (labels, tabs) = (self.track_labels.downgrade(), self.tabs.downgrade());
            self.arrangement
                .connect_window_height_notify(move |arrangement| {
                    let height = arrangement.window_height();
                    if let Some(labels) = labels.upgrade() {
                        labels.set_visible(height != WindowHeight::WithoutTabsOrText);
                    }
                    if let Some(tabs) = tabs.upgrade() {
                        tabs.set_visible(height == WindowHeight::Tall);
                    }
                    if height == WindowHeight::Tall {
                        arrangement.remove_css_class(WITHOUT_TABS);
                    } else {
                        arrangement.add_css_class(WITHOUT_TABS);
                    }
                });

            widget.set_narrow(true);
            let page = widget.downgrade();
            self.root
                .connect_get_child_position(move |_, _| page.upgrade()?.seek_row_position());
            widget.arrange();
        }
    }

    impl WidgetImpl for NowPlayingWidget {
        fn map(&self) {
            self.obj().reset_tab();
            self.parent_map();
            self.obj().watch_window();
        }

        fn unmap(&self) {
            self.obj().unwatch_window();
            self.parent_unmap();
        }
    }

    impl BinImpl for NowPlayingWidget {}
}

const CREDITS: &str = "credits";
const LYRICS: &str = "lyrics";
const QUEUE: &str = "queue";
const TRACK: &str = "track";
const DEFAULT_TAB: &str = TRACK;

glib::wrapper! {
    pub struct NowPlayingWidget(ObjectSubclass<imp::NowPlayingWidget>)
        @extends gtk::Widget, libadwaita::Bin,
        @implements gtk::Accessible, gtk::Buildable, gtk::ConstraintTarget;
}

fn shown_for(tab: &str, narrow: bool, details_picked: bool) -> Shown {
    if tab == TRACK || (narrow && !details_picked) {
        Shown::Track
    } else if narrow {
        Shown::Details
    } else {
        Shown::Both
    }
}

fn shortening_labels() -> gtk::SignalListItemFactory {
    let factory = gtk::SignalListItemFactory::new();
    factory.connect_setup(|_, item| {
        if let Some(item) = item.downcast_ref::<gtk::ListItem>() {
            let label = gtk::Label::new(None);
            label.set_ellipsize(gtk::pango::EllipsizeMode::End);
            label.set_xalign(0.0);
            item.set_child(Some(&label));
        }
    });
    factory.connect_bind(|_, item| {
        let Some(item) = item.downcast_ref::<gtk::ListItem>() else {
            return;
        };
        let text = item.item().and_downcast::<gtk::StringObject>();
        if let (Some(label), Some(text)) = (item.child().and_downcast::<gtk::Label>(), text) {
            label.set_text(&text.string());
        }
    });
    factory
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
    fn tabs(&self) -> [(gtk::ToggleButton, &'static str); 4] {
        let imp = self.imp();
        [
            (imp.track_tab.get(), TRACK),
            (imp.credits_tab.get(), CREDITS),
            (imp.lyrics_tab.get(), LYRICS),
            (imp.queue_tab.get(), QUEUE),
        ]
    }

    fn setup_tab_selector(&self) {
        let names: Vec<String> = self
            .tabs()
            .iter()
            .map(|(button, _)| button.label().unwrap_or_default().to_string())
            .collect();
        let names: Vec<&str> = names.iter().map(String::as_str).collect();
        let selector = &self.imp().tab_selector;
        selector.set_model(Some(&gtk::StringList::new(&names)));
        selector.set_factory(Some(&shortening_labels()));
        selector.add_css_class("raised");
        if let Some(button) = selector.first_child().and_downcast::<gtk::Button>() {
            button.add_css_class("opaque");
        }
        selector.add_css_class("now-playing__tab-selector");
        selector.set_valign(gtk::Align::Center);
        selector.set_focus_on_click(false);
        let page = self.downgrade();
        selector.connect_selected_notify(move |selector| {
            let Some(page) = page.upgrade() else {
                return;
            };
            if let Some((_, name)) = page.tabs().get(selector.selected() as usize) {
                if *name != page.active_tab() {
                    page.tab_pressed(name);
                }
            }
        });
    }

    fn fading(&self) -> Vec<gtk::Widget> {
        let imp = self.imp();
        let mut widgets: Vec<gtk::Widget> = vec![
            imp.controls.get().upcast(),
            imp.tabs.get().upcast(),
            imp.tab_selector.clone().upcast(),
        ];
        widgets.extend(imp.fading_with.borrow().iter().cloned());
        widgets
    }

    fn setup_fading(&self) {
        for widget in self.fading() {
            self.watch_hover(&widget);
        }
    }

    fn watch_hover(&self, widget: &gtk::Widget) {
        widget.add_css_class(FADES);
        let hover = gtk::EventControllerMotion::new();
        widget.add_controller(hover.clone());
        self.imp().hovers.borrow_mut().push(hover);
    }

    pub fn fade_with(&self, widget: &impl IsA<gtk::Widget>) {
        let widget = widget.as_ref().clone();
        self.watch_hover(&widget);
        self.imp().fading_with.borrow_mut().push(widget);
    }

    pub fn connect_track_text_shown<F: Fn(bool) + 'static>(&self, f: F) {
        let f = std::rc::Rc::new(f);
        let labels = &self.imp().track_labels;
        let on_map = f.clone();
        labels.connect_map(move |_| on_map(true));
        labels.connect_unmap(move |_| f(false));
    }

    pub fn connect_faded<F: Fn(bool) + 'static>(&self, f: F) {
        self.imp().faded_handlers.borrow_mut().push(Box::new(f));
    }

    fn notify_faded(&self, faded: bool) {
        for handler in self.imp().faded_handlers.borrow().iter() {
            handler(faded);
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
            for widget in self.fading() {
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
        let hovered = imp
            .hovers
            .borrow()
            .iter()
            .any(|hover| hover.contains_pointer());
        let focused = self
            .root()
            .and_downcast::<gtk::Window>()
            .filter(|window| window.gets_focus_visible())
            .and_then(|window| gtk::prelude::GtkWindowExt::focus(&window))
            .is_some_and(|focus| {
                self.fading()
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
            for widget in self.fading() {
                widget.add_css_class(IDLE);
                widget.set_can_target(false);
            }
            self.imp().seek_row.set_times_hidden(true);
            self.grow_seek_row(true);
            let page = self.downgrade();
            glib::timeout_add_local_once(FADE_OUT_TIME, move || {
                if let Some(page) = page.upgrade().filter(|page| page.imp().idle.get()) {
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
        let from = imp.seek_growth.get();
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
                page.imp().seek_growth.set(growth);
                page.slide_labels();
                page.imp().root.queue_allocate();
            }
        });
        let growing = libadwaita::TimedAnimation::new(&*imp.root, 0.0, 1.0, total as u32, target);
        growing.set_easing(libadwaita::Easing::Linear);
        libadwaita::prelude::AnimationExt::play(&growing);
        imp.seek_growing.replace(Some(growing));
    }

    fn seek_row_extra(&self, slot: &graphene::Rect) -> f32 {
        let imp = self.imp();
        let growth = imp.seek_growth.get() as f32;
        if growth <= 0.0 || !imp.narrow.get() || !imp.seek_row.is_visible() {
            return 0.0;
        }
        let Some(controls) = imp.controls.compute_bounds(&*imp.root) else {
            return 0.0;
        };
        let above = if imp.track_labels.is_visible() {
            imp.track_labels.compute_bounds(&*imp.root)
        } else {
            Some(*slot)
        };
        let Some(above) = above else {
            return 0.0;
        };
        let room = controls.y() + controls.height() - (above.y() + above.height());
        let width = slot.width() as i32;
        let full = (imp.seek_row.measure(gtk::Orientation::Vertical, width).1
            - imp.seek_row.times_height(width)) as f32;
        ((full - slot.height()).min(room).max(0.0) * growth).round()
    }

    fn slide_labels(&self) {
        let imp = self.imp();
        let extra = imp
            .seek_slot
            .compute_bounds(&*imp.root)
            .map_or(0.0, |slot| self.seek_row_extra(&slot));
        imp.track_labels.set_offset(extra);
    }

    pub fn tab_selector(&self) -> gtk::DropDown {
        self.imp().tab_selector.clone()
    }

    fn active_tab(&self) -> String {
        let imp = self.imp();
        let current = imp.current_tab.borrow();
        if shown_for(&current, imp.narrow.get(), imp.details_picked.get()) == Shown::Track {
            TRACK.to_string()
        } else {
            current.clone()
        }
    }

    fn reset_tab(&self) {
        let imp = self.imp();
        imp.current_tab.replace(DEFAULT_TAB.to_string());
        imp.details_picked.set(false);
        self.arrange();
    }

    fn set_narrow(&self, narrow: bool) {
        let imp = self.imp();
        imp.narrow.set(narrow);
        imp.controls.set_spacing(if narrow { 4 } else { 8 });
        imp.details_picked.set(false);
        self.arrange();
    }

    fn tab_pressed(&self, name: &str) {
        let imp = self.imp();
        imp.current_tab.replace(name.to_string());
        imp.details_picked.set(name != TRACK);
        self.arrange();
    }

    fn arrange(&self) {
        let imp = self.imp();
        let current = imp.current_tab.borrow();
        let shown = shown_for(&current, imp.narrow.get(), imp.details_picked.get());
        imp.seek_row
            .set_visible(!imp.empty.get() && shown != Shown::Details);
        imp.arrangement.set_shown(shown);
        if *current != TRACK {
            imp.details.set_visible_child_name(&current);
        }
        let active = self.active_tab();
        let tabs = self.tabs();
        for (tab, name) in &tabs {
            tab.set_active(active == *name);
        }
        if let Some(index) = tabs.iter().position(|(_, name)| *name == active) {
            imp.tab_selector.set_selected(index as u32);
        }
    }

    pub fn queue_scroller(&self) -> gtk::ScrolledWindow {
        self.imp().queue_scroller.get()
    }

    pub fn seek_row(&self) -> WaveformSeekRow {
        self.imp().seek_row.get()
    }

    pub fn connect_window_height_changed<F: Fn(WindowHeight, bool) + 'static>(&self, f: F) {
        let f = std::rc::Rc::new(f);
        let arrangement = &self.imp().arrangement;
        f(arrangement.window_height(), arrangement.one_column());
        let on_height = f.clone();
        arrangement.connect_window_height_notify(move |arrangement| {
            on_height(arrangement.window_height(), arrangement.one_column())
        });
        arrangement.connect_one_column_notify(move |arrangement| {
            f(arrangement.window_height(), arrangement.one_column())
        });
    }

    fn seek_row_position(&self) -> Option<gdk::Rectangle> {
        let imp = self.imp();
        let slot = imp.seek_slot.compute_bounds(&*imp.root)?;
        let extra = self.seek_row_extra(&slot);
        let times = imp.seek_row.times_height(slot.width() as i32);
        if extra != imp.track_labels.offset() {
            let page = self.downgrade();
            glib::idle_add_local_once(move || {
                if let Some(page) = page.upgrade() {
                    page.slide_labels();
                }
            });
        }
        Some(gdk::Rectangle::new(
            slot.x() as i32,
            slot.y() as i32,
            slot.width() as i32,
            (slot.height() + extra) as i32 + times,
        ))
    }

    pub fn set_empty(&self, empty: bool) {
        let imp = self.imp();
        imp.stack
            .set_visible_child_name(if empty { "empty" } else { "content" });
        imp.empty.set(empty);
        self.arrange();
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
    fn a_narrow_window_shows_the_track_over_any_tab() {
        for tab in [CREDITS, LYRICS, QUEUE, TRACK] {
            assert_eq!(shown_for(tab, true, false), Shown::Track);
        }
    }

    #[test]
    fn a_tab_pressed_in_a_narrow_window_shows_its_details() {
        assert_eq!(shown_for(QUEUE, true, true), Shown::Details);
    }

    #[test]
    fn a_wide_window_shows_both_columns_unless_hidden() {
        assert_eq!(shown_for(QUEUE, false, false), Shown::Both);
        assert_eq!(shown_for(TRACK, false, false), Shown::Track);
    }
}
