use gtk::prelude::*;
use gtk::subclass::prelude::*;
use gtk::{gdk, glib};
use std::cell::{Cell, OnceCell, RefCell};
use std::time::Duration;

const ICONS: [&str; 18] = [
    "playback-0-symbolic",
    "playback-1-symbolic",
    "playback-2-symbolic",
    "playback-3-symbolic",
    "playback-4-symbolic",
    "playback-5-symbolic",
    "playback-6-symbolic",
    "playback-7-symbolic",
    "playback-8-symbolic",
    "playback-9-symbolic",
    "playback-10-symbolic",
    "playback-11-symbolic",
    "playback-12-symbolic",
    "playback-13-symbolic",
    "playback-14-symbolic",
    "playback-15-symbolic",
    "playback-16-symbolic",
    "playback-paused-symbolic",
];
const FRAMES: usize = ICONS.len() - 1;
const FRAME_TIME: Duration = Duration::from_millis(1000 / FRAMES as u64);
const ICON_SIZE: i32 = 16;

fn load_icons() -> Vec<gtk::IconPaintable> {
    let Some(display) = gdk::Display::default() else {
        return vec![];
    };
    let scale = display
        .monitors()
        .iter::<gdk::Monitor>()
        .filter_map(Result::ok)
        .map(|monitor| monitor.scale_factor())
        .max()
        .unwrap_or(1);
    let theme = gtk::IconTheme::for_display(&display);
    ICONS
        .iter()
        .map(|name| {
            theme.lookup_icon(
                name,
                &[],
                ICON_SIZE,
                scale,
                gtk::TextDirection::None,
                gtk::IconLookupFlags::empty(),
            )
        })
        .collect()
}

mod imp {
    use super::*;

    #[derive(Default)]
    pub struct PlaybackIndicator {
        pub icons: OnceCell<Vec<gtk::IconPaintable>>,
        pub frame: Cell<usize>,
        pub playing: Cell<bool>,
        pub timer: RefCell<Option<glib::SourceId>>,
        pub images: RefCell<Vec<glib::WeakRef<gtk::Image>>>,
    }

    impl PlaybackIndicator {
        fn current(&self) -> Option<gtk::IconPaintable> {
            let icons = self.icons.get_or_init(load_icons);
            let index = if self.playing.get() {
                self.frame.get()
            } else {
                FRAMES
            };
            icons.get(index).cloned()
        }
    }

    #[glib::object_subclass]
    impl ObjectSubclass for PlaybackIndicator {
        const NAME: &'static str = "RiffPlaybackIndicator";
        type Type = super::PlaybackIndicator;
        type Interfaces = (gdk::Paintable, gtk::SymbolicPaintable);
    }

    impl ObjectImpl for PlaybackIndicator {}

    impl PaintableImpl for PlaybackIndicator {
        fn snapshot(&self, snapshot: &gdk::Snapshot, width: f64, height: f64) {
            if let Some(icon) = self.current() {
                icon.snapshot(snapshot, width, height);
            }
        }
    }

    impl SymbolicPaintableImpl for PlaybackIndicator {
        fn snapshot_symbolic(
            &self,
            snapshot: &gdk::Snapshot,
            width: f64,
            height: f64,
            colors: &[gdk::RGBA],
        ) {
            if let Some(icon) = self.current() {
                icon.snapshot_symbolic(snapshot, width, height, colors);
            }
        }

        fn snapshot_with_weight(
            &self,
            snapshot: &gdk::Snapshot,
            width: f64,
            height: f64,
            colors: &[gdk::RGBA],
            weight: f64,
        ) {
            if let Some(icon) = self.current() {
                icon.snapshot_with_weight(snapshot, width, height, colors, weight);
            }
        }
    }
}

glib::wrapper! {
    pub struct PlaybackIndicator(ObjectSubclass<imp::PlaybackIndicator>)
        @implements gdk::Paintable, gtk::SymbolicPaintable;
}

impl PlaybackIndicator {
    fn get() -> Self {
        thread_local! {
            static INDICATOR: PlaybackIndicator = glib::Object::new();
        }
        INDICATOR.with(Clone::clone)
    }

    pub fn set_playing(playing: bool) {
        let this = Self::get();
        if this.imp().playing.replace(playing) != playing {
            this.invalidate_contents();
        }
        this.update_timer();
    }

    pub fn show(image: &gtk::Image, shown: bool) {
        let this = Self::get();
        if this.is_shown_by(image) == shown {
            return;
        }
        if shown {
            this.watch(image);
            image.set_paintable(Some(&this));
        } else {
            image.set_paintable(None::<&gdk::Paintable>);
        }
        this.update_timer();
    }

    fn watch(&self, image: &gtk::Image) {
        let mut images = self.imp().images.borrow_mut();
        if images
            .iter()
            .any(|watched| watched.upgrade().as_ref() == Some(image))
        {
            return;
        }
        images.push(image.downgrade());
        image.connect_map(|_| Self::get().update_timer());
        image.connect_unmap(|_| Self::get().update_timer());
    }

    fn is_shown_by(&self, image: &gtk::Image) -> bool {
        image
            .paintable()
            .is_some_and(|paintable| &paintable == self.upcast_ref::<gdk::Paintable>())
    }

    fn is_visible(&self) -> bool {
        let mut images = self.imp().images.borrow_mut();
        images.retain(|image| image.upgrade().is_some());
        images
            .iter()
            .filter_map(glib::WeakRef::upgrade)
            .any(|image| image.is_mapped() && self.is_shown_by(&image))
    }

    fn update_timer(&self) {
        let run = self.imp().playing.get() && self.is_visible();
        let mut timer = self.imp().timer.borrow_mut();
        if !run {
            if let Some(timer) = timer.take() {
                timer.remove();
            }
        } else if timer.is_none() {
            *timer = Some(glib::timeout_add_local(FRAME_TIME, || {
                let this = Self::get();
                let imp = this.imp();
                imp.frame.set((imp.frame.get() + 1) % FRAMES);
                this.invalidate_contents();
                glib::ControlFlow::Continue
            }));
        }
    }
}
