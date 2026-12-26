//! Which parts of the map are visible from where. `docs/formats/bsp-v20.md`, section 8.

use crate::record::Record;
use crate::warnings::Warnings;

const TABLE_ENTRY: usize = 8;

/// Sets stay packed: together they could take a lot of memory.
#[derive(Debug)]
pub struct Visibility {
    data: Vec<u8>,
    /// Where the set of each cluster starts. `None`: damaged, everything is visible.
    starts: Vec<Option<usize>>,
}

/// One bit per cluster.
#[derive(Debug, PartialEq)]
pub struct ClusterSet(Vec<u8>);

impl Visibility {
    /// `None` means that everything is visible.
    pub fn read(data: Vec<u8>, warnings: &mut Warnings) -> Option<Self> {
        if data.is_empty() {
            return None;
        }
        let Some(starts) = read_starts(&data, warnings) else {
            warnings.add("visibility is not used", || {
                "its table does not fit".to_owned()
            });
            return None;
        };
        Some(Self { data, starts })
    }

    pub fn clusters(&self) -> usize {
        self.starts.len()
    }

    /// Clusters that can be seen from `cluster`, which must be less than `clusters()`.
    /// After an error, treat everything as visible.
    pub fn visible_from(&self, cluster: usize) -> Result<ClusterSet, String> {
        let damaged = || format!("visibility of cluster {cluster} is damaged");
        let start = self.starts[cluster].ok_or_else(damaged)?;
        let mut packed = self.data[start..].iter();
        let mut set = vec![0; self.clusters().div_ceil(8)];
        let mut position = 0;
        while position < set.len() {
            match *packed.next().ok_or_else(damaged)? {
                0 => match *packed.next().ok_or_else(damaged)? {
                    0 => return Err(damaged()),
                    skipped => position += usize::from(skipped),
                },
                bits => {
                    set[position] = bits;
                    position += 1;
                }
            }
        }
        if let (Some(last), used @ 1..) = (set.last_mut(), self.clusters() % 8) {
            *last &= (1 << used) - 1;
        }
        set[cluster / 8] |= 1 << (cluster % 8);
        Ok(ClusterSet(set))
    }
}

fn read_starts(data: &[u8], warnings: &mut Warnings) -> Option<Vec<Option<usize>>> {
    let count = usize::try_from(Record(data.get(..4)?).i32(0)).ok()?;
    let table_end = 4 + TABLE_ENTRY as u64 * count as u64;
    let table = data.get(4..usize::try_from(table_end).ok()?)?;
    let sets = table_end as usize..data.len();
    let mut read = |number, value: i32, name| {
        let start = usize::try_from(value).ok().filter(|at| sets.contains(at));
        if start.is_none() {
            warnings.add(name, || format!("{number}: {value}"));
        }
        start
    };
    let starts = table.as_chunks::<TABLE_ENTRY>().0.iter().enumerate();
    let starts = starts.map(|(number, entry)| {
        let entry = Record(entry);
        // What can be heard is not needed yet, but wrong data is worth a word.
        read(number, entry.i32(4), "clusters without data about sound");
        read(
            number,
            entry.i32(0),
            "clusters without data about visibility",
        )
    });
    Some(starts.collect())
}

impl ClusterSet {
    pub fn contains(&self, cluster: usize) -> bool {
        self.0
            .get(cluster / 8)
            .is_some_and(|bits| bits & (1 << (cluster % 8)) != 0)
    }
}
