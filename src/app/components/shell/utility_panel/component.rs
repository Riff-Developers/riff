use gtk::prelude::*;
use std::rc::Rc;

use super::UtilityPanelWidget;
use crate::app::components::WindowLayout;
use crate::app::state::Details;

/// The panel beside the content, at the window's end. Whatever it shows is
/// set with [`UtilityPanel::set_content`]; without content it leaves the
/// split view, so it can't be opened.
#[derive(Clone)]
pub struct UtilityPanel {
    widget: UtilityPanelWidget,
    split: libadwaita::OverlaySplitView,
    layout: Rc<WindowLayout>,
}

impl UtilityPanel {
    pub fn new(
        widget: UtilityPanelWidget,
        split: libadwaita::OverlaySplitView,
        layout: Rc<WindowLayout>,
    ) -> Self {
        let panel = Self {
            widget,
            split,
            layout,
        };
        panel.set_content(None, None);
        panel
    }

    pub fn set_content(&self, lyrics: Option<&gtk::Widget>, queue: Option<&gtk::Widget>) {
        self.widget.set_content(lyrics, queue);
        let has_content = lyrics.is_some() || queue.is_some();
        self.split.set_sidebar(has_content.then_some(&self.widget));
        self.widget
            .resize_handle()
            .set_visible(has_content && !self.split.is_collapsed());
    }

    pub fn set_selection(&self, selected: Option<usize>, all_selected: bool) {
        self.widget.set_selection(selected, all_selected);
    }

    pub fn connect_selection_cancel<F: Fn() + 'static>(&self, f: F) {
        self.widget.connect_selection_cancel(f);
    }

    pub fn connect_select_all<F: Fn() + 'static>(&self, f: F) {
        self.widget.connect_select_all(f);
    }

    pub fn details(&self) -> Details {
        self.widget.details()
    }

    pub fn show_details(&self, details: Details) {
        self.widget.show_details(details);
    }

    pub fn connect_details_notify<F: Fn() + 'static>(&self, f: F) {
        self.widget.connect_details_notify(f);
    }

    pub fn is_open(&self) -> bool {
        self.split.shows_sidebar()
    }

    pub fn set_open(&self, open: bool) {
        self.layout.set_utility_open(open);
    }

    pub fn connect_open_notify<F: Fn() + 'static>(&self, f: F) {
        self.split.connect_show_sidebar_notify(move |_| f());
    }
}
