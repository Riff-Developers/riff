use gtk::prelude::*;
use gtk::subclass::prelude::*;
use gtk::{glib, graphene};
use libadwaita::prelude::*;
use libadwaita::subclass::prelude::*;
use std::cell::{Cell, RefCell};
use std::time::Duration;

const QUIET_TIME: Duration = Duration::from_millis(400);

mod imp {
    use super::*;

    #[derive(Default)]
    pub struct BakedBin {
        pub baking: Cell<bool>,
        pub quiet: Cell<bool>,
        pub quiet_timer: RefCell<Option<glib::SourceId>>,
    }

    #[glib::object_subclass]
    impl ObjectSubclass for BakedBin {
        const NAME: &'static str = "NowPlayingBakedBin";
        type Type = super::BakedBin;
        type ParentType = libadwaita::Bin;
    }

    impl ObjectImpl for BakedBin {
        fn dispose(&self) {
            if let Some(timer) = self.quiet_timer.take() {
                timer.remove();
            }
        }
    }

    impl WidgetImpl for BakedBin {
        fn snapshot(&self, snapshot: &gtk::Snapshot) {
            let widget = self.obj();
            let Some(child) = widget.child() else {
                return;
            };
            if !self.baking.get() {
                widget.snapshot_child(&child, snapshot);
            } else if !self.quiet.take() {
                widget.snapshot_child(&child, snapshot);
                widget.bake_when_quiet();
            } else if !widget.bake(&child, snapshot) {
                widget.snapshot_child(&child, snapshot);
            }
        }
    }

    impl BinImpl for BakedBin {}
}

glib::wrapper! {
    pub struct BakedBin(ObjectSubclass<imp::BakedBin>)
        @extends gtk::Widget, libadwaita::Bin,
        @implements gtk::Accessible, gtk::Buildable, gtk::ConstraintTarget;
}

impl BakedBin {
    pub fn set_baking(&self, baking: bool) {
        let imp = self.imp();
        if imp.baking.replace(baking) == baking {
            return;
        }
        imp.quiet.set(false);
        if let Some(timer) = imp.quiet_timer.take() {
            timer.remove();
        }
        self.queue_draw();
    }

    fn bake_when_quiet(&self) {
        let imp = self.imp();
        if let Some(timer) = imp.quiet_timer.take() {
            timer.remove();
        }
        let bin = self.downgrade();
        let timer = glib::timeout_add_local_once(QUIET_TIME, move || {
            if let Some(bin) = bin.upgrade() {
                let imp = bin.imp();
                imp.quiet_timer.take();
                imp.quiet.set(true);
                bin.queue_draw();
            }
        });
        imp.quiet_timer.replace(Some(timer));
    }

    fn device_scale(&self) -> Option<f32> {
        let native = self.native()?;
        let scale = native.surface()?.scale();
        let origin = self.compute_point(&native, &graphene::Point::zero())?;
        let (offset_x, offset_y) = native.surface_transform();
        let whole = |value: f64| (value * scale).fract().abs() < 0.001;
        (whole(f64::from(origin.x()) + offset_x)
            && whole(f64::from(origin.y()) + offset_y)
            && whole(f64::from(self.width()))
            && whole(f64::from(self.height())))
        .then_some(scale as f32)
    }

    fn bake(&self, child: &gtk::Widget, snapshot: &gtk::Snapshot) -> bool {
        let Some(scale) = self.device_scale() else {
            return false;
        };
        let Some(renderer) = self.native().and_then(|native| native.renderer()) else {
            return false;
        };
        let (width, height) = (self.width() as f32, self.height() as f32);
        let content = gtk::Snapshot::new();
        content.scale(scale, scale);
        self.snapshot_child(child, &content);
        let Some(node) = content.to_node() else {
            return true;
        };
        let device_bounds = graphene::Rect::new(0.0, 0.0, width * scale, height * scale);
        let texture = renderer.render_texture(&node, Some(&device_bounds));
        snapshot.append_texture(&texture, &graphene::Rect::new(0.0, 0.0, width, height));
        true
    }
}
