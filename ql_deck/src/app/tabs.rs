//! The tabs of the window and their order.

use alloc::boxed::Box;
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

use crate::console::{ConsolePanel, Status};
use crate::demos::DemosPanel;
use crate::preview::PreviewPanel;

/// What a tab tells beside its title.
#[derive(Debug, Clone, Copy)]
pub(super) struct Badge {
    pub(super) status: Status,
    /// Whether there is something new to read.
    pub(super) unread: bool,
}

/// What a tab shows.
pub(super) enum Content {
    Demos(Box<DemosPanel>),
    Console(Box<ConsolePanel>),
    Preview(Box<PreviewPanel>),
}

impl Content {
    fn name(&self) -> String {
        match self {
            Self::Demos(demos) => demos.title(),
            Self::Console(console) => console.title().into(),
            Self::Preview(preview) => preview.title(),
        }
    }
}

pub(super) struct Tab {
    /// Counts the tabs in the order they were opened; it stays when they are moved.
    pub(super) serial: u64,
    pub(super) content: Content,
}

/// The open tabs, of which there is always at least one.
pub(super) struct Tabs {
    tabs: Vec<Tab>,
    shown: usize,
    opened: u64,
}

impl Tabs {
    /// A single tab with `content`.
    pub(super) fn new(content: Content) -> Self {
        Self {
            tabs: Vec::from([Tab { serial: 0, content }]),
            shown: 0,
            opened: 1,
        }
    }

    pub(super) fn len(&self) -> usize {
        self.tabs.len()
    }

    /// The position of the shown tab.
    pub(super) fn shown(&self) -> usize {
        self.shown
    }

    /// The badge of the tab at `position`; only consoles have one.
    pub(super) fn badge(&self, position: usize) -> Option<Badge> {
        match &self.tabs.get(position)?.content {
            Content::Console(console) => Some(Badge {
                status: console.status(),
                unread: console.has_unread(),
            }),
            Content::Demos(_) | Content::Preview(_) => None,
        }
    }

    pub(super) fn current(&mut self) -> &mut Tab {
        &mut self.tabs[self.shown]
    }

    pub(super) fn contents(&mut self) -> impl Iterator<Item = &mut Content> {
        self.tabs.iter_mut().map(|tab| &mut tab.content)
    }

    pub(super) fn position(&self, wanted: impl Fn(&Content) -> bool) -> Option<usize> {
        self.tabs.iter().position(|tab| wanted(&tab.content))
    }

    /// Adds a tab behind the others and returns its position.
    pub(super) fn push(&mut self, content: Content) -> usize {
        self.tabs.push(Tab {
            serial: self.opened,
            content,
        });
        self.opened += 1;
        self.tabs.len() - 1
    }

    pub(super) fn show(&mut self, position: usize) {
        if position >= self.tabs.len() {
            return;
        }
        self.shown = position;
        if let Content::Console(console) = &mut self.current().content {
            console.focus();
        }
    }

    /// Removes a tab; `otherwise` makes the content of the tab that takes the place of the last one.
    pub(super) fn close(&mut self, position: usize, otherwise: impl FnOnce() -> Content) {
        if position >= self.tabs.len() {
            return;
        }
        self.tabs.remove(position);
        if self.tabs.is_empty() {
            self.push(otherwise());
        }
        if self.shown > position || self.shown == self.tabs.len() {
            self.show(self.shown.saturating_sub(1));
        } else {
            self.show(self.shown);
        }
    }

    /// Puts the tab at `from` before the one that is at `before` now, or behind all, and shows it.
    pub(super) fn move_before(&mut self, from: usize, before: usize) {
        if from >= self.tabs.len() {
            return;
        }
        let tab = self.tabs.remove(from);
        let to = if before > from { before - 1 } else { before }.min(self.tabs.len());
        self.tabs.insert(to, tab);
        self.show(to);
    }

    /// Every tab with its serial and the text on it. Tabs of the same name are numbered in the order they
    /// were opened.
    pub(super) fn titles(&self) -> Vec<(u64, String)> {
        let names: Vec<(u64, String)> = self
            .tabs
            .iter()
            .map(|tab| (tab.serial, tab.content.name()))
            .collect();
        names
            .iter()
            .map(|(serial, name)| {
                let earlier = names
                    .iter()
                    .filter(|(other, of)| of == name && other < serial)
                    .count();
                let title = match earlier {
                    0 => name.clone(),
                    earlier => format!("{name} ({})", earlier + 1),
                };
                (*serial, title)
            })
            .collect()
    }
}
