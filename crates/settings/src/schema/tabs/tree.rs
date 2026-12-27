//! V119-14 A tab's tiles placed freely: one wide on top, three side by side below. `Tab.columns`
//! holds the tiles and says where they are while that is enough (columns of stacked tiles);
//! `Tab.tree` says it when it isn't, by tile id. `settle` keeps the two in step after every
//! edit, so whatever adds or takes tiles only has to deal with the columns.

use super::super::panels::{PanelNode, SplitDir, sanitize as clean};
use super::ops::Zone;
use super::{SIZE_RANGE, Tab, clamp};

fn leaf(id: &str) -> PanelNode {
    PanelNode::Panel { panel: id.to_owned() }
}

fn ids<'a>(node: &'a PanelNode, out: &mut Vec<&'a str>) {
    match node {
        PanelNode::Panel { panel } => out.push(panel),
        PanelNode::Split { parts, .. } => parts.iter().for_each(|p| ids(p, out)),
    }
}

pub(super) fn leaves(node: &PanelNode) -> Vec<&str> {
    let mut out = Vec::new();
    ids(node, &mut out);
    out
}

/// The columns as a tree.
fn of_columns(tab: &Tab) -> Option<PanelNode> {
    let parts = tab
        .columns
        .iter()
        .map(|c| PanelNode::Split {
            dir: SplitDir::Column,
            parts: c.tiles.iter().map(|t| leaf(&t.id)).collect(),
            sizes: c.tiles.iter().map(|t| t.size).collect(),
        })
        .collect();
    clean(Some(PanelNode::Split { dir: SplitDir::Row, parts, sizes: tab.columns.iter().map(|c| c.size).collect() }))
}

fn without(node: PanelNode, keep: &dyn Fn(&str) -> bool) -> Option<PanelNode> {
    match node {
        PanelNode::Panel { panel } => keep(&panel).then_some(PanelNode::Panel { panel }),
        PanelNode::Split { dir, parts, sizes } => {
            let (parts, sizes) =
                parts.into_iter().zip(sizes).filter_map(|(p, s)| Some((without(p, keep)?, s))).unzip();
            Some(PanelNode::Split { dir, parts, sizes })
        }
    }
}

const fn axis(zone: Zone) -> SplitDir {
    match zone {
        Zone::Left | Zone::Right => SplitDir::Row,
        _ => SplitDir::Column,
    }
}

fn even(sizes: &[f32]) -> bool {
    sizes.iter().all(|s| (s - sizes[0]).abs() < 0.01 * sizes[0])
}

/// `id` into `parts` beside part `at`. Parts that were all the same size stay so (a third one
/// makes thirds); else it takes half of its neighbour's room.
fn join(parts: &mut Vec<PanelNode>, sizes: &mut Vec<f32>, at: usize, after: bool, id: &str) {
    let to = at + usize::from(after);
    if even(sizes) {
        sizes.insert(to, sizes[at]);
    } else {
        sizes[at] /= 2.0;
        sizes.insert(to, sizes[at]);
    }
    parts.insert(to, leaf(id));
}

fn pair(node: PanelNode, id: &str, zone: Zone) -> PanelNode {
    let parts = if matches!(zone, Zone::Left | Zone::Top) { vec![leaf(id), node] } else { vec![node, leaf(id)] };
    PanelNode::Split { dir: axis(zone), parts, sizes: vec![0.5, 0.5] }
}

/// `id` on the `zone` side of `target`, only in the target's own room.
fn beside(node: PanelNode, target: &str, id: &str, zone: Zone) -> PanelNode {
    let is_target = |n: &PanelNode| matches!(n, PanelNode::Panel { panel } if panel == target);
    match node {
        n if is_target(&n) => pair(n, id, zone),
        PanelNode::Split { dir, mut parts, mut sizes } => {
            match parts.iter().position(is_target).filter(|_| dir == axis(zone)) {
                Some(at) => join(&mut parts, &mut sizes, at, matches!(zone, Zone::Right | Zone::Bottom), id),
                None => parts = parts.into_iter().map(|p| beside(p, target, id, zone)).collect(),
            }
            PanelNode::Split { dir, parts, sizes }
        }
        n => n,
    }
}

/// `id` along a whole side of the tab.
fn along(node: PanelNode, id: &str, zone: Zone) -> PanelNode {
    match node {
        PanelNode::Split { dir, mut parts, mut sizes } if dir == axis(zone) => {
            let after = matches!(zone, Zone::Right | Zone::Bottom);
            let at = if after { parts.len() - 1 } else { 0 };
            join(&mut parts, &mut sizes, at, after, id);
            PanelNode::Split { dir, parts, sizes }
        }
        n => pair(n, id, zone),
    }
}

/// Where a tile is put: on a side of another one, or (`None`) of the whole tab.
pub(super) fn place(tab: &mut Tab, id: &str, target: Option<&str>, zone: Zone) {
    let now = tab.tree.take().or_else(|| of_columns(tab));
    let rest = now.and_then(|n| clean(without(n, &|p| p != id)));
    tab.tree = rest.map(|n| match target {
        Some(t) => beside(n, t, id, zone),
        None => along(n, id, zone),
    });
}

/// Two tiles changed places.
pub(super) fn swap(node: &mut PanelNode, a: &str, b: &str) {
    match node {
        PanelNode::Panel { panel } if panel == a => b.clone_into(panel),
        PanelNode::Panel { panel } if panel == b => a.clone_into(panel),
        PanelNode::Panel { .. } => {}
        PanelNode::Split { parts, .. } => parts.iter_mut().for_each(|p| swap(p, a, b)),
    }
}

/// Tiles of one column, top to bottom, with their heights.
type Stack<'a> = Vec<(&'a str, f32)>;

/// The one column this part is, if it is one.
fn as_stack(node: &PanelNode) -> Option<Stack<'_>> {
    match node {
        PanelNode::Panel { panel } => Some(vec![(panel, 1.0)]),
        PanelNode::Split { dir: SplitDir::Column, parts, sizes } => parts
            .iter()
            .zip(sizes)
            .map(|(p, s)| match p {
                PanelNode::Panel { panel } => Some((panel.as_str(), s * parts.len() as f32)),
                PanelNode::Split { .. } => None,
            })
            .collect(),
        PanelNode::Split { .. } => None,
    }
}

/// The columns this tree is, if it is some, with their widths.
fn as_columns(node: &PanelNode) -> Option<Vec<(f32, Stack<'_>)>> {
    match node {
        PanelNode::Split { dir: SplitDir::Row, parts, sizes } => {
            parts.iter().zip(sizes).map(|(p, s)| Some((s * parts.len() as f32, as_stack(p)?))).collect()
        }
        n => Some(vec![(1.0, as_stack(n)?)]),
    }
}

/// After any edit, with the columns already clean: tiles that left go from the tree, new ones
/// stand next to its last one, and a tree that columns can say becomes columns.
pub(super) fn settle(tab: &mut Tab) {
    let Some(tree) = tab.tree.take() else { return };
    let have: Vec<String> = tab.tiles().map(|t| t.id.clone()).collect();
    let Some(mut tree) = clean(without(tree, &|p| have.iter().any(|h| h == p))) else { return };
    for id in &have {
        let last = {
            let now = leaves(&tree);
            if now.contains(&id.as_str()) {
                continue;
            }
            now.last().map(|l| (*l).to_owned())
        };
        let Some(last) = last else { return };
        // Along the split the last one is in: a row below grows sideways.
        let zone = if in_row(&tree, &last) { Zone::Right } else { Zone::Bottom };
        tree = beside(tree, &last, id, zone);
    }
    let Some(tree) = clean(Some(tree)) else { return };
    if leaves(&tree).len() != have.len() {
        // Deeper or more than a tree may be: the columns still have every tile.
        return;
    }
    let Some(columns) = as_columns(&tree) else {
        tab.tree = Some(tree);
        return;
    };
    let mut tiles: Vec<super::Tile> = std::mem::take(&mut tab.columns).into_iter().flat_map(|c| c.tiles).collect();
    for (width, stack) in columns {
        let mut column = super::Column { size: clamp(width, SIZE_RANGE, 1.0), tiles: Vec::new() };
        for (id, height) in stack {
            if let Some(at) = tiles.iter().position(|t| t.id == id) {
                column.tiles.push(super::Tile { size: clamp(height, SIZE_RANGE, 1.0), ..tiles.swap_remove(at) });
            }
        }
        tab.columns.push(column);
    }
}

fn in_row(node: &PanelNode, id: &str) -> bool {
    let PanelNode::Split { dir, parts, .. } = node else { return false };
    parts.iter().any(|p| match p {
        PanelNode::Panel { panel } => *dir == SplitDir::Row && panel == id,
        PanelNode::Split { .. } => in_row(p, id),
    })
}
