use gettextrs::gettext;
use gtk::prelude::*;
use gtk::subclass::prelude::*;
use gtk::{glib, CompositeTemplate};
use libadwaita::prelude::*;
use libadwaita::subclass::prelude::*;

use crate::app::components::labels;
use crate::app::state::Details;

const LYRICS: &str = "lyrics";
const QUEUE: &str = "queue";

mod imp {
    use super::*;

    #[derive(Debug, Default, CompositeTemplate)]
    #[template(resource = "/dev/diegovsky/Riff/components/utility_panel.ui")]
    pub struct UtilityPanelWidget {
        #[template_child]
        pub resize_handle: TemplateChild<gtk::Box>,
        #[template_child]
        pub pages: TemplateChild<libadwaita::ViewStack>,
        #[template_child]
        pub lyrics: TemplateChild<libadwaita::Bin>,
        #[template_child]
        pub queue: TemplateChild<libadwaita::Bin>,
        #[template_child]
        pub header: TemplateChild<libadwaita::HeaderBar>,
        #[template_child]
        pub selection_header: TemplateChild<libadwaita::HeaderBar>,
        #[template_child]
        pub selection_title: TemplateChild<libadwaita::WindowTitle>,
        #[template_child]
        pub selection_cancel: TemplateChild<gtk::Button>,
        #[template_child]
        pub select_all: TemplateChild<gtk::Button>,
    }

    #[glib::object_subclass]
    impl ObjectSubclass for UtilityPanelWidget {
        const NAME: &'static str = "UtilityPanelWidget";
        type Type = super::UtilityPanelWidget;
        type ParentType = libadwaita::Bin;

        fn class_init(klass: &mut Self::Class) {
            klass.bind_template();
        }

        fn instance_init(obj: &glib::subclass::InitializingObject<Self>) {
            obj.init_template();
        }
    }

    impl ObjectImpl for UtilityPanelWidget {
        fn constructed(&self) {
            self.parent_constructed();
            self.obj().show_details(Details::Queue);
        }
    }
    impl WidgetImpl for UtilityPanelWidget {}
    impl BinImpl for UtilityPanelWidget {}
}

glib::wrapper! {
    pub struct UtilityPanelWidget(ObjectSubclass<imp::UtilityPanelWidget>)
        @extends gtk::Widget, libadwaita::Bin,
        @implements gtk::Accessible, gtk::Buildable, gtk::ConstraintTarget;
}

impl UtilityPanelWidget {
    pub fn resize_handle(&self) -> &gtk::Box {
        &self.imp().resize_handle
    }

    pub fn set_content(&self, lyrics: Option<&gtk::Widget>, queue: Option<&gtk::Widget>) {
        let imp = self.imp();
        imp.lyrics.set_child(lyrics);
        imp.queue.set_child(queue);
    }

    pub fn details(&self) -> Details {
        if self.imp().pages.visible_child_name().as_deref() == Some(LYRICS) {
            Details::Lyrics
        } else {
            Details::Queue
        }
    }

    pub fn show_details(&self, details: Details) {
        self.imp().pages.set_visible_child_name(match details {
            Details::Lyrics => LYRICS,
            Details::Queue => QUEUE,
        });
    }

    pub fn connect_details_notify<F: Fn() + 'static>(&self, f: F) {
        self.imp()
            .pages
            .connect_visible_child_name_notify(move |_| f());
    }

    pub fn connect_selection_cancel<F: Fn() + 'static>(&self, f: F) {
        self.imp().selection_cancel.connect_clicked(move |_| f());
    }

    pub fn connect_select_all<F: Fn() + 'static>(&self, f: F) {
        self.imp().select_all.connect_clicked(move |_| f());
    }

    pub fn set_selection(&self, selected: Option<usize>, all_selected: bool) {
        let imp = self.imp();
        imp.header.set_visible(selected.is_none());
        imp.selection_header.set_visible(selected.is_some());
        let Some(count) = selected else {
            return;
        };
        imp.selection_title
            .set_title(&labels::n_tracks_selected_label(count));
        imp.select_all.set_label(&if all_selected {
            // translators: Button label. Deselects all songs, once they are all selected.
            gettext("Deselect All")
        } else {
            // translators: Button label. Selects all visible songs.
            gettext("Select All")
        });
    }
}

pub fn expose_widgets() {
    UtilityPanelWidget::static_type();
}
