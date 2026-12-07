//! The window's toolbar: sidebar toggle, New Canvas, the tools that aren't built yet (dimmed),
//! and the inspector's three tabs.

use gpui::{Context, Window};
use native_gpui::{MenuEntry, ToolbarItem, ToolbarSegment, ToolbarStyle, set_toolbar};

use crate::project::{Project, with_project, with_project_in};

/// One of the inspector's tabs.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Tab {
    Style,
    Motion,
    Assist,
}

impl Tab {
    /// In toolbar order.
    pub const ALL: [Tab; 3] = [Tab::Style, Tab::Motion, Tab::Assist];

    pub fn title(self) -> &'static str {
        match self {
            Tab::Style => "Style",
            Tab::Motion => "Motion",
            Tab::Assist => "Assist",
        }
    }

    fn symbol(self) -> &'static str {
        match self {
            Tab::Style => "slider.horizontal.3",
            Tab::Motion => "point.topleft.down.to.point.bottomright.curvepath",
            Tab::Assist => "text.bubble",
        }
    }

    fn index(self) -> usize {
        Tab::ALL.iter().position(|t| *t == self).unwrap_or(0)
    }
}

/// The Share menu's rows; `None` is a separator. Nothing exports yet, so the menu is dimmed.
const SHARE: [Option<(&str, &str)>; 6] = [
    Some(("Movie…", "film")),
    Some(("Animated GIF…", "photo.stack")),
    Some(("Image…", "photo")),
    Some(("Web Page…", "globe")),
    None,
    Some(("Dotwork Bundle…", "shippingbox")),
];

impl Project {
    /// Rebuild the toolbar when what it shows has changed: the open tab, or the inspector.
    pub fn sync_toolbar(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let key = (self.tab, self.inspector);
        if self.toolbar_key == Some(key) {
            return;
        }
        self.toolbar_key = Some(key);
        let share = SHARE.map(|row| match row {
            Some((title, symbol)) => MenuEntry::item(title).symbol(symbol),
            None => MenuEntry::separator(),
        });
        let items = vec![
            ToolbarItem::symbol("sidebar", "sidebar.left", "Sidebar")
                .tool_tip("Show or Hide Sidebar")
                .on_click(|_, cx| with_project(cx, |p, _| if let Some(s) = &p.sidebar { s.toggle() })),
            ToolbarItem::flexible_space(),
            ToolbarItem::symbol("add", "plus", "New Canvas")
                .tool_tip("New Canvas")
                .on_click(|window, cx| with_project_in(window, cx, |p, window, cx| p.new_canvas_sheet(window, cx))),
            // Not built yet, so dimmed here and in their menus.
            ToolbarItem::symbol("comment", "text.bubble", "Comment").tool_tip("Add Comment").enabled(false),
            ToolbarItem::symbol("explore", "dice", "Explore").tool_tip("Explore Variations").enabled(false),
            ToolbarItem::menu("share", "square.and.arrow.up", "Share", share).tool_tip("Export").enabled(false),
            ToolbarItem::flexible_space(),
            ToolbarItem::group(
                "inspector",
                "Inspector",
                Tab::ALL.iter().map(|tab| ToolbarSegment::new(tab.symbol(), tab.title())),
                // No segment is lit while the inspector is hidden.
                if self.inspector { self.tab.index() } else { usize::MAX },
            )
            .on_select(|i, _, cx| {
                if let Some(tab) = Tab::ALL.get(i).copied() {
                    with_project(cx, move |p, cx| p.show_tab(tab, cx))
                }
            }),
        ];
        set_toolbar(window, cx, Some(ToolbarStyle::Unified), &items);
    }

    pub fn show_tab(&mut self, tab: Tab, cx: &mut Context<Self>) {
        // Like Keynote: choosing the open tab again hides the inspector.
        self.inspector = !(self.inspector && self.tab == tab);
        self.tab = tab;
        cx.notify();
    }

    pub fn toggle_inspector(&mut self, cx: &mut Context<Self>) {
        self.inspector = !self.inspector;
        cx.notify();
    }
}
