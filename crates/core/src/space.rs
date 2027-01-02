//! What takes up the space of a disk: the largest folders and files of a folder, without keeping the whole tree.
/// How many largest entries are kept for each folder.
pub const TOP: usize = 7;
/// Entries smaller than this are left out of the list.
pub const MIN_ENTRY: u64 = 1024 * 1024;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entry {
    pub name: String,
    pub path: String,
    pub size: u64,
    pub dir: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Summary {
    pub total: u64,
    pub entries: Vec<Entry>,
}

/// Keeps the largest `max` entries, in descending order. Memory stays bounded however many things are added.
#[derive(Clone, Debug)]
pub struct Top {
    max: usize,
    entries: Vec<Entry>,
}
impl Top {
    pub fn new(max: usize) -> Self {
        Top { max, entries: Vec::with_capacity(max) }
    }
    pub fn add(&mut self, entry: Entry) {
        if self.max == 0 {
            return;
        }
        if self.entries.len() == self.max && entry.size <= self.entries.last().map_or(0, |e| e.size) {
            return;
        }
        let at = self.entries.partition_point(|e| e.size > entry.size || (e.size == entry.size && e.name <= entry.name));
        self.entries.insert(at, entry);
        self.entries.truncate(self.max);
    }
    pub fn into_vec(self) -> Vec<Entry> {
        self.entries
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn e(name: &str, size: u64) -> Entry {
        Entry { name: name.into(), path: format!(r"C:/{name}"), size, dir: false }
    }
    #[test]
    fn only_the_largest_entries_stay_and_never_more_than_the_limit() {
        let mut top = Top::new(TOP);
        for i in 0..100u64 {
            top.add(e(&format!("f{i}"), i * 10));
        }
        let v = top.into_vec();
        assert_eq!(v.len(), TOP);
        assert!(v.windows(2).all(|w| w[0].size >= w[1].size));
        assert_eq!((v[0].size, v[TOP - 1].size), (990, 930));
        let mut small = Top::new(2);
        small.add(e("a", 5));
        small.add(e("b", 1));
        small.add(e("c", 3));
        assert_eq!(small.into_vec().iter().map(|e| e.name.as_str()).collect::<Vec<_>>(), ["a", "c"]);
    }
}
