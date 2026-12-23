use gettextrs::gettext;
use gtk::prelude::*;
use libadwaita::prelude::*;
use std::cell::RefCell;
use std::rc::Rc;

use super::{
    context_menu::build_context_menu, navigation_panel_row::NavigationPanelRow,
    NavigationPanelDestination, NavigationPanelItem, NavigationPanelModel, LIBRARY_SECTION,
    PINNED_SECTION, SAVED_PLAYLISTS_SECTION, SKELETON_ITEM,
};
use crate::app::components::utils::set_css_class;
use crate::app::components::{PlaybackIndicator, PlaylistDialog};
use crate::app::state::{HomePage, LibraryFields, PlaybackFields, Route, Transition};
use crate::app::{AppEvent, Component, EventListener};
use riff_config::Setting;

pub struct NavigationPanel {
    listbox: gtk::ListBox,
    list_store: gio::ListStore,
    model: Rc<NavigationPanelModel>,
    _context_menu: gtk::PopoverMenu,
    num_fixed_entries: u32,
}

impl NavigationPanel {
    pub fn new(listbox: gtk::ListBox, model: Rc<NavigationPanelModel>) -> Self {
        let list_store = gio::ListStore::new::<NavigationPanelItem>();

        list_store.append(&NavigationPanelItem::from_destination(
            NavigationPanelDestination::NowPlaying,
        ));
        list_store.append(&NavigationPanelItem::from_destination(
            NavigationPanelDestination::SavedArtists,
        ));
        list_store.append(&NavigationPanelItem::from_destination(
            NavigationPanelDestination::Library,
        ));
        list_store.append(&NavigationPanelItem::from_destination(
            NavigationPanelDestination::SavedPlaylists,
        ));
        list_store.append(&NavigationPanelItem::from_destination(
            NavigationPanelDestination::SavedTracks,
        ));
        list_store.append(&NavigationPanelItem::playlists_section());

        let weak_model = Rc::downgrade(&model);
        let active_drag_id: Rc<RefCell<Option<String>>> = Default::default();
        listbox.bind_model(
            Some(&list_store),
            clone!(
                #[strong]
                active_drag_id,
                move |obj| {
                    let item = obj.downcast_ref::<NavigationPanelItem>().unwrap();
                    if item.navigatable() {
                        Self::make_navigatable(item, weak_model.upgrade().as_ref(), &active_drag_id)
                    } else {
                        match item.id().as_str() {
                            SAVED_PLAYLISTS_SECTION => {
                                Self::make_section_label(item, weak_model.upgrade().as_ref())
                            }
                            PINNED_SECTION | LIBRARY_SECTION => {
                                Self::make_section_label(item, None)
                            }
                            SKELETON_ITEM => NavigationPanelRow::new(item.clone()).upcast(),
                            _ => unimplemented!(),
                        }
                    }
                }
            ),
        );

        listbox.connect_row_activated(clone!(
            #[weak]
            model,
            move |listbox, row| {
                if let Some(row) = row.downcast_ref::<NavigationPanelRow>() {
                    if let Some(dest) = row.item().destination() {
                        let split = listbox
                            .ancestor(libadwaita::OverlaySplitView::static_type())
                            .and_downcast::<libadwaita::OverlaySplitView>();
                        if let Some(split) = split.filter(|s| s.is_collapsed()) {
                            split.set_show_sidebar(false);
                        }
                        model.navigate(dest);
                    }
                }
            }
        ));

        let context_menu = gtk::PopoverMenu::from_model(None::<&gio::MenuModel>);
        let navigation_panel_box = listbox
            .ancestor(gtk::ScrolledWindow::static_type())
            .and_then(|sw| sw.parent())
            .and_downcast::<gtk::Box>()
            .unwrap();
        context_menu.set_parent(&navigation_panel_box);
        context_menu.set_has_arrow(false);

        let context_row: Rc<RefCell<Option<NavigationPanelRow>>> = Default::default();

        context_menu.connect_closed(clone!(
            #[strong]
            context_row,
            move |_| {
                if let Some(row) = context_row.borrow_mut().take() {
                    row.unset_state_flags(gtk::StateFlags::SELECTED);
                }
            }
        ));

        let show_context_menu = clone!(
            #[weak]
            listbox,
            #[weak]
            model,
            #[weak]
            context_menu,
            #[strong]
            context_row,
            move |x: f64, y: f64| {
                let Some(row) = listbox.row_at_y(y as i32) else {
                    return;
                };
                let Some(row) = row.downcast_ref::<NavigationPanelRow>() else {
                    return;
                };
                let Some((prefix, actions, menu)) = row
                    .item()
                    .destination()
                    .and_then(|destination| build_context_menu(&destination, &model))
                else {
                    return;
                };

                row.set_state_flags(gtk::StateFlags::SELECTED, false);
                context_row.replace(Some(row.clone()));

                context_menu.insert_action_group(prefix, Some(&actions));
                context_menu.set_menu_model(Some(&menu));

                let popover_parent = context_menu.parent().unwrap();
                let translated = listbox
                    .compute_point(
                        &popover_parent,
                        &gtk::graphene::Point::new(x as f32, y as f32),
                    )
                    .unwrap_or_else(|| gtk::graphene::Point::new(x as f32, y as f32));
                let rect = gdk::Rectangle::new(translated.x() as i32, translated.y() as i32, 1, 1);
                context_menu.set_pointing_to(Some(&rect));
                context_menu.popup();
            }
        );

        let right_click = gtk::GestureClick::new();
        right_click.set_button(3);
        right_click.connect_pressed(clone!(
            #[strong]
            show_context_menu,
            move |_, _, x, y| {
                show_context_menu(x, y);
            }
        ));
        listbox.add_controller(right_click);

        let long_press = gtk::GestureLongPress::new();
        long_press.set_touch_only(false);
        long_press.connect_pressed(clone!(
            #[strong]
            show_context_menu,
            move |_, x, y| {
                show_context_menu(x, y);
            }
        ));
        listbox.add_controller(long_press);

        let num_fixed_entries = list_store.n_items();

        model.apply_navigation_panel_items(&list_store, num_fixed_entries);

        let panel = Self {
            listbox,
            list_store,
            model,
            _context_menu: context_menu,
            num_fixed_entries,
        };
        panel.update_playing();
        panel
    }

    fn make_navigatable(
        item: &NavigationPanelItem,
        model: Option<&Rc<NavigationPanelModel>>,
        active_drag_id: &Rc<RefCell<Option<String>>>,
    ) -> gtk::Widget {
        let row = NavigationPanelRow::new(item.clone());
        row.set_selectable(false);
        if let Some(model) = model {
            row.load_cover(model.api());
        }

        if item.reorderable() {
            if let Some(model) = model {
                Self::attach_playlist_dnd(
                    &row,
                    item.property::<String>("data"),
                    model,
                    active_drag_id,
                );
            }
        }

        row.upcast()
    }

    fn attach_playlist_dnd(
        row: &NavigationPanelRow,
        playlist_id: String,
        model: &Rc<NavigationPanelModel>,
        active_drag_id: &Rc<RefCell<Option<String>>>,
    ) {
        let drag_hotspot = Rc::new(std::cell::Cell::new((0, 0)));
        let drag_source = gtk::DragSource::new();
        drag_source.set_actions(gdk::DragAction::MOVE);
        let drag_id = playlist_id.clone();
        drag_source.connect_prepare(clone!(
            #[strong]
            drag_hotspot,
            #[strong]
            active_drag_id,
            move |_, x, y| {
                drag_hotspot.set((x as i32, y as i32));
                active_drag_id.replace(Some(drag_id.clone()));
                Some(gdk::ContentProvider::for_value(&drag_id.to_value()))
            }
        ));
        drag_source.connect_drag_begin(clone!(
            #[weak]
            row,
            #[strong]
            drag_hotspot,
            move |source, _| {
                row.add_css_class("dragging");
                let paintable = gtk::WidgetPaintable::new(Some(&row));
                let (hx, hy) = drag_hotspot.get();
                source.set_icon(Some(&paintable), hx, hy);
            }
        ));
        drag_source.connect_drag_end(clone!(
            #[weak]
            row,
            #[strong]
            active_drag_id,
            move |_, _, _| {
                row.remove_css_class("dragging");
                active_drag_id.borrow_mut().take();
            }
        ));
        row.add_controller(drag_source);

        let drop_target = gtk::DropTarget::new(String::static_type(), gdk::DragAction::MOVE);
        let insert_after = Rc::new(std::cell::Cell::new(false));
        let target_id = playlist_id.clone();
        drop_target.connect_motion(clone!(
            #[weak]
            row,
            #[strong]
            insert_after,
            #[strong]
            active_drag_id,
            #[upgrade_or]
            gdk::DragAction::empty(),
            move |_, _, y| {
                if active_drag_id.borrow().as_deref() == Some(target_id.as_str()) {
                    row.remove_css_class("drop-before");
                    row.remove_css_class("drop-after");
                    return gdk::DragAction::empty();
                }
                let after = y >= (row.height() as f64) / 2.0;
                insert_after.set(after);
                set_css_class(&row, "drop-after", after);
                set_css_class(&row, "drop-before", !after);
                gdk::DragAction::MOVE
            }
        ));
        drop_target.connect_leave(clone!(
            #[weak]
            row,
            move |_| {
                row.remove_css_class("drop-before");
                row.remove_css_class("drop-after");
            }
        ));
        drop_target.connect_drop(clone!(
            #[weak]
            row,
            #[weak]
            model,
            #[strong]
            insert_after,
            #[upgrade_or]
            false,
            move |_, value, _, _| {
                row.remove_css_class("drop-before");
                row.remove_css_class("drop-after");
                let Ok(dragged_id) = value.get::<String>() else {
                    return false;
                };
                model.move_playlist(&dragged_id, &playlist_id, insert_after.get())
            }
        ));
        row.add_controller(drop_target);
    }

    fn make_section_label(
        item: &NavigationPanelItem,
        create_playlist: Option<&Rc<NavigationPanelModel>>,
    ) -> gtk::Widget {
        let label = gtk::Label::builder()
            .label(item.title())
            .xalign(0.0)
            .hexpand(true)
            .valign(gtk::Align::Center)
            .ellipsize(gtk::pango::EllipsizeMode::End)
            .build();
        let content = gtk::Box::new(gtk::Orientation::Horizontal, 6);
        content.append(&label);

        if let Some(model) = create_playlist {
            let button = gtk::Button::builder()
                .icon_name("list-add-symbolic")
                .tooltip_text(gettext("New Playlist"))
                .valign(gtk::Align::Center)
                .build();
            button.add_css_class("flat");
            button.add_css_class("dim-label");
            button.connect_clicked(clone!(
                #[weak]
                model,
                move |button| {
                    let dialog = PlaylistDialog::new();
                    dialog.connect_save(clone!(
                        #[weak]
                        model,
                        #[upgrade_or_else]
                        || tokio::sync::oneshot::channel().1,
                        move |playlist| model.create_new_playlist(playlist)
                    ));
                    dialog.present(Some(button));
                }
            ));
            content.append(&button);
        }

        let row = gtk::ListBoxRow::builder()
            .activatable(false)
            .selectable(false)
            .focusable(false)
            .sensitive(create_playlist.is_some())
            .child(&content)
            .build();
        row.add_css_class("navigation-section");
        row.upcast()
    }

    fn update_playing(&self) {
        let playing = self.model.is_playing();
        if playing {
            self.listbox.remove_css_class("now-playing--idle");
        } else {
            self.listbox.add_css_class("now-playing--idle");
        }
        PlaybackIndicator::set_playing(playing);
    }

    fn select_home_page(&self, page: HomePage) {
        let index = (0..self.list_store.n_items()).find(|&i| {
            self.list_store
                .item(i)
                .and_downcast::<NavigationPanelItem>()
                .and_then(|item| item.destination())
                .and_then(|dest| dest.home_page())
                == Some(page)
        });
        let row = index.and_then(|i| self.listbox.row_at_index(i as i32));
        if let Some(row) = row {
            self.listbox.select_row(Some(&row));
        }
    }

    fn update_playlists_in_navigation_panel(&self) {
        self.model
            .apply_navigation_panel_items(&self.list_store, self.num_fixed_entries);
    }
}

impl Component for NavigationPanel {
    fn get_root_widget(&self) -> &gtk::Widget {
        self.listbox.upcast_ref()
    }
}

impl EventListener for NavigationPanel {
    fn on_event(&mut self, event: &AppEvent) {
        if event.library_changed(LibraryFields::PLAYLISTS) {
            self.model.prune_stale_layout();
        }
        if event.library_changed(LibraryFields::PLAYLISTS | LibraryFields::PINS)
            || event.settings().is_some_and(|s| {
                s.changed.contains(Setting::FeatureSidebarOrder)
                    || s.changed.contains(Setting::FeatureSidebarVisuals)
            })
            || matches!(event, AppEvent::SidebarLayoutUpdated)
        {
            self.update_playlists_in_navigation_panel();
        }
        if let Some(Transition {
            to: Route::Home(page),
            ..
        }) = event.transition()
        {
            self.select_home_page(*page);
        }
        if event.playback().is_some_and(|p| {
            p.changed
                .intersects(PlaybackFields::STATUS | PlaybackFields::TRACK)
        }) {
            self.update_playing();
        }
    }
}
