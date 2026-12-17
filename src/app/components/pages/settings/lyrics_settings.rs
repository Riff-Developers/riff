use gtk::glib;
use gtk::prelude::*;
use gtk::subclass::prelude::*;
use gtk::CompositeTemplate;

use riff_config::{Setting, SettingsStore};

mod imp {
    use super::*;
    use libadwaita::subclass::prelude::*;

    #[derive(Debug, Default, CompositeTemplate)]
    #[template(resource = "/dev/diegovsky/Riff/components/lyrics_settings.ui")]
    pub struct LyricsSettingsWidget {
        #[template_child]
        pub text_size: TemplateChild<gtk::Scale>,

        #[template_child]
        pub line_spacing: TemplateChild<gtk::Scale>,

        #[template_child]
        pub centered: TemplateChild<libadwaita::SwitchRow>,
    }

    #[glib::object_subclass]
    impl ObjectSubclass for LyricsSettingsWidget {
        const NAME: &'static str = "LyricsSettingsWidget";
        type Type = super::LyricsSettingsWidget;
        type ParentType = libadwaita::PreferencesGroup;

        fn class_init(klass: &mut Self::Class) {
            klass.bind_template();
        }

        fn instance_init(obj: &glib::subclass::InitializingObject<Self>) {
            obj.init_template();
        }
    }

    impl ObjectImpl for LyricsSettingsWidget {
        fn constructed(&self) {
            self.parent_constructed();
            self.obj().bind_settings();
        }
    }

    impl WidgetImpl for LyricsSettingsWidget {}
    impl PreferencesGroupImpl for LyricsSettingsWidget {}
}

glib::wrapper! {
    pub struct LyricsSettingsWidget(ObjectSubclass<imp::LyricsSettingsWidget>)
        @extends gtk::Widget, libadwaita::PreferencesGroup,
        @implements gtk::Accessible, gtk::Buildable, gtk::ConstraintTarget;
}

impl Default for LyricsSettingsWidget {
    fn default() -> Self {
        Self::new()
    }
}

impl LyricsSettingsWidget {
    pub fn new() -> Self {
        glib::Object::new()
    }

    fn bind_settings(&self) {
        let settings = SettingsStore::new();
        let imp = self.imp();
        let adjustment = imp.text_size.adjustment();
        adjustment.set_value(f64::from(settings.uint(Setting::LyricsTextSize)));
        adjustment.connect_value_changed(clone!(
            #[strong]
            settings,
            move |adj| {
                let _ = settings.set_uint(Setting::LyricsTextSize, adj.value().round() as u32);
            }
        ));
        settings
            .bind(
                Setting::LyricsLineSpacing,
                &imp.line_spacing.adjustment(),
                "value",
            )
            .build();
        settings
            .bind(Setting::LyricsCentered, &*imp.centered, "active")
            .build();
    }
}
