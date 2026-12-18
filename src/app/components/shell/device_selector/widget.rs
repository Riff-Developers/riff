use std::cell::RefCell;

use crate::app::components::labels;
use crate::app::models::{Device as ConnectDevice, DeviceKind};
use crate::app::state::{DeviceEntry, DeviceList};
use gettextrs::gettext;
use gtk::prelude::*;
use gtk::subclass::prelude::*;
use gtk::CompositeTemplate;

mod imp {

    use super::*;

    #[derive(Debug, Default, CompositeTemplate)]
    #[template(resource = "/dev/diegovsky/Riff/components/device_selector.ui")]
    pub struct DeviceSelectorWidget {
        #[template_child]
        pub popover: TemplateChild<gtk::Popover>,

        #[template_child]
        pub current_icon: TemplateChild<gtk::Image>,

        #[template_child]
        pub current_name: TemplateChild<gtk::Label>,

        #[template_child]
        pub current_subtitle: TemplateChild<gtk::Label>,

        #[template_child]
        pub devices_list: TemplateChild<gtk::ListBox>,

        #[template_child]
        pub empty_label: TemplateChild<gtk::Label>,

        #[template_child]
        pub spinner: TemplateChild<gtk::Spinner>,

        pub row_targets: RefCell<Vec<Option<String>>>,
    }

    #[glib::object_subclass]
    impl ObjectSubclass for DeviceSelectorWidget {
        const NAME: &'static str = "DeviceSelectorWidget";
        type Type = super::DeviceSelectorWidget;
        type ParentType = gtk::Button;

        fn class_init(klass: &mut Self::Class) {
            Self::bind_template(klass);
        }

        fn instance_init(obj: &glib::subclass::InitializingObject<Self>) {
            obj.init_template();
        }
    }

    impl ObjectImpl for DeviceSelectorWidget {
        fn constructed(&self) {
            self.parent_constructed();

            let popover: &gtk::Popover = &self.popover;
            popover.set_parent(&*self.obj());
            popover.set_autohide(true);

            self.obj().connect_clicked(clone!(
                #[weak]
                popover,
                move |_| popover.popup()
            ));
        }

        fn dispose(&self) {
            self.popover.unparent();
        }
    }

    impl WidgetImpl for DeviceSelectorWidget {
        fn size_allocate(&self, width: i32, height: i32, baseline: i32) {
            self.parent_size_allocate(width, height, baseline);
            self.popover.present();
        }
    }

    impl ButtonImpl for DeviceSelectorWidget {}
}

glib::wrapper! {
    pub struct DeviceSelectorWidget(ObjectSubclass<imp::DeviceSelectorWidget>) @extends gtk::Widget, gtk::Button,
        @implements gtk::Accessible, gtk::Actionable, gtk::Buildable, gtk::ConstraintTarget;
}

fn icon_for(kind: DeviceKind) -> &'static str {
    match kind {
        DeviceKind::Phone => "phone-symbolic",
        DeviceKind::Computer => "computer-symbolic",
        DeviceKind::Speaker => "speaker-front-symbolic",
        DeviceKind::Tv => "tv-symbolic",
        DeviceKind::Other => "audio-x-generic-symbolic",
    }
}

fn device_icon(device: &ConnectDevice) -> &'static str {
    if device.output.is_some() {
        "speaker-front-symbolic"
    } else {
        icon_for(device.kind)
    }
}

fn device_subtitle(device: &ConnectDevice) -> String {
    device
        .output
        .as_ref()
        .and_then(|output| output.label.clone())
        .unwrap_or_else(|| kind_label(device.kind))
}

fn kind_label(kind: DeviceKind) -> String {
    match kind {
        DeviceKind::Phone => gettext("Phone"),
        DeviceKind::Computer => gettext("Computer"),
        DeviceKind::Speaker => gettext("Speaker"),
        DeviceKind::Tv => gettext("TV"),
        DeviceKind::Other => gettext("Device"),
    }
}

fn device_row(entry: &DeviceEntry) -> gtk::ListBoxRow {
    let (icon, label) = match entry {
        DeviceEntry::ThisDevice => ("computer-symbolic", gettext("This Device")),
        DeviceEntry::Other(device) => (device_icon(device), device.label.clone()),
    };
    let content = gtk::Box::builder()
        .spacing(12)
        .margin_top(9)
        .margin_bottom(9)
        .margin_start(12)
        .margin_end(12)
        .build();
    content.append(&gtk::Image::from_icon_name(icon));
    content.append(
        &gtk::Label::builder()
            .label(&label)
            .xalign(0.0)
            .hexpand(true)
            .ellipsize(gtk::pango::EllipsizeMode::End)
            .build(),
    );
    gtk::ListBoxRow::builder()
        .child(&content)
        .activatable(true)
        .build()
}

impl DeviceSelectorWidget {
    pub fn set_popover_position(&self, position: gtk::PositionType) {
        self.imp().popover.set_position(position);
    }

    pub fn connect_switch_device<F>(&self, f: F)
    where
        F: Fn(Option<String>) + 'static,
    {
        self.imp().devices_list.connect_row_activated(clone!(
            #[weak(rename_to = this)]
            self,
            move |_, row| {
                let target = this
                    .imp()
                    .row_targets
                    .borrow()
                    .get(row.index() as usize)
                    .cloned();
                if let Some(target) = target {
                    this.imp().popover.popdown();
                    f(target);
                }
            }
        ));
    }

    pub fn update(&self, list: &DeviceList) {
        let widget = self.imp();
        widget.spinner.set_visible(!list.online);
        widget.spinner.set_spinning(!list.online);

        let (icon, name, subtitle) = match &list.current {
            DeviceEntry::ThisDevice => ("computer-symbolic", gettext("This Device"), None),
            DeviceEntry::Other(device) => (
                device_icon(device),
                device.label.clone(),
                Some(device_subtitle(device)),
            ),
        };
        widget.current_icon.set_icon_name(Some(icon));
        widget.current_name.set_label(&name);
        widget.current_subtitle.set_visible(subtitle.is_some());
        widget
            .current_subtitle
            .set_label(subtitle.as_deref().unwrap_or_default());

        self.set_icon_name(icon);
        if subtitle.is_some() {
            self.add_css_class("accent");
            // translators: Tooltip of the device button while another device plays. {} is its name.
            let tooltip = labels::fill(gettext("Playing on {}"), &[&name]);
            self.set_tooltip_text(Some(&tooltip));
        } else {
            self.remove_css_class("accent");
            self.set_tooltip_text(Some(&gettext("Connect to a Device")));
        }

        widget.devices_list.remove_all();
        let mut targets = Vec::with_capacity(list.others.len());
        for entry in &list.others {
            widget.devices_list.append(&device_row(entry));
            targets.push(match entry {
                DeviceEntry::ThisDevice => None,
                DeviceEntry::Other(device) => Some(device.id.clone()),
            });
        }
        widget.row_targets.replace(targets);
        let empty = list.others.is_empty();
        widget.devices_list.set_visible(!empty);
        widget.empty_label.set_visible(empty);
    }
}
