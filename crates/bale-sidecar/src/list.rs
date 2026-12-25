// SPDX-License-Identifier: MPL-2.0
// Copyright (C) 2026 Bale contributors

//! `bale.list`: one folder of an open archive, sorted and filtered, a page at a time (FR-2).

use std::cmp::Ordering;
use std::collections::HashMap;
use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};

use bale_core::formats::{Entry, EntryKind};
use serde::{Deserialize, Serialize};
use srctool_sprout::RpcError;

use crate::open::{Archives, read_entries};

/// The most rows one answer carries.
const PAGE: usize = 1000;

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Row {
    pub path: String,
    pub is_dir: bool,
    /// `None` where the format does not say.
    pub size: Option<u64>,
    pub packed: Option<u64>,
    /// Milliseconds since 1970.
    pub modified: Option<u64>,
    pub encrypted: bool,
}

/// Every folder of an archive with the rows in it, built once from the flat entry list.
#[derive(Default)]
pub struct Tree(HashMap<String, Vec<Row>>);

/// The name as it is browsed: one kind of separator, no empty or `.` parts.
fn parts(path: &str) -> Vec<&str> {
    path.split(['/', '\\'])
        .filter(|p| !p.is_empty() && *p != ".")
        .collect()
}

fn millis(time: SystemTime) -> Option<u64> {
    let since = time.duration_since(UNIX_EPOCH).ok()?;
    u64::try_from(since.as_millis()).ok()
}

fn add(sum: Option<u64>, more: Option<u64>) -> Option<u64> {
    match (sum, more) {
        (Some(a), Some(b)) => Some(a.saturating_add(b)),
        _ => None,
    }
}

impl Tree {
    pub fn new(entries: &[Entry]) -> Self {
        let mut folders: HashMap<String, Vec<Row>> = HashMap::new();
        folders.insert(String::new(), Vec::new());
        // Where a folder's own row is, so entries under it can add to its size.
        let mut at: HashMap<String, (String, usize)> = HashMap::new();
        for entry in entries {
            let parts = parts(&entry.path);
            let Some(last) = parts.len().checked_sub(1) else {
                continue;
            };
            let is_dir = entry.kind == EntryKind::Dir;
            let mut parent = String::new();
            for (depth, name) in parts.iter().enumerate() {
                let path = if parent.is_empty() {
                    (*name).to_string()
                } else {
                    format!("{parent}/{name}")
                };
                if depth < last || is_dir {
                    // A folder, named by an entry or only implied by one.
                    if !at.contains_key(&path) {
                        let rows = folders.entry(parent.clone()).or_default();
                        rows.push(Row {
                            path: path.clone(),
                            is_dir: true,
                            size: Some(0),
                            packed: Some(0),
                            modified: None,
                            encrypted: false,
                        });
                        at.insert(path.clone(), (parent.clone(), rows.len() - 1));
                        folders.entry(path.clone()).or_default();
                    }
                    let (folder, index) = &at[&path];
                    if let Some(row) = folders.get_mut(folder).map(|r| &mut r[*index]) {
                        if depth < last {
                            row.size = add(row.size, entry.size);
                            row.packed = add(row.packed, entry.packed);
                            row.encrypted |= entry.encrypted;
                        } else {
                            row.modified = entry.modified.and_then(millis);
                        }
                    }
                } else {
                    folders.entry(parent.clone()).or_default().push(Row {
                        path: path.clone(),
                        is_dir: false,
                        size: entry.size,
                        packed: entry.packed,
                        modified: entry.modified.and_then(millis),
                        encrypted: entry.encrypted,
                    });
                }
                parent = path;
            }
        }
        Self(folders)
    }

    /// The page asked for and how many rows there are in all. Folders come first.
    pub fn page(
        &self,
        dir: &str,
        sort: &str,
        filter: &str,
        from: usize,
        count: usize,
    ) -> (Vec<Row>, usize) {
        let dir = parts(dir).join("/");
        let filter = filter.to_lowercase();
        let mut rows: Vec<&Row> = self
            .0
            .get(&dir)
            .into_iter()
            .flatten()
            .filter(|r| filter.is_empty() || name(r).to_lowercase().contains(&filter))
            .collect();
        let (column, descending) = match sort.strip_prefix('-') {
            Some(column) => (column, true),
            None => (sort, false),
        };
        rows.sort_by(|a, b| {
            b.is_dir.cmp(&a.is_dir).then_with(|| {
                let order = by(column, a, b).then_with(|| natural(a, b));
                if descending { order.reverse() } else { order }
            })
        });
        let total = rows.len();
        let page = rows
            .into_iter()
            .skip(from)
            .take(count.min(PAGE))
            .cloned()
            .collect();
        (page, total)
    }
}

fn name(row: &Row) -> &str {
    row.path.rsplit('/').next().unwrap_or(&row.path)
}

fn natural(a: &Row, b: &Row) -> Ordering {
    name(a)
        .to_lowercase()
        .cmp(&name(b).to_lowercase())
        .then_with(|| a.path.cmp(&b.path))
}

/// Packed size over size; what has no size sorts last.
fn ratio(row: &Row) -> u64 {
    match (row.packed, row.size) {
        (Some(packed), Some(size)) if size > 0 => packed.saturating_mul(10_000) / size,
        _ => u64::MAX,
    }
}

fn by(column: &str, a: &Row, b: &Row) -> Ordering {
    match column {
        "size" => a.size.cmp(&b.size),
        "packed" => a.packed.cmp(&b.packed),
        "ratio" => ratio(a).cmp(&ratio(b)),
        "modified" => a.modified.cmp(&b.modified),
        _ => Ordering::Equal,
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ListParams {
    archive_id: String,
    #[serde(default)]
    dir: String,
    #[serde(default)]
    sort: String,
    #[serde(default)]
    filter: String,
    #[serde(default)]
    from: usize,
    count: Option<usize>,
}

#[derive(Serialize)]
pub struct Listing {
    entries: Vec<Row>,
    total: usize,
}

pub async fn list(params: ListParams, archives: Arc<Archives>) -> Result<Listing, RpcError> {
    let tree = read_entries(&archives, &params.archive_id).await?;
    let (entries, total) = tree.page(
        &params.dir,
        &params.sort,
        &params.filter,
        params.from,
        params.count.unwrap_or(PAGE),
    );
    Ok(Listing { entries, total })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    fn file(path: &str, size: u64, packed: u64, second: u64) -> Entry {
        let mut entry = Entry::file(path, size);
        entry.packed = Some(packed);
        entry.modified = Some(UNIX_EPOCH + Duration::from_secs(second));
        entry
    }

    fn tree() -> Tree {
        Tree::new(&[
            file("b.txt", 10, 9, 3),
            file("docs/readme.md", 100, 40, 1),
            file("docs/guide/a.md", 1, 1, 1),
            file("A.txt", 30, 3, 2),
            Entry::dir("empty/"),
        ])
    }

    fn names(tree: &Tree, dir: &str, sort: &str, filter: &str) -> Vec<String> {
        let (rows, _) = tree.page(dir, sort, filter, 0, 100);
        rows.iter().map(|r| name(r).to_string()).collect()
    }

    #[test]
    fn fr2_folders_first() {
        let tree = tree();
        assert_eq!(
            names(&tree, "", "name", ""),
            ["docs", "empty", "A.txt", "b.txt"]
        );
        assert_eq!(
            names(&tree, "", "-name", ""),
            ["empty", "docs", "b.txt", "A.txt"]
        );
        assert_eq!(names(&tree, "docs/", "name", ""), ["guide", "readme.md"]);
    }

    #[test]
    fn fr2_filter() {
        let tree = tree();
        assert_eq!(names(&tree, "", "name", "a.T"), ["A.txt"]);
        assert_eq!(names(&tree, "docs", "name", "read"), ["readme.md"]);
    }

    #[test]
    fn fr2_sorts_by_each_column() {
        let tree = tree();
        let files = |sort| names(&tree, "", sort, "txt");
        assert_eq!(files("size"), ["b.txt", "A.txt"]);
        assert_eq!(files("packed"), ["A.txt", "b.txt"]);
        assert_eq!(files("ratio"), ["A.txt", "b.txt"]);
        assert_eq!(files("modified"), ["A.txt", "b.txt"]);
        assert_eq!(files("-size"), ["A.txt", "b.txt"]);
    }

    #[test]
    fn fr2_a_folder_adds_up_what_is_in_it() {
        let (rows, total) = tree().page("", "name", "docs", 0, 10);
        assert_eq!(
            (total, rows[0].size, rows[0].packed),
            (1, Some(101), Some(41))
        );
    }

    #[test]
    fn fr2_pages_and_counts() {
        let entries: Vec<Entry> = (0..2500)
            .map(|n| Entry::file(&format!("f{n:04}"), 1))
            .collect();
        let (rows, total) = Tree::new(&entries).page("", "name", "", 2000, 5000);
        assert_eq!((rows.len(), total), (500, 2500));
        assert_eq!(rows[0].path, "f2000");
    }
}
