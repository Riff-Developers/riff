use gtk::prelude::*;
use gtk::subclass::prelude::*;
use gtk::{glib, graphene, gsk};
use std::cell::{Cell, RefCell};

mod imp {
    use super::*;

    #[derive(Default, glib::Properties)]
    #[properties(wrapper_type = super::SlidingBin)]
    pub struct SlidingBin {
        #[property(get, set = Self::set_child)]
        pub child: RefCell<Option<gtk::Widget>>,
        pub offset: Cell<f32>,
    }

    #[glib::object_subclass]
    impl ObjectSubclass for SlidingBin {
        const NAME: &'static str = "NowPlayingSlidingBin";
        type Type = super::SlidingBin;
        type ParentType = gtk::Widget;
    }

    impl SlidingBin {
        fn set_child(&self, child: Option<gtk::Widget>) {
            if let Some(old) = self.child.take() {
                old.unparent();
            }
            if let Some(child) = &child {
                child.set_parent(&*self.obj());
            }
            self.child.replace(child);
        }
    }

    #[glib::derived_properties]
    impl ObjectImpl for SlidingBin {
        fn dispose(&self) {
            if let Some(child) = self.child.take() {
                child.unparent();
            }
        }
    }

    impl WidgetImpl for SlidingBin {
        fn measure(&self, orientation: gtk::Orientation, for_size: i32) -> (i32, i32, i32, i32) {
            self.child
                .borrow()
                .as_ref()
                .map_or((0, 0, -1, -1), |child| child.measure(orientation, for_size))
        }

        fn request_mode(&self) -> gtk::SizeRequestMode {
            self.child
                .borrow()
                .as_ref()
                .map_or(gtk::SizeRequestMode::ConstantSize, |child| {
                    child.request_mode()
                })
        }

        fn compute_expand(&self, hexpand: &mut bool, vexpand: &mut bool) {
            if let Some(child) = &*self.child.borrow() {
                *hexpand = child.compute_expand(gtk::Orientation::Horizontal);
                *vexpand = child.compute_expand(gtk::Orientation::Vertical);
            }
        }

        fn size_allocate(&self, width: i32, height: i32, baseline: i32) {
            if let Some(child) = &*self.child.borrow() {
                let offset = self.offset.get();
                let transform = (offset != 0.0)
                    .then(|| gsk::Transform::new().translate(&graphene::Point::new(0.0, offset)));
                child.allocate(width, height, baseline, transform);
            }
        }
    }
}

glib::wrapper! {
    pub struct SlidingBin(ObjectSubclass<imp::SlidingBin>)
        @extends gtk::Widget,
        @implements gtk::Accessible, gtk::Buildable, gtk::ConstraintTarget;
}

impl SlidingBin {
    pub fn offset(&self) -> f32 {
        self.imp().offset.get()
    }

    pub fn set_offset(&self, offset: f32) {
        if self.imp().offset.replace(offset) != offset {
            self.queue_allocate();
        }
    }
}
