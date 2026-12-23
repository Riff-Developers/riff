use std::sync::Arc;

use gtk::prelude::*;
use gtk::subclass::prelude::*;
use gtk::CompositeTemplate;
use riff_api::ApiService;
use riff_config::feature_flag::{is_enabled, FeatureFlag};

use super::{NavigationPanelDestination, NavigationPanelItem};
use crate::app::components::utils::{decode_px, set_css_class};
use crate::app::components::PlaybackIndicator;
use riff_core::load;

const COVER_SIZE: i32 = 40;

impl NavigationPanelRow {
    pub fn new(item: NavigationPanelItem) -> Self {
        glib::Object::builder().property("item", item).build()
    }

    pub fn load_cover(&self, api: Arc<ApiService>) {
        if !is_enabled(FeatureFlag::SidebarVisuals) {
            return;
        }
        let item = self.item();
        if !item.media_row() || item.skeleton() {
            return;
        }
        let Some(url) = item.image() else {
            return;
        };
        let weak = self.downgrade();
        let size = decode_px(COVER_SIZE);
        let tag = load::visible();
        glib::MainContext::default().spawn_local_with_priority(
            glib::Priority::DEFAULT_IDLE,
            async move {
                let texture = api.load_image(&url, size, size, tag).await;
                let Some(this) = weak.upgrade() else {
                    return;
                };
                if this.item().skeleton() {
                    return;
                }
                if let Some(texture) = texture {
                    let imp = this.imp();
                    imp.cover_image.set_paintable(Some(&texture));
                    imp.cover_image.set_visible(true);
                    imp.cover_placeholder.set_visible(false);
                }
            },
        );
    }
}

mod imp {
    use super::*;
    use glib::Properties;
    use std::cell::RefCell;

    #[derive(Debug, CompositeTemplate, Properties)]
    #[template(resource = "/dev/diegovsky/Riff/navigation_panel/navigation_panel_row.ui")]
    #[properties(wrapper_type = super::NavigationPanelRow)]
    pub struct NavigationPanelRow {
        #[template_child]
        pub cover_overlay: TemplateChild<gtk::Overlay>,

        #[template_child]
        pub cover_placeholder: TemplateChild<gtk::Image>,

        #[template_child]
        pub cover_image: TemplateChild<gtk::Picture>,

        #[template_child]
        pub icon: TemplateChild<gtk::Image>,

        #[template_child]
        pub now_playing_icon: TemplateChild<gtk::Overlay>,

        #[template_child]
        pub playing_indicator: TemplateChild<gtk::Image>,

        #[template_child]
        pub title: TemplateChild<gtk::Label>,

        #[template_child]
        pub subtitle: TemplateChild<gtk::Label>,

        #[property(get, set = Self::set_item)]
        pub item: RefCell<NavigationPanelItem>,
    }

    impl NavigationPanelRow {
        fn set_item(&self, item: NavigationPanelItem) {
            let obj = self.obj();
            if item.skeleton() {
                obj.add_css_class("skeleton");
                obj.remove_css_class("sidebar-row-visual");
                obj.set_activatable(false);
                obj.set_selectable(false);
                self.cover_overlay.set_visible(false);
                self.icon.set_visible(false);
                self.now_playing_icon.set_visible(false);
                self.title.set_text(" ");
                self.subtitle.set_visible(false);
                obj.set_tooltip_text(None);
                self.item.replace(item);
                return;
            }

            obj.remove_css_class("skeleton");
            self.title.set_text(item.title().as_str());
            obj.set_tooltip_text(Some(item.title().as_str()));

            let visuals_enabled = is_enabled(FeatureFlag::SidebarVisuals);
            set_css_class(obj.as_ref(), "sidebar-row-visual", visuals_enabled);

            let now_playing = matches!(
                item.destination(),
                Some(NavigationPanelDestination::NowPlaying)
            );
            if visuals_enabled && item.media_row() {
                self.icon.set_visible(false);
                self.now_playing_icon.set_visible(false);
                self.cover_overlay.set_visible(true);
                self.cover_image.set_visible(false);
                self.cover_image.set_paintable(None::<&gdk::Paintable>);
                self.cover_placeholder.set_visible(true);
                self.cover_placeholder.set_icon_name(item.icon());

                let sub = item.subtitle();
                self.subtitle.set_text(&sub);
                self.subtitle.set_visible(!sub.is_empty());
            } else {
                self.cover_overlay.set_visible(false);
                self.icon.set_icon_name(item.icon());
                self.icon.set_visible(!now_playing);
                self.now_playing_icon.set_visible(now_playing);
                self.subtitle.set_visible(false);
            }

            self.item.replace(item);
        }
    }

    #[glib::object_subclass]
    impl ObjectSubclass for NavigationPanelRow {
        const NAME: &'static str = "NavigationPanelRow";
        type Type = super::NavigationPanelRow;
        type ParentType = gtk::ListBoxRow;

        fn class_init(klass: &mut Self::Class) {
            klass.bind_template();
        }

        fn instance_init(obj: &glib::subclass::InitializingObject<Self>) {
            obj.init_template();
        }

        fn new() -> Self {
            Self {
                cover_overlay: Default::default(),
                cover_placeholder: Default::default(),
                cover_image: Default::default(),
                icon: Default::default(),
                now_playing_icon: Default::default(),
                playing_indicator: Default::default(),
                title: Default::default(),
                subtitle: Default::default(),
                item: RefCell::new(glib::Object::new()),
            }
        }
    }

    #[glib::derived_properties]
    impl ObjectImpl for NavigationPanelRow {
        fn constructed(&self) {
            self.parent_constructed();
            PlaybackIndicator::show(&self.playing_indicator, true);
        }
    }
    impl WidgetImpl for NavigationPanelRow {}
    impl ListBoxRowImpl for NavigationPanelRow {}
}

glib::wrapper! {
    pub struct NavigationPanelRow(ObjectSubclass<imp::NavigationPanelRow>) @extends gtk::Widget, gtk::ListBoxRow,
        @implements gtk::Accessible, gtk::Actionable, gtk::Buildable, gtk::ConstraintTarget;
}
