use std::cell::Cell;

use gtk::prelude::*;
use gtk::subclass::prelude::*;
use gtk::{gdk, glib, graphene, gsk};

use crate::app::components::display_add_css_provider;
use crate::app::components::labels::lightness_range_label;

const GRADIENT_STOPS: usize = 16;
const STEP: f64 = 0.01;
const PAGE: f64 = 0.1;
const NATURAL_WIDTH: i32 = 200;
const MIN_WIDTH: i32 = 96;
const ACTIVE: &str = "lightness-range__active";

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Handle {
    #[default]
    Darkest,
    Lightest,
}

const HANDLES: [Handle; 2] = [Handle::Darkest, Handle::Lightest];

impl Handle {
    fn index(self) -> usize {
        match self {
            Handle::Darkest => 0,
            Handle::Lightest => 1,
        }
    }
}

fn rounded_to_step(value: f64) -> f64 {
    ((value / STEP).round() * STEP).clamp(0.0, 1.0)
}

fn gray(lightness: f64) -> gdk::RGBA {
    let gray = riff_background::gray_with_lightness(lightness) as f32;
    gdk::RGBA::new(gray, gray, gray, 1.0)
}

fn percent(value: f64) -> f64 {
    (value * 100.0).round()
}

mod part {
    use super::*;

    #[derive(Default)]
    pub struct LightnessPart;

    #[glib::object_subclass]
    impl ObjectSubclass for LightnessPart {
        const NAME: &'static str = "LightnessRangePart";
        type Type = super::LightnessPart;
        type ParentType = gtk::Widget;

        fn class_init(klass: &mut Self::Class) {
            klass.set_layout_manager_type::<gtk::BinLayout>();
        }
    }

    impl ObjectImpl for LightnessPart {
        fn dispose(&self) {
            while let Some(child) = self.obj().first_child() {
                child.unparent();
            }
        }
    }

    impl WidgetImpl for LightnessPart {}
}

glib::wrapper! {
    pub struct LightnessPart(ObjectSubclass<part::LightnessPart>)
        @extends gtk::Widget,
        @implements gtk::Accessible, gtk::Buildable, gtk::ConstraintTarget;
}

impl LightnessPart {
    fn new(css_name: &str) -> Self {
        glib::Object::builder()
            .property("css-name", css_name)
            .property("accessible-role", gtk::AccessibleRole::Presentation)
            .build()
    }
}

mod trough {
    use super::*;

    pub struct LightnessTrough {
        pub sliders: [super::LightnessPart; 2],
    }

    impl Default for LightnessTrough {
        fn default() -> Self {
            Self {
                sliders: HANDLES.map(|_| super::LightnessPart::new("slider")),
            }
        }
    }

    #[glib::object_subclass]
    impl ObjectSubclass for LightnessTrough {
        const NAME: &'static str = "LightnessRangeTrough";
        type Type = super::LightnessTrough;
        type ParentType = gtk::Widget;

        fn class_init(klass: &mut Self::Class) {
            klass.set_css_name("trough");
        }
    }

    impl ObjectImpl for LightnessTrough {
        fn constructed(&self) {
            self.parent_constructed();
            let obj = self.obj();
            obj.set_accessible_role(gtk::AccessibleRole::Presentation);
            for slider in &self.sliders {
                slider.set_parent(&*obj);
            }
        }

        fn dispose(&self) {
            for slider in &self.sliders {
                slider.unparent();
            }
        }
    }

    impl WidgetImpl for LightnessTrough {
        fn measure(&self, orientation: gtk::Orientation, _for_size: i32) -> (i32, i32, i32, i32) {
            let (minimum, natural, _, _) = self.sliders[0].measure(orientation, -1);
            (minimum, natural, -1, -1)
        }

        fn size_allocate(&self, width: i32, height: i32, _baseline: i32) {
            let obj = self.obj();
            let Some(range) = obj.range() else {
                return;
            };
            for handle in HANDLES {
                let slider = &self.sliders[handle.index()];
                let slider_width = slider.measure(gtk::Orientation::Horizontal, -1).0;
                let slider_height = slider.measure(gtk::Orientation::Vertical, -1).0;
                let center = obj.x_of(range.value_of(handle), width);
                slider.allocate(
                    slider_width,
                    slider_height,
                    -1,
                    Some(gsk::Transform::new().translate(&graphene::Point::new(
                        center - slider_width as f32 / 2.0,
                        (height - slider_height) as f32 / 2.0,
                    ))),
                );
            }
        }

        fn snapshot(&self, snapshot: &gtk::Snapshot) {
            let obj = self.obj();
            if let Some(range) = obj.range() {
                obj.draw_gradient(snapshot, &range);
            }
            for slider in &self.sliders {
                obj.snapshot_child(slider, snapshot);
            }
        }
    }
}

glib::wrapper! {
    pub struct LightnessTrough(ObjectSubclass<trough::LightnessTrough>)
        @extends gtk::Widget,
        @implements gtk::Accessible, gtk::Buildable, gtk::ConstraintTarget;
}

impl LightnessTrough {
    fn range(&self) -> Option<LightnessRange> {
        self.parent().and_downcast::<LightnessRange>()
    }

    fn sliders(&self) -> &[LightnessPart; 2] {
        &self.imp().sliders
    }

    fn inset(&self) -> f32 {
        self.sliders()[0]
            .measure(gtk::Orientation::Horizontal, -1)
            .0 as f32
            / 2.0
    }

    fn x_of(&self, value: f64, width: i32) -> f32 {
        let inset = self.inset();
        inset + value as f32 * (width as f32 - inset * 2.0).max(0.0)
    }

    fn value_at(&self, x: f32) -> f64 {
        let inset = self.inset();
        let length = (self.width() as f32 - inset * 2.0).max(1.0);
        f64::from((x - inset) / length).clamp(0.0, 1.0)
    }

    fn mark_active(&self, active: Handle) {
        for handle in HANDLES {
            let slider = &self.sliders()[handle.index()];
            if handle == active {
                slider.add_css_class(ACTIVE);
            } else {
                slider.remove_css_class(ACTIVE);
            }
        }
    }

    fn draw_gradient(&self, snapshot: &gtk::Snapshot, range: &LightnessRange) {
        let (width, height) = (self.width(), self.height() as f32);
        let bounds = graphene::Rect::new(0.0, 0.0, width as f32, height);
        let start = self.x_of(0.0, width);
        let end = self.x_of(1.0, width);
        let stops: Vec<gsk::ColorStop> = (0..=GRADIENT_STOPS)
            .map(|step| {
                let offset = step as f32 / GRADIENT_STOPS as f32;
                gsk::ColorStop::new(offset, gray(f64::from(offset)))
            })
            .collect();
        let gradient = |snapshot: &gtk::Snapshot| {
            snapshot.append_linear_gradient(
                &bounds,
                &graphene::Point::new(start, 0.0),
                &graphene::Point::new(end, 0.0),
                &stops,
            );
        };
        let darkest = self.x_of(range.darkest(), width);
        let lightest = self.x_of(range.lightest(), width);
        snapshot.push_rounded_clip(&gsk::RoundedRect::from_rect(
            graphene::Rect::new(darkest, 0.0, lightest - darkest, height),
            height / 2.0,
        ));
        gradient(snapshot);
        snapshot.pop();
    }
}

mod imp {
    use super::*;

    #[derive(glib::Properties)]
    #[properties(wrapper_type = super::LightnessRange)]
    pub struct LightnessRange {
        #[property(get, set = Self::set_darkest, minimum = 0.0, maximum = 1.0)]
        pub darkest: Cell<f64>,
        #[property(get, set = Self::set_lightest, minimum = 0.0, maximum = 1.0, default = 1.0)]
        pub lightest: Cell<f64>,
        pub(super) active: Cell<Handle>,
        pub undecided: Cell<bool>,
        pub trough: super::LightnessTrough,
    }

    impl Default for LightnessRange {
        fn default() -> Self {
            Self {
                darkest: Cell::new(0.0),
                lightest: Cell::new(1.0),
                active: Cell::default(),
                undecided: Cell::new(false),
                trough: glib::Object::new(),
            }
        }
    }

    impl LightnessRange {
        fn set_darkest(&self, value: f64) {
            let value = value.clamp(0.0, self.lightest.get());
            if self.darkest.replace(value) != value {
                self.changed("darkest");
            }
        }

        fn set_lightest(&self, value: f64) {
            let value = value.clamp(self.darkest.get(), 1.0);
            if self.lightest.replace(value) != value {
                self.changed("lightest");
            }
        }

        fn changed(&self, property: &str) {
            let obj = self.obj();
            obj.notify(property);
            obj.update_accessible_value();
            self.trough.queue_allocate();
            self.trough.queue_draw();
        }
    }

    #[glib::object_subclass]
    impl ObjectSubclass for LightnessRange {
        const NAME: &'static str = "LightnessRange";
        type Type = super::LightnessRange;
        type ParentType = gtk::Widget;

        fn class_init(klass: &mut Self::Class) {
            klass.set_css_name("scale");
            klass.set_accessible_role(gtk::AccessibleRole::Slider);
        }
    }

    #[glib::derived_properties]
    impl ObjectImpl for LightnessRange {
        fn constructed(&self) {
            self.parent_constructed();
            display_add_css_provider(resource!("/components/lightness_range.css"));
            let obj = self.obj();
            obj.add_css_class("horizontal");
            obj.add_css_class("lightness-range");
            self.trough.set_parent(&*obj);
            obj.set_focusable(true);
            obj.set_focus_on_click(true);
            obj.setup_controllers();
            obj.update_accessible_value();
        }

        fn dispose(&self) {
            self.trough.unparent();
        }
    }

    impl WidgetImpl for LightnessRange {
        fn measure(&self, orientation: gtk::Orientation, _for_size: i32) -> (i32, i32, i32, i32) {
            match orientation {
                gtk::Orientation::Horizontal => (MIN_WIDTH, NATURAL_WIDTH, -1, -1),
                _ => {
                    let height = self.trough.measure(orientation, -1).0;
                    (height, height, -1, -1)
                }
            }
        }

        fn size_allocate(&self, width: i32, height: i32, _baseline: i32) {
            let trough_height = self.trough.measure(gtk::Orientation::Vertical, -1).0;
            self.trough.allocate(
                width,
                trough_height,
                -1,
                Some(gsk::Transform::new().translate(&graphene::Point::new(
                    0.0,
                    (height - trough_height) as f32 / 2.0,
                ))),
            );
        }

        fn focus(&self, direction: gtk::DirectionType) -> bool {
            let obj = self.obj();
            let backward = direction == gtk::DirectionType::TabBackward;
            if !obj.has_focus() {
                self.active.set(if backward {
                    Handle::Lightest
                } else {
                    Handle::Darkest
                });
                obj.update_accessible_value();
                return obj.grab_focus();
            }
            let next = match (direction, self.active.get()) {
                (gtk::DirectionType::TabForward, Handle::Darkest) => Handle::Lightest,
                (gtk::DirectionType::TabBackward, Handle::Lightest) => Handle::Darkest,
                _ => return false,
            };
            self.active.set(next);
            obj.update_accessible_value();
            true
        }
    }
}

glib::wrapper! {
    pub struct LightnessRange(ObjectSubclass<imp::LightnessRange>)
        @extends gtk::Widget,
        @implements gtk::Accessible, gtk::Buildable, gtk::ConstraintTarget;
}

impl LightnessRange {
    fn trough(&self) -> &LightnessTrough {
        &self.imp().trough
    }

    fn value_at(&self, x: f64) -> f64 {
        let trough = self.trough();
        let point = self
            .compute_point(trough, &graphene::Point::new(x as f32, 0.0))
            .map_or(x as f32, |point| point.x());
        trough.value_at(point)
    }

    fn value_of(&self, handle: Handle) -> f64 {
        match handle {
            Handle::Darkest => self.darkest(),
            Handle::Lightest => self.lightest(),
        }
    }

    fn move_active(&self, value: f64) {
        let value = rounded_to_step(value);
        match self.imp().active.get() {
            Handle::Darkest => self.set_darkest(value.min(self.lightest())),
            Handle::Lightest => self.set_lightest(value.max(self.darkest())),
        }
    }

    fn pick_handle(&self, value: f64) {
        let imp = self.imp();
        let (darkest, lightest) = (self.darkest(), self.lightest());
        imp.undecided.set(false);
        let handle = if value < darkest {
            Handle::Darkest
        } else if value > lightest {
            Handle::Lightest
        } else if (lightest - darkest).abs() < f64::EPSILON {
            imp.undecided.set(true);
            return;
        } else if value - darkest <= lightest - value {
            Handle::Darkest
        } else {
            Handle::Lightest
        };
        imp.active.set(handle);
        self.update_accessible_value();
    }

    fn setup_controllers(&self) {
        let drag = gtk::GestureDrag::new();
        drag.connect_drag_begin(glib::clone!(
            #[weak(rename_to = range)]
            self,
            move |_, x, _| {
                if range.is_focusable() {
                    range.grab_focus();
                }
                range.set_state_flags(gtk::StateFlags::ACTIVE, false);
                let value = range.value_at(x);
                range.pick_handle(value);
                if !range.imp().undecided.get() {
                    range.move_active(value);
                }
            }
        ));
        drag.connect_drag_update(glib::clone!(
            #[weak(rename_to = range)]
            self,
            move |drag, offset_x, _| {
                let Some((start_x, _)) = drag.start_point() else {
                    return;
                };
                let imp = range.imp();
                if imp.undecided.get() {
                    if offset_x == 0.0 {
                        return;
                    }
                    imp.active.set(if offset_x < 0.0 {
                        Handle::Darkest
                    } else {
                        Handle::Lightest
                    });
                    imp.undecided.set(false);
                    range.update_accessible_value();
                }
                range.move_active(range.value_at(start_x + offset_x));
            }
        ));
        drag.connect_drag_end(glib::clone!(
            #[weak(rename_to = range)]
            self,
            move |_, _, _| range.unset_state_flags(gtk::StateFlags::ACTIVE)
        ));
        drag.connect_cancel(glib::clone!(
            #[weak(rename_to = range)]
            self,
            move |_, _| range.unset_state_flags(gtk::StateFlags::ACTIVE)
        ));
        self.add_controller(drag);

        let keys = gtk::EventControllerKey::new();
        keys.connect_key_pressed(glib::clone!(
            #[weak(rename_to = range)]
            self,
            #[upgrade_or]
            glib::Propagation::Proceed,
            move |_, key, _, _| {
                let current = range.value_of(range.imp().active.get());
                let value = match key {
                    gdk::Key::Left | gdk::Key::KP_Left | gdk::Key::Down | gdk::Key::KP_Down => {
                        current - STEP
                    }
                    gdk::Key::Right | gdk::Key::KP_Right | gdk::Key::Up | gdk::Key::KP_Up => {
                        current + STEP
                    }
                    gdk::Key::Page_Down | gdk::Key::KP_Page_Down => current - PAGE,
                    gdk::Key::Page_Up | gdk::Key::KP_Page_Up => current + PAGE,
                    gdk::Key::Home | gdk::Key::KP_Home => 0.0,
                    gdk::Key::End | gdk::Key::KP_End => 1.0,
                    _ => return glib::Propagation::Proceed,
                };
                range.move_active(value);
                glib::Propagation::Stop
            }
        ));
        self.add_controller(keys);
    }

    pub fn value_text(&self) -> String {
        lightness_range_label(
            &percent(self.darkest()).to_string(),
            &percent(self.lightest()).to_string(),
        )
    }

    fn update_accessible_value(&self) {
        let active = self.imp().active.get();
        self.trough().mark_active(active);
        let text = self.value_text();
        self.update_property(&[
            gtk::accessible::Property::ValueMin(0.0),
            gtk::accessible::Property::ValueMax(100.0),
            gtk::accessible::Property::ValueNow(percent(self.value_of(active))),
            gtk::accessible::Property::ValueText(&text),
        ]);
    }
}

pub fn expose_widgets() {
    LightnessRange::static_type();
}
