// Dialog showing album release metadata (label, release date, track count,
// copyright). Opened via the info button on the album detail page.

use gtk::subclass::prelude::*;
use gtk::CompositeTemplate;
use libadwaita::prelude::ActionRowExt;
use libadwaita::subclass::prelude::*;

mod imp {

    use super::*;

    /// GObject subclass backed by the `release_details.blp` template.
    #[derive(Debug, Default, CompositeTemplate)]
    #[template(resource = "/dev/diegovsky/Riff/components/release_details.ui")]
    pub struct ReleaseDetailsDialog {
        #[template_child]
        pub album_artist: TemplateChild<libadwaita::WindowTitle>,

        #[template_child]
        pub label_row: TemplateChild<libadwaita::ActionRow>,

        #[template_child]
        pub release_row: TemplateChild<libadwaita::ActionRow>,

        #[template_child]
        pub tracks_row: TemplateChild<libadwaita::ActionRow>,

        #[template_child]
        pub copyright_row: TemplateChild<libadwaita::ActionRow>,
    }

    #[glib::object_subclass]
    impl ObjectSubclass for ReleaseDetailsDialog {
        const NAME: &'static str = "ReleaseDetailsDialog";
        type Type = super::ReleaseDetailsDialog;
        type ParentType = libadwaita::Dialog;

        fn class_init(klass: &mut Self::Class) {
            klass.bind_template();
        }

        fn instance_init(obj: &glib::subclass::InitializingObject<Self>) {
            obj.init_template();
        }
    }

    impl ObjectImpl for ReleaseDetailsDialog {}
    impl WidgetImpl for ReleaseDetailsDialog {}
    impl AdwDialogImpl for ReleaseDetailsDialog {}
}

glib::wrapper! {
    pub struct
    ReleaseDetailsDialog(ObjectSubclass<imp::ReleaseDetailsDialog>) @extends gtk::Widget, libadwaita::Dialog,
        @implements gtk::Accessible, gtk::Buildable, gtk::ConstraintTarget;
}

impl ReleaseDetailsDialog {
    pub fn new() -> Self {
        glib::Object::new()
    }

    /// Populate the dialog fields with album release metadata.
    #[allow(clippy::too_many_arguments)]
    pub fn set_details(
        &self,
        album: &str,
        artist: &str,
        label: &str,
        release_date: &str,
        track_count: usize,
        copyright: &str,
    ) {
        let widget = self.imp();

        widget.album_artist.set_title(album);
        widget.album_artist.set_subtitle(artist);

        widget.label_row.set_subtitle(label);
        widget.release_row.set_subtitle(release_date);
        widget.tracks_row.set_subtitle(&track_count.to_string());
        widget.copyright_row.set_subtitle(copyright);
    }
}
