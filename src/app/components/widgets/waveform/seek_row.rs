use gtk::prelude::*;
use gtk::subclass::prelude::*;
use gtk::{glib, CompositeTemplate};

use super::seek_bar::WaveformSeekBar;
use crate::app::components::display_add_css_provider;
use crate::app::components::utils::format_duration;

const TIMES_HIDDEN: &str = "waveform-seek-row--times-hidden";

mod imp {
    use super::*;

    #[derive(Default, CompositeTemplate)]
    #[template(resource = "/dev/diegovsky/Riff/components/waveform_seek_row.ui")]
    pub struct WaveformSeekRow {
        #[template_child]
        pub seek_bar: TemplateChild<WaveformSeekBar>,
        #[template_child]
        pub times: TemplateChild<gtk::Box>,
        #[template_child]
        pub elapsed: TemplateChild<gtk::Label>,
        #[template_child]
        pub duration: TemplateChild<gtk::Label>,
    }

    #[glib::object_subclass]
    impl ObjectSubclass for WaveformSeekRow {
        const NAME: &'static str = "WaveformSeekRow";
        type Type = super::WaveformSeekRow;
        type ParentType = gtk::Box;

        fn class_init(klass: &mut Self::Class) {
            WaveformSeekBar::ensure_type();
            klass.bind_template();
        }

        fn instance_init(obj: &glib::subclass::InitializingObject<Self>) {
            obj.init_template();
        }
    }

    impl ObjectImpl for WaveformSeekRow {
        fn constructed(&self) {
            self.parent_constructed();
            display_add_css_provider(resource!("/components/waveform_seek_row.css"));
            let row = self.obj().downgrade();
            self.seek_bar
                .connect_position_changed(move |position, duration| {
                    if let Some(row) = row.upgrade() {
                        row.show_times(position, duration);
                    }
                });
        }
    }

    impl WidgetImpl for WaveformSeekRow {}
    impl BoxImpl for WaveformSeekRow {}
}

glib::wrapper! {
    pub struct WaveformSeekRow(ObjectSubclass<imp::WaveformSeekRow>)
        @extends gtk::Widget, gtk::Box,
        @implements gtk::Accessible, gtk::Buildable, gtk::ConstraintTarget, gtk::Orientable;
}

impl WaveformSeekRow {
    fn show_times(&self, position: f64, duration: f64) {
        let imp = self.imp();
        imp.elapsed.set_text(&format_duration(position));
        imp.duration.set_text(&format_duration(duration));
    }

    pub fn set_times_hidden(&self, hidden: bool) {
        if hidden {
            self.add_css_class(TIMES_HIDDEN);
        } else {
            self.remove_css_class(TIMES_HIDDEN);
        }
    }

    pub fn times_height(&self, width: i32) -> i32 {
        self.imp()
            .times
            .measure(gtk::Orientation::Vertical, width)
            .1
    }

    pub fn set_track(&self, duration_ms: f64) {
        self.imp().seek_bar.set_track(duration_ms);
    }

    pub fn set_peaks(&self, peaks: Vec<f32>) {
        self.imp().seek_bar.set_peaks(peaks);
    }

    pub fn clear(&self) {
        self.imp().seek_bar.clear();
    }

    pub fn set_position_ms(&self, position: f64) {
        self.imp().seek_bar.set_position_ms(position);
    }

    pub fn connect_seek<F: Fn(u32) + 'static>(&self, f: F) {
        self.imp().seek_bar.connect_seek(f);
    }
}
