use gettextrs::gettext;
use gtk::prelude::*;
use gtk::subclass::prelude::*;
use gtk::{glib, CompositeTemplate};

use crate::app::models::RepeatMode;

mod imp {

    use std::cell::RefCell;

    use super::*;

    #[derive(Debug, Default, CompositeTemplate)]
    #[template(resource = "/dev/diegovsky/Riff/components/playback_controls.ui")]
    pub struct PlaybackControlsWidget {
        #[template_child]
        pub play_pause: TemplateChild<gtk::Button>,

        #[template_child]
        pub next: TemplateChild<gtk::Button>,

        #[template_child]
        pub prev: TemplateChild<gtk::Button>,

        #[template_child]
        pub shuffle: TemplateChild<gtk::ToggleButton>,

        #[template_child]
        pub repeat: TemplateChild<gtk::ToggleButton>,

        pub shuffle_signal: RefCell<Option<glib::SignalHandlerId>>,
    }

    #[glib::object_subclass]
    impl ObjectSubclass for PlaybackControlsWidget {
        const NAME: &'static str = "PlaybackControlsWidget";
        type Type = super::PlaybackControlsWidget;
        type ParentType = gtk::Box;

        fn class_init(klass: &mut Self::Class) {
            klass.bind_template();
        }

        fn instance_init(obj: &glib::subclass::InitializingObject<Self>) {
            obj.init_template();
        }
    }

    impl ObjectImpl for PlaybackControlsWidget {}
    impl WidgetImpl for PlaybackControlsWidget {}
    impl BoxImpl for PlaybackControlsWidget {}
}

glib::wrapper! {
    pub struct PlaybackControlsWidget(ObjectSubclass<imp::PlaybackControlsWidget>) @extends gtk::Widget, gtk::Box,
        @implements gtk::Accessible, gtk::Buildable, gtk::ConstraintTarget, gtk::Orientable;
}

impl PlaybackControlsWidget {
    pub fn set_playing(&self, is_playing: bool) {
        let playback_icon = if is_playing {
            "media-playback-pause-symbolic"
        } else {
            "media-playback-start-symbolic"
        };

        let translated_tooltip = if is_playing {
            gettext("Pause")
        } else {
            gettext("Play")
        };
        let tooltip_text = Some(translated_tooltip.as_str());

        let playback_control = self.imp();
        playback_control.play_pause.set_icon_name(playback_icon);
        playback_control.play_pause.set_tooltip_text(tooltip_text);
    }

    pub fn set_shuffled(&self, shuffled: bool) {
        let shuffle = &*self.imp().shuffle;
        shuffle.set_active(shuffled);
        shuffle.set_tooltip_text(Some(&if shuffled {
            // translators: Tooltip of the shuffle button while shuffle is on; clicking it turns shuffle off.
            gettext("Shuffle Off")
        } else {
            // translators: Tooltip of the shuffle button while shuffle is off; clicking it turns shuffle on.
            gettext("Shuffle On")
        }));
    }

    pub fn set_repeat_mode(&self, mode: RepeatMode) {
        let (icon, tooltip) = match mode {
            RepeatMode::Off => (
                "media-playlist-repeat-symbolic",
                // translators: Tooltip of the repeat button while repeat is off; clicking it repeats the whole album, playlist or queue.
                gettext("Repeat All"),
            ),
            RepeatMode::Context => (
                "media-playlist-repeat-symbolic",
                // translators: Tooltip of the repeat button while repeating everything; clicking it repeats only the current track.
                gettext("Repeat Current Track"),
            ),
            RepeatMode::Track => (
                "media-playlist-repeat-song-symbolic",
                // translators: Tooltip of the repeat button while repeating the current track; clicking it turns repeat off.
                gettext("Repeat Off"),
            ),
        };

        let repeat = &*self.imp().repeat;
        repeat.set_icon_name(icon);
        repeat.set_tooltip_text(Some(&tooltip));
        repeat.set_active(mode != RepeatMode::Off);
    }

    pub fn connect_play_pause<F>(&self, f: F)
    where
        F: Fn() + 'static,
    {
        self.imp().play_pause.connect_clicked(move |_| f());
    }

    pub fn connect_prev<F>(&self, f: F)
    where
        F: Fn() + 'static,
    {
        self.imp().prev.connect_clicked(move |_| f());
    }

    pub fn connect_next<F>(&self, f: F)
    where
        F: Fn() + 'static,
    {
        self.imp().next.connect_clicked(move |_| f());
    }

    pub fn connect_shuffle<F>(&self, f: F)
    where
        F: Fn() + 'static,
    {
        self.imp().shuffle.connect_clicked(move |_| f());
    }

    pub fn connect_repeat<F>(&self, f: F)
    where
        F: Fn() + 'static,
    {
        self.imp().repeat.connect_clicked(move |_| f());
    }
}
