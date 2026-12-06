use gtk::glib;
use gtk::prelude::*;
use gtk::subclass::prelude::*;

use super::seek_bar::seek_bar_size;

mod imp {
    use super::*;

    #[derive(Default)]
    pub struct WaveformSeekSpacer;

    #[glib::object_subclass]
    impl ObjectSubclass for WaveformSeekSpacer {
        const NAME: &'static str = "WaveformSeekSpacer";
        type Type = super::WaveformSeekSpacer;
        type ParentType = gtk::Widget;
    }

    impl ObjectImpl for WaveformSeekSpacer {
        fn constructed(&self) {
            self.parent_constructed();
            self.obj().set_can_target(false);
        }
    }

    impl WidgetImpl for WaveformSeekSpacer {
        fn measure(&self, orientation: gtk::Orientation, _for_size: i32) -> (i32, i32, i32, i32) {
            seek_bar_size(orientation)
        }
    }
}

glib::wrapper! {
    pub struct WaveformSeekSpacer(ObjectSubclass<imp::WaveformSeekSpacer>)
        @extends gtk::Widget,
        @implements gtk::Accessible, gtk::Buildable, gtk::ConstraintTarget;
}
