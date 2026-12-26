/// Problems that did not stop the reading. A damaged file can have millions of one kind,
/// so each kind is counted and described by its first example.
#[derive(Default)]
pub struct Warnings(Vec<Kind>);

struct Kind {
    name: &'static str,
    count: usize,
    first: String,
}

impl Warnings {
    pub fn add(&mut self, name: &'static str, example: impl FnOnce() -> String) {
        match self.0.iter_mut().find(|kind| kind.name == name) {
            Some(kind) => kind.count += 1,
            None => self.0.push(Kind {
                name,
                count: 1,
                first: example(),
            }),
        }
    }

    pub fn into_lines(self) -> Vec<String> {
        let line = |Kind { name, count, first }| format!("{name}: {count}, first: {first}");
        self.0.into_iter().map(line).collect()
    }
}
