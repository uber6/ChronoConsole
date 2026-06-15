use std::collections::HashMap;

use chrono_core::{PaneId, SplitDirection, SplitNode, Tab, TabId};

pub struct TabManager {
    tabs: HashMap<TabId, Tab>,
    tab_order: Vec<TabId>,
    active_tab: TabId,
}

impl TabManager {
    pub fn new(initial_title: String) -> Self {
        let pane_id = PaneId::new();
        let tab = Tab::new(initial_title, pane_id);
        let tab_id = tab.id;
        let mut tabs = HashMap::new();
        tabs.insert(tab_id, tab);
        Self {
            tabs,
            tab_order: vec![tab_id],
            active_tab: tab_id,
        }
    }

    pub fn active_tab_id(&self) -> TabId {
        self.active_tab
    }

    pub fn active_pane(&self) -> PaneId {
        self.tabs[&self.active_tab].active_pane
    }

    pub fn active_tab(&self) -> &Tab {
        &self.tabs[&self.active_tab]
    }

    pub fn tabs(&self) -> impl Iterator<Item = &Tab> {
        self.tab_order.iter().map(|id| &self.tabs[id])
    }

    pub fn tab_count(&self) -> usize {
        self.tab_order.len()
    }

    pub fn new_tab(&mut self, title: String) -> TabId {
        let pane_id = PaneId::new();
        let tab = Tab::new(title, pane_id);
        let tab_id = tab.id;
        self.tabs.insert(tab_id, tab);
        self.tab_order.push(tab_id);
        self.active_tab = tab_id;
        tab_id
    }

    pub fn set_active_tab(&mut self, tab_id: TabId) -> bool {
        if self.tabs.contains_key(&tab_id) {
            self.active_tab = tab_id;
            true
        } else {
            false
        }
    }

    pub fn split_pane(&mut self, current: PaneId, new_pane: PaneId, direction: SplitDirection) {
        let tab = self.tabs.get_mut(&self.active_tab).expect("active tab");
        tab.root = split_node(&tab.root, current, new_pane, direction);
        tab.active_pane = new_pane;
    }

    pub fn focus_next_pane(&mut self) {
        let tab = self.tabs.get_mut(&self.active_tab).expect("active tab");
        let ids = tab.root.pane_ids();
        if ids.len() <= 1 {
            return;
        }
        let current_idx = ids
            .iter()
            .position(|id| *id == tab.active_pane)
            .unwrap_or(0);
        let next = ids[(current_idx + 1) % ids.len()];
        tab.active_pane = next;
    }

    pub fn tab_id_for_pane(&self, pane_id: PaneId) -> Option<TabId> {
        self.tab_order.iter().copied().find(|tab_id| {
            self.tabs[tab_id].root.pane_ids().contains(&pane_id)
        })
    }

    pub fn set_active_pane(&mut self, pane_id: PaneId) {
        if let Some(tab) = self.tabs.get_mut(&self.active_tab) {
            if tab.root.pane_ids().contains(&pane_id) {
                tab.active_pane = pane_id;
            }
        }
    }
}

fn split_node(
    node: &SplitNode,
    target: PaneId,
    new_pane: PaneId,
    direction: SplitDirection,
) -> SplitNode {
    match node {
        SplitNode::Leaf(id) if *id == target => SplitNode::split(
            direction,
            0.5,
            SplitNode::leaf(target),
            SplitNode::leaf(new_pane),
        ),
        SplitNode::Leaf(_) => node.clone(),
        SplitNode::Split {
            direction: dir,
            ratio,
            first,
            second,
        } => SplitNode::Split {
            direction: *dir,
            ratio: *ratio,
            first: Box::new(split_node(first, target, new_pane, direction)),
            second: Box::new(split_node(second, target, new_pane, direction)),
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn creates_initial_tab() {
        let mgr = TabManager::new("Shell".into());
        assert_eq!(mgr.tab_count(), 1);
        assert!(!mgr.active_pane().to_string().is_empty());
    }

    #[test]
    fn splits_pane_vertically() {
        let mut mgr = TabManager::new("Shell".into());
        let current = mgr.active_pane();
        let new_pane = PaneId::new();
        mgr.split_pane(current, new_pane, SplitDirection::Vertical);
        let ids = mgr.active_tab().root.pane_ids();
        assert_eq!(ids.len(), 2);
        assert_eq!(mgr.active_pane(), new_pane);
    }

    #[test]
    fn cycles_focus_between_panes() {
        let mut mgr = TabManager::new("Shell".into());
        let first = mgr.active_pane();
        let second = PaneId::new();
        mgr.split_pane(first, second, SplitDirection::Horizontal);
        mgr.focus_next_pane();
        assert_eq!(mgr.active_pane(), first);
        mgr.focus_next_pane();
        assert_eq!(mgr.active_pane(), second);
    }
}
