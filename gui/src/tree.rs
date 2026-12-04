//! Which parts of a scan are expanded, and the rows that makes visible.

use std::cmp::Ordering;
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

    /// Drops an entry that has gone from the disk, taking it out of every total
    /// above it. Ids from before this call no longer apply.
    pub fn remove(&mut self, id: &[usize]) {
        let gone = self.path(id);
        let (&index, above) = id.split_last().expect("an id is never empty");
        let removed = self.siblings(above).remove(index);
        self.renumber(above, |i| match i.cmp(&index) {
            Ordering::Less => Some(i),
            Ordering::Equal => None,
            Ordering::Greater => Some(i - 1),
        });

        let totals = &mut self.report.totals;
        totals.bytes = totals.bytes.saturating_sub(removed.totals.bytes);
        totals.files = totals.files.saturating_sub(removed.totals.files);
        self.report
            .skipped
            .retain(|skipped| !skipped.path.starts_with(&gone));

        // Deepest first, so that reordering one level leaves the ids above alone.
        for length in (1..=above.len()).rev() {
            let id = &above[..length];
            let path = self.path(id);
            let incomplete = self
                .report
                .skipped
                .iter()
                .any(|skipped| skipped.path.starts_with(&path));
            let (&from, parent) = id.split_last().expect("an id is never empty");
            let siblings = self.siblings(parent);
            let entry = &mut siblings[from];
            entry.totals.bytes = entry.totals.bytes.saturating_sub(removed.totals.bytes);
            entry.totals.files = entry.totals.files.saturating_sub(removed.totals.files);
            entry.incomplete = incomplete;

            // Now smaller, so it may belong further down.
            let to = from
                + siblings[from + 1..]
                    .iter()
                    .take_while(|other| goes_before(other, &siblings[from]))
                    .count();
            siblings[from..=to].rotate_left(1);
            self.renumber(parent, |i| {
                Some(if i == from {
                    to
                } else if i > from && i <= to {
                    i - 1
                } else {
                    i
                })
            });
        }
        self.rebuild();
    }

    /// The list holding the children of `parent`, which is empty for the top.
    fn siblings(&mut self, parent: &[usize]) -> &mut Vec<Entry> {
        parent
            .iter()
            .fold(&mut self.report.entries, |list, &i| &mut list[i].children)
    }

    /// Keeps the same entries open after the children of `parent` have moved.
    /// `moved` gives each child's new index, or `None` if it has gone.
    fn renumber(&mut self, parent: &[usize], moved: impl Fn(usize) -> Option<usize>) {
        let level = parent.len();
        self.expanded = std::mem::take(&mut self.expanded)
            .into_iter()
            .filter_map(|mut id| {
                if id.len() > level && id.starts_with(parent) {
                    id[level] = moved(id[level])?;
                }
                Some(id)
            })
            .collect();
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

/// The order the scanner lists entries in: largest first, then by name.
fn goes_before(a: &Entry, b: &Entry) -> bool {
    (b.totals.bytes, &a.name) < (a.totals.bytes, &b.name)
}

#[cfg(test)]
mod tests {
    use treeline::{Skipped, Totals};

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

    #[test]
    fn removing_an_entry_takes_it_out_of_the_totals() {
        let mut tree = sample();
        tree.toggle(&[0]);

        tree.remove(&[0, 1]);

        assert_eq!(names(&tree), ["big", "deeper", "small"]);
        assert_eq!(tree.entry(&[0]).totals.bytes, 60);
        assert_eq!(tree.report.totals.bytes, 85);
        assert_eq!(tree.report.totals.files, 2);
    }

    #[test]
    fn a_folder_that_shrinks_moves_down_and_stays_open() {
        let mut tree = sample();
        tree.toggle(&[0]);

        // Takes "big" from 75 to 15, below "small" at 25.
        tree.remove(&[0, 0]);

        assert_eq!(names(&tree), ["small", "big", "b"]);
        assert!(tree.is_expanded(&[1]));
    }

    #[test]
    fn open_folders_stay_open_when_an_earlier_one_goes() {
        let mut tree = sample();
        tree.toggle(&[0]);
        tree.toggle(&[0, 0]);

        tree.remove(&[1]);
        assert_eq!(names(&tree), ["big", "deeper", "c", "b"]);

        tree.remove(&[0]);
        assert!(names(&tree).is_empty());
        assert_eq!(tree.report.totals.bytes, 0);
    }

    #[test]
    fn removing_the_unreadable_part_clears_the_marks() {
        let mut tree = sample();
        tree.report.entries[0].incomplete = true;
        tree.report.entries[0].children[0].incomplete = true;
        tree.report.skipped.push(Skipped {
            path: tree.path(&[0, 0]),
            error: std::io::ErrorKind::PermissionDenied.into(),
        });

        tree.remove(&[0, 0]);

        assert!(tree.report.skipped.is_empty());
        assert!(!tree.entry(&[1]).incomplete);
    }
}
