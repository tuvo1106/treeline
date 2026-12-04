//! Which parts of a scan are expanded, and the rows that makes visible.

use std::collections::HashSet;
use std::path::PathBuf;

use treeline::{Entry, Report};

use crate::disk::Space;

/// The position of an entry: its index at each level, starting below the root.
pub type Id = Vec<usize>;

pub struct Tree {
    pub root: PathBuf,
    pub report: Report,
    /// The drive when the scan ran, if Windows would say.
    pub space: Option<Space>,
    expanded: HashSet<Id>,
    rows: Vec<Id>,
}

impl Tree {
    pub fn new(root: PathBuf, report: Report) -> Self {
        let mut tree = Tree {
            root,
            report,
            space: None,
            expanded: HashSet::new(),
            rows: Vec::new(),
        };
        tree.rebuild();
        tree
    }

    /// Visible entries, top to bottom.
    pub fn rows(&self) -> &[Id] {
        &self.rows
    }

    pub fn entry(&self, id: &[usize]) -> &Entry {
        let (first, rest) = id.split_first().expect("an id is never empty");
        rest.iter()
            .fold(&self.report.entries[*first], |entry, &i| &entry.children[i])
    }

    pub fn path(&self, id: &[usize]) -> PathBuf {
        let mut path = self.root.clone();
        for length in 1..=id.len() {
            path.push(&self.entry(&id[..length]).name);
        }
        path
    }

    /// The entry's share of everything scanned, from 0 to 1.
    pub fn share(&self, id: &[usize]) -> f32 {
        match self.report.totals.bytes {
            0 => 0.0,
            total => (self.entry(id).totals.bytes as f64 / total as f64) as f32,
        }
    }

    pub fn is_expanded(&self, id: &[usize]) -> bool {
        self.expanded.contains(id)
    }

    /// Opens or closes an entry. Does nothing if it has no children.
    pub fn toggle(&mut self, id: &[usize]) {
        if self.entry(id).children.is_empty() {
            return;
        }
        if !self.expanded.remove(id) {
            self.expanded.insert(id.to_vec());
        }
        self.rebuild();
    }

    fn rebuild(&mut self) {
        let mut rows = Vec::new();
        // Pushed in reverse so that they come off the stack in order.
        let mut pending: Vec<Id> = (0..self.report.entries.len())
            .rev()
            .map(|i| vec![i])
            .collect();
        while let Some(id) = pending.pop() {
            if self.expanded.contains(&id) {
                for i in (0..self.entry(&id).children.len()).rev() {
                    let mut child = id.clone();
                    child.push(i);
                    pending.push(child);
                }
            }
            rows.push(id);
        }
        self.rows = rows;
    }
}

#[cfg(test)]
mod tests {
    use treeline::Totals;

    use super::*;

    fn entry(name: &str, bytes: u64, children: Vec<Entry>) -> Entry {
        Entry {
            name: name.into(),
            is_dir: !children.is_empty(),
            totals: Totals { bytes, files: 1 },
            incomplete: false,
            children,
        }
    }

    fn sample() -> Tree {
        let deeper = entry("deeper", 60, vec![entry("c", 60, vec![])]);
        let big = entry("big", 75, vec![deeper, entry("b", 15, vec![])]);
        let report = Report {
            entries: vec![big, entry("small", 25, vec![])],
            totals: Totals {
                bytes: 100,
                files: 3,
            },
            skipped: Vec::new(),
        };
        Tree::new(PathBuf::from("root"), report)
    }

    fn names(tree: &Tree) -> Vec<String> {
        tree.rows()
            .iter()
            .map(|id| tree.entry(id).name.to_string_lossy().into_owned())
            .collect()
    }

    #[test]
    fn starts_collapsed() {
        assert_eq!(names(&sample()), ["big", "small"]);
    }

    #[test]
    fn expanding_shows_children_in_place() {
        let mut tree = sample();

        tree.toggle(&[0]);
        tree.toggle(&[0, 0]);

        assert_eq!(names(&tree), ["big", "deeper", "c", "b", "small"]);
    }

    #[test]
    fn collapsing_a_folder_remembers_what_was_open_inside_it() {
        let mut tree = sample();
        tree.toggle(&[0]);
        tree.toggle(&[0, 0]);

        tree.toggle(&[0]);
        assert_eq!(names(&tree), ["big", "small"]);

        tree.toggle(&[0]);
        assert_eq!(names(&tree), ["big", "deeper", "c", "b", "small"]);
    }

    #[test]
    fn toggling_a_file_does_nothing() {
        let mut tree = sample();

        tree.toggle(&[1]);

        assert!(!tree.is_expanded(&[1]));
        assert_eq!(names(&tree), ["big", "small"]);
    }

    #[test]
    fn builds_paths_and_shares() {
        let tree = sample();

        let expected: PathBuf = ["root", "big", "deeper", "c"].iter().collect();
        assert_eq!(tree.path(&[0, 0, 0]), expected);
        assert_eq!(tree.share(&[1]), 0.25);
    }
}
