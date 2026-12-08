use gtk::prelude::*;
use gtk::subclass::prelude::*;
use gtk::{glib, CompositeTemplate};
use libadwaita::subclass::prelude::*;
use std::cell::Cell;

use crate::app::components::{BarTrack, TrackTicker};

mod imp {
    use super::*;

    #[derive(Debug, Default, CompositeTemplate, glib::Properties)]
    #[template(resource = "/dev/diegovsky/Riff/components/queue_bar.ui")]
    #[properties(wrapper_type = super::QueueBarWidget)]
    pub struct QueueBarWidget {
        #[property(get, set)]
        pub show_track: Cell<bool>,
        #[template_child]
        pub ticker: TemplateChild<TrackTicker>,
    }

    #[glib::object_subclass]
    impl ObjectSubclass for QueueBarWidget {
        const NAME: &'static str = "QueueBarWidget";
        type Type = super::QueueBarWidget;
        type ParentType = libadwaita::Bin;

        fn class_init(klass: &mut Self::Class) {
            TrackTicker::ensure_type();
            klass.bind_template();
        }

        fn instance_init(obj: &glib::subclass::InitializingObject<Self>) {
            obj.init_template();
        }
    }

    #[glib::derived_properties]
    impl ObjectImpl for QueueBarWidget {}

    impl WidgetImpl for QueueBarWidget {}
    impl BinImpl for QueueBarWidget {}
}

glib::wrapper! {
    pub struct QueueBarWidget(ObjectSubclass<imp::QueueBarWidget>)
        @extends gtk::Widget, libadwaita::Bin,
        @implements gtk::Accessible, gtk::Buildable, gtk::ConstraintTarget;
}

impl QueueBarWidget {
    pub fn set_tracks(&self, now_playing: Option<BarTrack>, up_next: Option<BarTrack>) {
        self.imp().ticker.set_tracks(now_playing, up_next);
    }

    pub fn set_paused(&self, paused: bool) {
        self.imp().ticker.set_paused(paused);
    }
}
