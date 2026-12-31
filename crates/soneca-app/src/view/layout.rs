//! A tab owns a binary split tree. Only inert references cross the disk boundary.
use super::*;
use serde::de::value::{Error, StrDeserializer};
use soneca_local::{Layout, PaneRef, SCHEMA_VERSION, SessionRef, Workspace, WorkspaceFile};
use std::collections::BTreeMap;

#[derive(Clone, Debug, PartialEq)]
pub(super) enum Tree {
    Leaf(u64),
    Fork(bool, u8, Box<[Tree; 2]>), // vertical divider, percentage, children
}
impl Tree {
    pub fn contains(&self, id: u64) -> bool {
        match self {
            Self::Leaf(n) => *n == id,
            Self::Fork(_, _, pair) => pair.iter().any(|t| t.contains(id)),
        }
    }
    fn first(&self) -> u64 {
        match self {
            Self::Leaf(n) => *n,
            Self::Fork(_, _, p) => p[0].first(),
        }
    }
    fn split(&mut self, id: u64, vertical: bool, new: u64) -> bool {
        match self {
            Self::Leaf(n) if *n == id => {
                *self = Self::Fork(vertical, 50, Box::new([Self::Leaf(id), Self::Leaf(new)]));
                true
            }
            Self::Leaf(_) => false,
            Self::Fork(_, _, children) => children.iter_mut().any(|c| c.split(id, vertical, new)),
        }
    }
    fn remove(&mut self, id: u64) -> bool {
        match self {
            Self::Leaf(n) => *n == id,
            Self::Fork(_, _, pair) => {
                for i in 0..2 {
                    if pair[i].remove(id) {
                        *self = pair[1 - i].clone();
                        break;
                    }
                }
                false
            }
        }
    }
    // The local crate exposes PaneRef but keeps the orientation enum private.
    // Use its versioned serde names instead of duplicating the storage format.
    fn encode(&self, out: &mut Vec<PaneRef>) {
        let (name, id) = match self {
            Self::Leaf(id) => ("leaf", id.to_string()),
            Self::Fork(v, ratio, _) => (
                if *v { "vertical" } else { "horizontal" },
                ratio.to_string(),
            ),
        };
        out.push(PaneRef {
            id,
            orientation: serde::Deserialize::deserialize(StrDeserializer::<Error>::new(name))
                .expect("layout v1"),
        });
        if let Self::Fork(_, _, pair) = self {
            for c in pair.iter() {
                c.encode(out);
            }
        }
    }
    fn decode(
        iter: &mut std::slice::Iter<'_, PaneRef>,
        pending: &mut Vec<u64>,
        depth: usize,
    ) -> Option<Self> {
        if depth > 128 {
            return None;
        }
        let part = iter.next()?;
        let is = |s: &'static str| {
            Some(part.orientation)
                == serde::Deserialize::deserialize(StrDeserializer::<Error>::new(s)).ok()
        };
        if is("leaf") {
            let id = part.id.parse().ok()?;
            pending.swap_remove(pending.iter().position(|x| *x == id)?);
            return Some(Self::Leaf(id));
        }
        let ratio = part.id.parse::<u8>().ok()?.clamp(15, 85);
        Some(Self::Fork(
            is("vertical"),
            ratio,
            Box::new([
                Self::decode(iter, pending, depth + 1)?,
                Self::decode(iter, pending, depth + 1)?,
            ]),
        ))
    }
}
#[derive(Default)]
pub(super) struct Desk {
    pub panes: BTreeMap<u64, Pane>,
    pub tabs: Vec<Tree>,
    pub active: u64,
    next: u64,
}
impl Desk {
    pub fn current(&self) -> Option<&Pane> {
        self.panes.get(&self.active)
    }
    pub fn insert(&mut self, pane: Pane, split: Option<bool>) {
        self.next += 1;
        let id = self.next;
        if !split.is_some_and(|v| self.tabs.iter_mut().any(|t| t.split(self.active, v, id))) {
            self.tabs.push(Tree::Leaf(id));
        }
        self.panes.insert(id, pane);
        self.active = id;
    }
    pub fn close(&mut self) {
        let id = self.active;
        self.panes.remove(&id);
        let index = self.tabs.iter().position(|t| t.contains(id)).unwrap_or(0);
        self.tabs.retain_mut(|t| !t.remove(id));
        self.active = self
            .tabs
            .get(index)
            .or(self.tabs.last())
            .map_or(0, Tree::first);
    }
    pub fn snapshot(&self) -> WorkspaceFile {
        let workspaces = self
            .tabs
            .iter()
            .map(|tree| {
                let first = tree.first();
                let root = &self.panes[&first];
                let sessions = self
                    .panes
                    .iter()
                    .filter(|(id, _)| tree.contains(**id))
                    .map(|(id, p)| {
                        let mut panes = vec![];
                        if *id == first {
                            tree.encode(&mut panes);
                        }
                        SessionRef {
                            id: id.to_string(),
                            title: p.title.clone(),
                            cwd: Some(p.cwd.display().to_string()),
                            panes,
                        }
                    })
                    .collect();
                Workspace {
                    id: format!("tab-{first}"),
                    name: project(&root.cwd).to_owned(),
                    project_path: root.cwd.display().to_string(),
                    layout: Layout {
                        sessions,
                        focused_session: tree
                            .contains(self.active)
                            .then(|| self.active.to_string()),
                    },
                }
            })
            .collect();
        WorkspaceFile {
            version: SCHEMA_VERSION,
            workspaces,
        }
    }
    pub fn restore(file: WorkspaceFile) -> Option<Self> {
        let mut d = Self::default();
        for workspace in file.workspaces {
            let layout = workspace.layout;
            let mut pending = Vec::new();
            let mut nodes = vec![];
            for s in layout.sessions {
                let id = s.id.parse::<u64>().ok()?;
                if id == 0
                    || id > u32::MAX as u64
                    || d.panes.len() >= 128
                    || d.panes.contains_key(&id)
                    || s.title.len() > 512
                {
                    return None;
                }
                d.next = d.next.max(id);
                let cwd = PathBuf::from(s.cwd.unwrap_or_else(|| workspace.project_path.clone()));
                d.panes.insert(id, Pane::inert(cwd, s.title));
                pending.push(id);
                nodes.extend(s.panes);
            }
            let mut iter = nodes.iter();
            let tree = Tree::decode(&mut iter, &mut pending, 0)?;
            if !pending.is_empty() || iter.next().is_some() {
                return None;
            }
            if let Some(f) = layout
                .focused_session
                .and_then(|x| x.parse().ok())
                .filter(|id| tree.contains(*id))
            {
                d.active = f;
            }
            d.tabs.push(tree);
        }
        if d.active == 0 {
            d.active = d.tabs.first().map_or(0, Tree::first)
        }
        Some(d)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn restore_nested_and_close_inert() {
        let mut desk = Desk::default();
        for (n, split) in [None, Some(true), Some(false), None]
            .into_iter()
            .enumerate()
        {
            desk.insert(
                Pane::inert("C:/projeto com espaços".into(), format!("Ação {n}")),
                split,
            );
        }
        desk.active = 2;
        let file = desk.snapshot();
        let mut restored = Desk::restore(file.clone()).unwrap();
        assert_eq!(restored.snapshot(), file);
        assert!(restored.panes.values().all(|p| p.session.is_none()));
        restored.close();
        assert_eq!(restored.tabs.len(), 2);
        assert!(restored.tabs[0].contains(3));
        assert!(!restored.tabs[0].contains(2));
        let mut invalid = file;
        invalid.workspaces[0].layout.sessions[0].panes.pop();
        assert!(Desk::restore(invalid).is_none());
    }
}
