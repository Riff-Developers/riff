//! Developer tools menu wiring (debug builds only).
//!
//! This holds the setup for the hidden "dev" menu button and all the switches
//! and buttons it contains. It is only compiled in debug builds and is kept out
//! of `App::add_ui_components` to keep that method focused on the real UI.

use futures::channel::mpsc::UnboundedSender;
use gtk::prelude::*;
use std::cell::RefCell;
use std::rc::Rc;

mod panel_sizes;

use super::components::track_ticker::EasterEgg;
use super::components::{soloist_failed_text, soloist_updating_text, LoginWindow, TrackTicker};
use super::player_events::soloist_error;
use super::state::{AppAction, AppModel};
use riff_audio_engine::pipewire_support::PipewireSupport;
use riff_playback::player::{soloist, Command, ThisComputer};

/// Wire up the dev tools menu and all of its controls.
///
/// Loads the dev menu from its own blueprint (`dev_tools.blp`), packs it into
/// the navigation panel header, and connects every dev widget to the app and player
/// senders. Called once during UI setup in debug builds.
pub fn wire_dev_tools(
    builder: &gtk::Builder,
    sender: &UnboundedSender<AppAction>,
    player_command_sender: &UnboundedSender<Command>,
    this_computer: &ThisComputer,
    model: &Rc<AppModel>,
    login_window: &LoginWindow,
) {
    // The dev menu lives in its own blueprint (src/app/dev_tools.blp) so the
    // dev-only markup stays out of window.blp. Load it here and pack it into
    // the navigation panel header, right after the search button.
    let dev_builder = gtk::Builder::from_resource("/dev/diegovsky/Riff/dev_tools.ui");
    let dev_menu: gtk::MenuButton = dev_builder.object("dev_menu").unwrap();
    let navigation_panel_header: libadwaita::HeaderBar =
        builder.object("navigation_panel_header").unwrap();
    navigation_panel_header.pack_start(&dev_menu);
    dev_menu.set_visible(true);
    follow_sign_in(&dev_menu, &navigation_panel_header, login_window);

    let display = gdk::Display::default().unwrap();

    // Force Skeleton: the skeleton override styles only take effect when
    // the window carries the `force-skeleton` class, so the provider can
    // be registered up front and the switch just toggles the class. No
    // restart required.
    let skeleton_provider = gtk::CssProvider::new();
    skeleton_provider.load_from_resource("/dev/diegovsky/Riff/skeleton_override.css");
    gtk::style_context_add_provider_for_display(
        &display,
        &skeleton_provider,
        gtk::STYLE_PROVIDER_PRIORITY_APPLICATION + 1,
    );

    let dev_skeleton_switch: gtk::Switch = dev_builder.object("dev_skeleton_switch").unwrap();
    let window: libadwaita::ApplicationWindow = builder.object("window").unwrap();
    dev_skeleton_switch.connect_state_set(move |_, active| {
        if active {
            window.add_css_class("force-skeleton");
        } else {
            window.remove_css_class("force-skeleton");
        }
        glib::Propagation::Proceed
    });

    // Debug CSS: alignment/rendering overlays. The provider applies its
    // styles globally, so it is added and removed on demand rather than
    // gated behind a class. No restart required.
    let debug_css_provider = gtk::CssProvider::new();
    debug_css_provider.load_from_resource("/dev/diegovsky/Riff/debug.css");
    let dev_debug_css_switch: gtk::Switch = dev_builder.object("dev_debug_css_switch").unwrap();
    let display_for_debug = display.clone();
    dev_debug_css_switch.connect_state_set(move |_, active| {
        if active {
            gtk::style_context_add_provider_for_display(
                &display_for_debug,
                &debug_css_provider,
                gtk::STYLE_PROVIDER_PRIORITY_APPLICATION,
            );
        } else {
            gtk::style_context_remove_provider_for_display(&display_for_debug, &debug_css_provider);
        }
        glib::Propagation::Proceed
    });

    // Panel Sizes: overlay each major panel's pixel dimensions.
    let dev_panel_sizes_switch: gtk::Switch = dev_builder.object("dev_panel_sizes_switch").unwrap();
    panel_sizes::wire(builder, &dev_panel_sizes_switch);

    let dev_offline_switch: gtk::Switch = dev_builder.object("dev_offline_switch").unwrap();
    let player_sender = player_command_sender.clone();
    dev_offline_switch.connect_state_set(move |_, active| {
        // Block real HTTP calls in the API client so browsing, search and
        // library requests fail as if there were no network. When toggled on,
        // also kill the librespot session to mirror a real network drop where
        // the TCP connection to the access point dies.
        //
        // The connection-lost banner is deliberately NOT raised here. It
        // appears as a side effect once an actual API request fails while
        // offline, and clears itself once a request succeeds again (see
        // dispatch_api_call), mirroring how a real outage is
        // detected rather than the switch poking the toast directly.
        riff_api::set_simulate_offline(active);
        if active {
            let _ = player_sender.unbounded_send(Command::DevKillSession);
        }
        glib::Propagation::Proceed
    });

    let dev_kill_player: gtk::Button = dev_builder.object("dev_kill_player").unwrap();
    let player_sender = player_command_sender.clone();
    dev_kill_player.connect_clicked(move |_| {
        let _ = player_sender.unbounded_send(Command::DevKillPlayer);
    });

    let dev_kill_session: gtk::Button = dev_builder.object("dev_kill_session").unwrap();
    let player_sender = player_command_sender.clone();
    dev_kill_session.connect_clicked(move |_| {
        let _ = player_sender.unbounded_send(Command::DevKillSession);
    });

    let dev_simulate_unavailable: gtk::Button =
        dev_builder.object("dev_simulate_unavailable").unwrap();
    let player_sender = player_command_sender.clone();
    dev_simulate_unavailable.connect_clicked(move |_| {
        let _ = player_sender.unbounded_send(Command::DevSimulateTrackUnavailable);
    });

    // Inject API Error: force every Spotify Web API request to fail with
    // the selected error. Uses toggle buttons instead of a DropDown to
    // avoid a GTK4 bug where a DropDown inside a Popover breaks the
    // popover's autohide grab (GNOME/gtk#5568).
    let error_buttons: [gtk::ToggleButton; 5] = [
        dev_builder.object("dev_error_off").unwrap(),
        dev_builder.object("dev_error_429").unwrap(),
        dev_builder.object("dev_error_401").unwrap(),
        dev_builder.object("dev_error_500").unwrap(),
        dev_builder.object("dev_error_nocontent").unwrap(),
    ];
    for (index, button) in error_buttons.iter().enumerate() {
        let idx = index as u8;
        button.connect_toggled(move |btn| {
            if btn.is_active() {
                riff_api::set_injected_error(idx);
            }
        });
    }

    // Expire OAuth Token: backdate the cached token and force a refresh.
    let dev_expire_token: gtk::Button = dev_builder.object("dev_expire_token").unwrap();
    let player_sender = player_command_sender.clone();
    dev_expire_token.connect_clicked(move |_| {
        let _ = player_sender.unbounded_send(Command::DevExpireToken);
    });

    // Test Toast: fire a notification so the toast overlay can be checked.
    let dev_test_toast: gtk::Button = dev_builder.object("dev_test_toast").unwrap();
    let app_sender = sender.clone();
    dev_test_toast.connect_clicked(move |_| {
        let _ = app_sender.unbounded_send(AppAction::ShowNotification(
            "Test toast notification".to_string(),
        ));
    });

    // Reload CSS: reload the stylesheets from their source files on disk
    // (not the bundled gresource copies) so style edits apply live. Providers
    // are created and registered at USER priority lazily on the first click,
    // so nothing is registered unless this tool is actually used, then reused
    // and reloaded in place on every subsequent click.
    let dev_reload_css: gtk::Button = dev_builder.object("dev_reload_css").unwrap();
    let css_sources: [&'static str; 7] = [
        concat!(env!("CARGO_MANIFEST_DIR"), "/src/app.css"),
        concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/src/app/components/pages/search/search.css"
        ),
        concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/src/app/components/widgets/card/card.css"
        ),
        concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/src/app/components/widgets/details_page/style.css"
        ),
        concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/src/app/components/widgets/track_list/track_row.css"
        ),
        concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/src/app/components/shell/playback/playback.css"
        ),
        concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/src/app/components/widgets/selection/selection_toolbar.css"
        ),
    ];
    let css_providers: RefCell<Vec<gtk::CssProvider>> = RefCell::new(Vec::new());
    let display_for_css = display.clone();
    dev_reload_css.connect_clicked(move |_| {
        let mut providers = css_providers.borrow_mut();
        // First click: create and register one provider per source file.
        if providers.is_empty() {
            for _ in css_sources.iter() {
                let provider = gtk::CssProvider::new();
                gtk::style_context_add_provider_for_display(
                    &display_for_css,
                    &provider,
                    gtk::STYLE_PROVIDER_PRIORITY_USER,
                );
                providers.push(provider);
            }
        }
        for (path, provider) in css_sources.iter().zip(providers.iter()) {
            provider.load_from_path(path);
        }
        info!("[dev] Reloaded CSS from source files");
    });

    // Dump State to Log: print a summary of the current app state.
    let dev_dump_state: gtk::Button = dev_builder.object("dev_dump_state").unwrap();
    let model_for_dump = Rc::clone(model);
    dev_dump_state.connect_clicked(move |_| {
        let state = model_for_dump.get_state();
        info!("==== APP STATE DUMP ====");
        info!("logged-in user: {:?}", state.session.user);
        info!("saved playlists: {}", state.library.playlists().len());
        info!(
            "browser screen: {:?} (history length {})",
            state.browser.current_screen(),
            state.browser.navigator().entries().len()
        );
        info!(
            "selection: enabled={} count={} context={:?}",
            state.selection.is_selection_enabled(),
            state.selection.count(),
            state.selection.context
        );
        // Summarise playback rather than `{:#?}`-printing the whole
        // state: the full Debug output includes every queued track's
        // metadata and the shuffle index, which for a large queue
        // builds a huge string on the main thread and freezes the UI.
        let playback = &state.playback;
        info!(
            "playback: playing={} shuffled={} repeat={:?} current_song={:?} queue_len={}",
            playback.is_playing(),
            playback.is_shuffled(),
            playback.repeat_mode(),
            playback.current_song_id(),
            playback.upcoming_keys().len()
        );
        info!("==== END STATE DUMP ====");
    });

    // Clear the persisted verified marker and re-arm DRM detection.
    let dev_reset_drm: gtk::Button = dev_builder.object("dev_reset_drm").unwrap();
    let player_sender = player_command_sender.clone();
    dev_reset_drm.connect_clicked(move |_| {
        let _ = player_sender.unbounded_send(Command::DevResetDrmVerification);
    });

    // Show the DRM dialog on demand.
    let dev_show_drm_dialog: gtk::Button = dev_builder.object("dev_show_drm_dialog").unwrap();
    let app_sender = sender.clone();
    dev_show_drm_dialog.connect_clicked(move |_| {
        let _ = app_sender.unbounded_send(AppAction::ShowDrmBlockedDialog);
    });

    wire_warnings(&dev_builder, sender);
    wire_easter_eggs(&dev_builder, builder);
    wire_soloist(&dev_builder, sender, this_computer);
}

fn wire_easter_eggs(dev_builder: &gtk::Builder, builder: &gtk::Builder) {
    let choice: gtk::DropDown = dev_builder.object("dev_egg_choice").unwrap();
    let names: Vec<String> = EasterEgg::EVERY
        .iter()
        .map(|egg| format!("{egg:?}"))
        .collect();
    let names: Vec<&str> = names.iter().map(String::as_str).collect();
    choice.set_model(Some(&gtk::StringList::new(&names)));
    let window: libadwaita::ApplicationWindow = builder.object("window").unwrap();
    let show: gtk::Button = dev_builder.object("dev_egg_show").unwrap();
    show.connect_clicked(move |_| {
        let Some(&egg) = EasterEgg::EVERY.get(choice.selected() as usize) else {
            return;
        };
        let mut queue = std::collections::VecDeque::from([window.clone().upcast::<gtk::Widget>()]);
        while let Some(widget) = queue.pop_front() {
            if let Some(ticker) = widget.downcast_ref::<TrackTicker>() {
                ticker.play_egg(egg);
                continue;
            }
            let mut child = widget.first_child();
            while let Some(next) = child {
                child = next.next_sibling();
                queue.push_back(next);
            }
        }
    });
}

fn wire_warnings(dev_builder: &gtk::Builder, sender: &UnboundedSender<AppAction>) {
    let warnings: Vec<(&str, AppAction)> = vec![
        (
            "Old PipeWire",
            AppAction::ShowAudioUnsupported(PipewireSupport::TooOld {
                version: "0.3.48".to_string(),
            }),
        ),
        (
            "No PipeWire",
            AppAction::ShowAudioUnsupported(PipewireSupport::Missing),
        ),
        (
            "No Audio Output",
            AppAction::ShowAudioUnsupported(PipewireSupport::NoAudioOutput),
        ),
    ];
    let choice: gtk::DropDown = dev_builder.object("dev_warning_choice").unwrap();
    let names: Vec<&str> = warnings.iter().map(|(name, _)| *name).collect();
    choice.set_model(Some(&gtk::StringList::new(&names)));
    let show: gtk::Button = dev_builder.object("dev_warning_show").unwrap();
    let app_sender = sender.clone();
    show.connect_clicked(move |_| {
        if let Some((_, action)) = warnings.get(choice.selected() as usize) {
            let _ = app_sender.unbounded_send(action.clone());
        }
    });
}

fn wire_soloist(
    dev_builder: &gtk::Builder,
    sender: &UnboundedSender<AppAction>,
    this_computer: &ThisComputer,
) {
    let button = |id: &str| -> gtk::Button { dev_builder.object(id).unwrap() };
    let soloist = this_computer.soloist();

    let check = soloist.clone();
    button("dev_soloist_check_update").connect_clicked(move |_| check.check_for_update());

    let out_of_date = soloist.clone();
    button("dev_soloist_out_of_date").connect_clicked(move |_| out_of_date.make_out_of_date());

    let kill = soloist.clone();
    button("dev_soloist_kill").connect_clicked(move |_| kill.kill());

    let block: gtk::Switch = dev_builder.object("dev_soloist_block_switch").unwrap();
    block.connect_state_set(|_, blocked| {
        warn!("[dev] Soloist downloads blocked: {blocked}");
        soloist::download::block_downloads(blocked);
        glib::Propagation::Proceed
    });

    type Text = fn() -> String;
    let toasts: [(&str, Text); 3] = [
        ("dev_soloist_toast_updating", soloist_updating_text),
        ("dev_soloist_toast_failed", soloist_failed_text),
        ("dev_soloist_toast_expires", || {
            soloist_error(&soloist::SoloistError::ExpiresSoon { days: 5 })
        }),
    ];
    for (id, text) in toasts {
        let app_sender = sender.clone();
        button(id).connect_clicked(move |_| {
            let _ = app_sender.unbounded_send(AppAction::ShowNotification(text()));
        });
    }
}

fn follow_sign_in(
    menu: &gtk::MenuButton,
    main_header: &libadwaita::HeaderBar,
    login_window: &LoginWindow,
) {
    let place = {
        let (menu, main_header) = (menu.clone(), main_header.clone());
        let login_header = login_window.header();
        move |signing_in: bool| {
            let to = if signing_in {
                &login_header
            } else {
                &main_header
            };
            if menu.is_ancestor(to) {
                return;
            }
            menu.popdown();
            for from in [&main_header, &login_header] {
                if menu.is_ancestor(from) {
                    from.remove(&menu);
                }
            }
            if signing_in {
                to.pack_end(&menu);
            } else {
                to.pack_start(&menu);
            }
        }
    };
    place(login_window.is_visible());
    login_window.connect_visible_notify(move |window| place(window.is_visible()));
}
