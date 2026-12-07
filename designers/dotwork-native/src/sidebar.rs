//! The sidebar: every canvas, with its stations under it. Picking a row selects that canvas (and
//! moves it to that station), and a right-click on a canvas offers what the Canvas menu does.

use std::cell::RefCell;

use gpui::{Context, SharedString, Window};
use native_gpui::MenuEntry;
use native_gpui::sidebar::{NativeSidebar, SidebarIcon, SidebarOptions, sidebar_group, sidebar_item};
use native_gpui::tokens::SystemColor;

use crate::project::{Project, with_project};

/// The symbols that mark a station: filled in the accent colour for the one its canvas rests on.
const STATION_ON: &str = "circle.inset.filled";
const STATION_OFF: &str = "circle";
/// The sidebar's one group, which shows the project's name as its heading.
const GROUP: &str = "canvases";
/// What every row's id starts with.
const ROW_PREFIX: &str = "board/";

/// A canvas's right-click menu, in order. `picked` in the handler below is an index into it.
const MENU: [Option<&str>; 4] = [Some("Duplicate"), Some("Load Project…"), None, Some("Delete")];

thread_local! {
    /// Each canvas in the sidebar and whether it had stations, as of the last sync.
    static SIDEBAR_SHAPE: RefCell<Vec<(u64, bool)>> = const { RefCell::new(Vec::new()) };
}

/// A sidebar row: a canvas, or one of its stations.
#[derive(Clone, Copy)]
enum Row {
    Canvas(u64),
    Station(u64, usize),
}

impl Row {
    fn id(self) -> String {
        match self {
            Row::Canvas(board) => format!("{ROW_PREFIX}{board}"),
            Row::Station(board, station) => format!("{ROW_PREFIX}{board}/{station}"),
        }
    }

    fn parse(id: &str) -> Option<Row> {
        let mut parts = id.strip_prefix(ROW_PREFIX)?.split('/');
        let board = parts.next()?.parse().ok()?;
        match parts.next() {
            None => Some(Row::Canvas(board)),
            Some(s) => Some(Row::Station(board, s.parse().ok()?)),
        }
    }

    fn board(self) -> u64 {
        match self {
            Row::Canvas(board) | Row::Station(board, _) => board,
        }
    }
}

impl Project {
    /// Put the sidebar in the window and say what its rows do.
    pub fn install_sidebar(&mut self, window: &mut Window, cx: &mut Context<Self>) -> NativeSidebar {
        let sidebar = NativeSidebar::install(window, cx, SidebarOptions::default());
        sidebar.on_select(cx.listener(|this, id: &Option<SharedString>, _, cx| {
            let Some(row) = id.as_deref().and_then(Row::parse) else { return };
            let Some(i) = this.index_of(row.board()) else { return };
            this.select(Some(i), cx);
            this.station_row = matches!(row, Row::Station(..));
            if let Row::Station(_, station) = row {
                if station != this.boards[i].station {
                    this.go_to(station, cx);
                }
            }
            this.sync_sidebar();
        }));
        // Right-click acts on the row clicked, as in Finder, and selects its canvas first.
        sidebar.on_menu(
            |id| match Row::parse(id) {
                Some(Row::Canvas(_)) => MENU.iter().map(|row| row.map_or_else(MenuEntry::separator, MenuEntry::item)).collect(),
                _ => Vec::new(),
            },
            |id, picked, _, cx| {
                let Some(Row::Canvas(board)) = Row::parse(id) else { return };
                with_project(cx, move |p, cx| {
                    let Some(i) = p.index_of(board) else { return };
                    p.select(Some(i), cx);
                    match MENU.get(picked).copied().flatten() {
                        Some("Duplicate") => p.duplicate_canvas(cx),
                        Some("Load Project…") => p.choose_project(board, cx),
                        Some("Delete") => p.delete_canvas(cx),
                        _ => {}
                    }
                });
            },
        );
        sidebar
    }

    /// Rebuild the sidebar from the canvases and show the selection.
    pub fn sync_sidebar(&self) {
        let Some(sidebar) = &self.sidebar else { return };
        // Each canvas, with its stations under it. A station's mark works like a radio button:
        // filled in the accent color for the one the canvas rests on.
        let boards = self.boards.iter().map(|board| {
            let (look, active) = (&board.look, board.station);
            sidebar_item(Row::Canvas(board.id).id(), board.title.clone()).symbol(board.symbol).children(
                look.stations.iter().enumerate().map(|(s, station)| {
                    let row = sidebar_item(Row::Station(board.id, s).id(), station.title.clone());
                    if s == active {
                        row.icon(SidebarIcon::TintedSymbol(STATION_ON.into(), SystemColor::ControlAccent))
                    } else {
                        row.symbol(STATION_OFF)
                    }
                }),
            )
        });
        let items = [sidebar_group(GROUP, self.name.clone()).children(boards)];
        // Workaround, NativeGPUI 63a384c: when a row gains its first children (or loses its last),
        // the sidebar inserts them without reloading the row itself, so AppKit keeps its old
        // layout and the disclosure arrow lands on the icon. Only an update from empty reloads
        // everything, so a canvas gaining or losing stations empties the sidebar first, keeping
        // which canvases were open. Remove once the sidebar reloads a row whose children change.
        let shape: Vec<(u64, bool)> = self.boards.iter().map(|b| (b.id, !b.look.stations.is_empty())).collect();
        let changed = SIDEBAR_SHAPE.with_borrow(|old| {
            shape.iter().any(|(id, has)| old.iter().any(|(o, had)| o == id && had != has))
        });
        if changed {
            let open: Vec<u64> = self.boards.iter().map(|b| b.id).filter(|&id| sidebar.is_expanded(&Row::Canvas(id).id())).collect();
            sidebar.update(&[]);
            // The project's name heads the sidebar; the window has no other title.
            sidebar.update(&items);
            for id in open {
                sidebar.set_expanded(&Row::Canvas(id).id(), true);
            }
        } else {
            sidebar.update(&items);
        }
        SIDEBAR_SHAPE.set(shape);
        match self.board() {
            Some(board) => {
                let id = board.id;
                // The canvas being worked on shows its stations; others stay as they were left.
                sidebar.set_expanded(&Row::Canvas(id).id(), true);
                // A highlighted station follows the station the canvas moves to (⌘], undo).
                let row = if self.station_row && board.station < board.look.stations.len() {
                    Row::Station(id, board.station)
                } else {
                    Row::Canvas(id)
                };
                sidebar.set_selected(Some(&row.id()));
            }
            None => sidebar.set_selected(None),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::Row;

    #[test]
    fn sidebar_rows_round_trip() {
        for row in [Row::Canvas(7), Row::Station(7, 0), Row::Station(12, 3)] {
            let back = Row::parse(&row.id()).expect("parses");
            assert_eq!(back.id(), row.id());
        }
        assert!(Row::parse("canvases").is_none());
        assert!(Row::parse("board/x").is_none());
    }
}
