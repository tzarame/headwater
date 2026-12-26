//! How a state gets into a save and back, every number exactly as it was. `docs/behaviour/menu-saves.md`,
//! 3.4 and 4.1.
//!
//! [`keep!`](crate::keep) stands below the definition of each type and names all of its fields. Writing
//! takes a value apart completely and reading puts it together from the same list, so a new field does
//! not compile until somebody has decided what becomes of it:
//!
//! - in the first list: it is kept;
//! - under `new`: it begins like this after loading, because it can be found out again;
//! - under `later`, for kinds and for the state of the whole game: nobody can keep it yet, and a game
//!   that has it gets no full save.
//!
//! ```
//! use headwater_world::keep;
//!
//! struct Relay { is_on: bool, uses: u32, before: u32 }
//! keep!(struct Relay { is_on, uses } new { before: uses });
//! enum Kind { Other, Relay(Relay), Ladder { ends: [f64; 2], is_on: bool }, Scene(String) }
//! keep!(enum Kind { Other, Relay(relay), Ladder { ends, is_on } } later { Scene });
//! ```
//!
//! A field that nobody has thought of:
//!
//! ```compile_fail,E0027
//! # use headwater_world::keep;
//! struct Relay { is_on: bool, uses: u32, before: u32, by: u32 }
//! keep!(struct Relay { is_on, uses } new { before: uses });
//! ```
//!
//! And a kind:
//!
//! ```compile_fail,E0004
//! # use headwater_world::keep;
//! enum Kind { Other, Relay(bool), Scene(String), Script(String) }
//! keep!(enum Kind { Other, Relay(relay) } later { Scene });
//! ```
//!
//! What all these lists say together is the version of the format ([`Shape::version`]): nobody has to
//! raise a number.

use std::any::type_name;
use std::cell::Cell;
use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::rc::Rc;
use std::sync::{Arc, Mutex};

use glam::{DAffine3, DQuat, DVec2, DVec3, Vec3};
use headwater_formats::bsp::Entity;
use headwater_formats::crc32;
use headwater_formats::graph::Means;

pub trait Keep: Sized {
    /// Tells what is written.
    fn shape(shape: &mut Shape);
    fn put(&self, to: &mut Writer);
    fn take(from: &mut Reader) -> Result<Self, String>;
}

/// The names of all fields and kinds that are written, in their order.
#[derive(Default)]
pub struct Shape {
    known: BTreeSet<&'static str>,
    text: String,
}

impl Shape {
    /// Names a type. Returns `false` if its fields are known already.
    pub fn begin<T>(&mut self, name: &str) -> bool {
        self.text += name;
        self.text.push(' ');
        self.known.insert(type_name::<T>())
    }

    /// The type that a function gives, which is never called.
    pub fn add<S, T: Keep>(&mut self, _: impl Fn(S) -> T) {
        T::shape(self);
    }

    pub fn version(&self) -> u32 {
        crc32(self.text.as_bytes())
    }
}

#[derive(Default)]
pub struct Writer {
    pub bytes: Vec<u8>,
    /// Something that nobody can keep yet.
    pub refusal: Option<String>,
    /// Where each field begins, for [`differences`]. `None` if nobody asks.
    pub marks: Option<Vec<(usize, String)>>,
    /// Where the fractions are, if somebody asks.
    fractions: Vec<usize>,
}

impl Writer {
    /// For [`differences`].
    pub fn with_marks() -> Self {
        Self {
            marks: Some(Vec::new()),
            ..Self::default()
        }
    }

    pub fn refuse(&mut self, what: &str) {
        self.refusal.get_or_insert_with(|| what.to_owned());
    }

    pub fn mark(&mut self, name: impl FnOnce() -> String) {
        if let Some(marks) = &mut self.marks {
            marks.push((self.bytes.len(), name()));
        }
    }
}

pub struct Reader<'a> {
    pub bytes: &'a [u8],
}

impl Reader<'_> {
    fn next<const N: usize>(&mut self) -> Result<[u8; N], String> {
        let (first, rest) = self.bytes.split_first_chunk().ok_or("the end is missing")?;
        self.bytes = rest;
        Ok(*first)
    }

    /// How many things or bytes follow. Each of them takes at least one byte.
    fn count(&mut self) -> Result<usize, String> {
        let count = u32::take(self)? as usize;
        let is_there = count <= self.bytes.len();
        is_there.then_some(count).ok_or("the end is missing".into())
    }

    /// A field, or why it cannot be read.
    pub fn field<T: Keep>(&mut self, name: &str) -> Result<T, String> {
        T::take(self).map_err(|reason| format!("{name}: {reason}"))
    }
}

/// Something in two states that is not the same.
#[derive(Debug, PartialEq)]
pub struct Difference {
    /// Of the field.
    pub name: String,
    /// What both say, numbers as numbers.
    pub sayings: [String; 2],
    /// The largest difference of two fractions. `None` if something else is another one too.
    pub far: Option<f64>,
}

/// Where two states are different that were written with marks.
pub fn differences(a: &Writer, b: &Writer) -> Vec<Difference> {
    let parts = |own: &Writer| -> Vec<(String, std::ops::Range<usize>)> {
        let marks = own.marks.iter().flatten();
        let ends = marks.clone().skip(1).map(|(at, _)| *at);
        let ends = ends.chain([own.bytes.len()]);
        let parts = marks.zip(ends);
        parts
            .map(|((at, name), end)| (name.clone(), *at..end))
            .collect()
    };
    let new = |name: String, sayings: [String; 2]| Difference {
        name,
        sayings,
        far: None,
    };
    let mut found = Vec::new();
    let mut thing = String::new();
    let (parts_a, parts_b) = (parts(a), parts(b));
    let counts = [parts_a.len(), parts_b.len()];
    for ((name, own), (other_name, other)) in parts_a.into_iter().zip(parts_b) {
        if name.starts_with('#') {
            thing.clone_from(&name);
        }
        if name != other_name {
            found.push(new(format!("{thing} order"), [name, other_name]));
            return found;
        }
        let bytes = [&a.bytes[own.clone()], &b.bytes[other.clone()]];
        if bytes[0] != bytes[1] {
            found.push(Difference {
                far: farthest([(a, own), (b, other)]),
                ..new(format!("{thing} {name}"), bytes.map(readable))
            });
        }
    }
    if counts[0] != counts[1] {
        found.push(new("fields".into(), counts.map(|count| count.to_string())));
    }
    found
}

fn farthest(both: [(&Writer, std::ops::Range<usize>); 2]) -> Option<f64> {
    // The bytes of fractions apart from all others.
    let [one, other] = both.map(|(own, range)| {
        let first = own.fractions.partition_point(|at| *at < range.start);
        let fractions = own.fractions[first..].iter();
        let fractions = fractions.take_while(|at| **at < range.end);
        let (mut rest, mut numbers, mut at) = (Vec::<u8>::new(), Vec::new(), range.start);
        for place in fractions {
            rest.extend(&own.bytes[at..*place]);
            at = place + size_of::<f64>();
            let number = own.bytes[*place..at].try_into().expect("so long it is");
            numbers.push(f64::from_be_bytes(number));
        }
        rest.extend(&own.bytes[at..range.end]);
        (rest, numbers)
    });
    let ways = one.1.iter().zip(&other.1).map(|(a, b)| (a - b).abs());
    (one.0 == other.0 && one.1.len() == other.1.len()).then(|| ways.fold(0.0, f64::max))
}

fn readable(bytes: &[u8]) -> String {
    let (numbers, rest) = bytes.as_chunks::<8>();
    let numbers = numbers.iter().map(|own| f64::from_be_bytes(*own));
    // Whole numbers would be very small ones here.
    let is_likely = |n: &f64| *n == 0.0 || (1e-99..1e9).contains(&n.abs());
    if rest.is_empty() && numbers.len() > 0 && numbers.clone().all(|n| is_likely(&n)) {
        return format!("{:?}", numbers.collect::<Vec<_>>());
    }
    format!("{bytes:?} {:?}", String::from_utf8_lossy(bytes))
}

/// Says for a type what a save keeps of it. See the beginning of this file.
#[macro_export]
macro_rules! keep {
    (struct $name:ident { $($field:ident),* $(,)? }
        $(new { $($new:ident: $value:expr),* $(,)? })?
    ) => {
        impl $crate::keep::Keep for $name {
            fn shape(shape: &mut $crate::keep::Shape) {
                if shape.begin::<Self>(stringify!($name)) {
                    shape.begin::<()>(stringify!($($field)*));
                    $(shape.add(|own: Self| own.$field);)*
                }
            }

            fn put(&self, to: &mut $crate::keep::Writer) {
                let Self { $($field,)* $($($new: _,)*)? } = self;
                $(
                    to.mark(|| concat!(stringify!($name), ".", stringify!($field)).to_owned());
                    $crate::keep::Keep::put($field, to);
                )*
            }

            fn take(from: &mut $crate::keep::Reader) -> Result<Self, String> {
                $(let $field = from.field(concat!(stringify!($name), ".", stringify!($field)))?;)*
                Ok(Self { $($($new: $value,)*)? $($field,)* })
            }
        }
    };
    (struct $name:ident($($item:ident),+)) => {
        impl $crate::keep::Keep for $name {
            fn shape(shape: &mut $crate::keep::Shape) {
                if shape.begin::<Self>(stringify!($name)) {
                    shape.add(|Self($($item),+): Self| ($($item,)+));
                }
            }

            fn put(&self, to: &mut $crate::keep::Writer) {
                let Self($($item),+) = self;
                $($crate::keep::Keep::put($item, to);)+
            }

            fn take(from: &mut $crate::keep::Reader) -> Result<Self, String> {
                $(let $item = from.field(stringify!($name))?;)+
                Ok(Self($($item),+))
            }
        }
    };
    (enum $name:ident {
        $($kind:ident $(($($item:ident),+))? $({ $($field:ident),+ $(,)? })?),* $(,)?
    } $(later { $($later:ident),* $(,)? })?) => {
        const _: () = {
            enum Number { $($kind),* }

            impl $crate::keep::Keep for $name {
                #[allow(unreachable_patterns)]
                fn shape(shape: &mut $crate::keep::Shape) {
                    if shape.begin::<Self>(stringify!($name)) {
                        $(
                            shape.begin::<()>(stringify!($kind $({ $($field)+ })?));
                            $(shape.add(|own: Self| match own {
                                Self::$kind($($item),+) => ($($item,)+),
                                _ => unreachable!(),
                            });)?
                            $(shape.add(|own: Self| match own {
                                Self::$kind { $($field),+ } => ($($field,)+),
                                _ => unreachable!(),
                            });)?
                        )*
                    }
                }

                fn put(&self, to: &mut $crate::keep::Writer) {
                    match self {
                        $(Self::$kind $(($($item),+))? $({ $($field),+ })? => {
                            $crate::keep::Keep::put(&(Number::$kind as u8), to);
                            $($($crate::keep::Keep::put($item, to);)+)?
                            $($(
                                to.mark(|| {
                                    concat!(stringify!($kind), ".", stringify!($field)).to_owned()
                                });
                                $crate::keep::Keep::put($field, to);
                            )+)?
                        })*
                        $($(Self::$later { .. } => to.refuse(stringify!($later)),)*)?
                    }
                }

                fn take(from: &mut $crate::keep::Reader) -> Result<Self, String> {
                    let number: u8 = from.field(stringify!($name))?;
                    $(if number == Number::$kind as u8 {
                        $($(let $item = from.field(stringify!($kind))?;)+)?
                        $($(let $field = from.field(stringify!($kind))?;)+)?
                        return Ok(Self::$kind $(($($item),+))? $({ $($field),+ })?);
                    })*
                    Err(format!("there is no {} {number}", stringify!($name)))
                }
            }
        };
    };
    // The state of something that is made from the map first. What is `left` stays as that made it, or
    // is written by hand next to this list. What is under `later` has to be empty.
    (state $name:ident { $($field:ident),* $(,)? } left { $($left:ident),* $(,)? }
        $(later { $($later:ident),* $(,)? })?
    ) => {
        impl $name {
            fn shape_state(shape: &mut $crate::keep::Shape) {
                shape.begin::<()>(stringify!($name $($field)*));
                $(shape.add(|own: Self| own.$field);)*
            }

            /// Never called. Of all errors about a field that nobody has thought of this one names it.
            #[allow(dead_code)]
            fn every_field(own: Self) -> Self {
                Self {
                    $($field: own.$field,)*
                    $($left: own.$left,)*
                    $($($later: own.$later,)*)?
                }
            }

            fn put_state(&self, to: &mut $crate::keep::Writer) {
                let Self { $($field,)* $($left: _,)* $($($later,)*)? } = self;
                $(
                    to.mark(|| concat!(stringify!($name), ".", stringify!($field)).to_owned());
                    $crate::keep::Keep::put($field, to);
                )*
                $($(if !$later.is_empty() {
                    to.refuse(stringify!($later));
                })*)?
            }

            fn take_state(&mut self, from: &mut $crate::keep::Reader) -> Result<(), String> {
                $(self.$field = from.field(stringify!($field))?;)*
                Ok(())
            }
        }
    };
}

macro_rules! numbers {
    ($($number:ty)*) => {$(
        impl Keep for $number {
            fn shape(shape: &mut Shape) {
                shape.begin::<Self>(stringify!($number));
            }

            fn put(&self, to: &mut Writer) {
                to.bytes.extend_from_slice(&self.to_be_bytes());
            }

            fn take(from: &mut Reader) -> Result<Self, String> {
                from.next().map(Self::from_be_bytes)
            }
        }
    )*};
}
numbers!(u8 u32 u64 i32 i64);

macro_rules! fractions {
    ($($number:ty)*) => {$(
        impl Keep for $number {
            fn shape(shape: &mut Shape) {
                shape.begin::<Self>(stringify!($number));
            }

            fn put(&self, to: &mut Writer) {
                if to.marks.is_some() && size_of::<Self>() == size_of::<f64>() {
                    to.fractions.push(to.bytes.len());
                }
                to.bytes.extend_from_slice(&self.to_be_bytes());
            }

            fn take(from: &mut Reader) -> Result<Self, String> {
                let number = Self::from_be_bytes(from.next()?);
                (!number.is_nan()).then_some(number).ok_or("this is no number".into())
            }
        }
    )*};
}
fractions!(f32 f64);

/// For types that are written as another one: its name, how to get there and back.
macro_rules! written_as {
    ($($own:ty, $other:ty, $there:expr, $back:expr;)*) => {$(
        impl Keep for $own {
            fn shape(shape: &mut Shape) {
                shape.begin::<Self>(stringify!($own));
            }

            fn put(&self, to: &mut Writer) {
                let there: fn(&Self) -> $other = $there;
                there(self).put(to);
            }

            fn take(from: &mut Reader) -> Result<Self, String> {
                let back: fn($other) -> Result<Self, String> = $back;
                back(Keep::take(from)?)
            }
        }
    )*};
}
written_as! {
    usize, u64, |own| *own as u64, |own| own.try_into().map_err(|_| "too large".into());
    bool, u8, |own| u8::from(*own), |own| match own {
        0 => Ok(false),
        1 => Ok(true),
        _ => Err("neither yes nor no".into()),
    };
    // Whoever shares it has one of their own afterwards.
    Cell<usize>, usize, |own| own.get(), |own| Ok(Cell::new(own));
    DVec2, [f64; 2], |own| own.to_array(), |own| Ok(own.into());
    DVec3, [f64; 3], |own| own.to_array(), |own| Ok(own.into());
    Vec3, [f32; 3], |own| own.to_array(), |own| Ok(own.into());
    DQuat, [f64; 4], |own| own.to_array(), |own| Ok(DQuat::from_array(own));
    DAffine3, [f64; 12], |own| own.to_cols_array(), |own| Ok(DAffine3::from_cols_array(&own));
    &'static str, String, |own| (*own).to_owned(), |own| Ok(word(own));
    &'static [&'static str], Vec<&'static str>, |own| own.to_vec(), |own| Ok(words(own));
}

/// Words that the code itself has. shortcut: they stay in memory for good, and there are only as many as
/// the code names; look them up in tables if a save can ever bring others.
fn word(own: String) -> &'static str {
    static KNOWN: Mutex<BTreeSet<&str>> = Mutex::new(BTreeSet::new());
    let mut known = KNOWN.lock().expect("nothing fails here");
    if let Some(word) = known.get(&*own) {
        return word;
    }
    let word: &'static str = Box::leak(own.into());
    known.insert(word);
    word
}

fn words(own: Vec<&'static str>) -> &'static [&'static str] {
    static KNOWN: Mutex<BTreeSet<&[&str]>> = Mutex::new(BTreeSet::new());
    let mut known = KNOWN.lock().expect("nothing fails here");
    if let Some(words) = known.get(&*own) {
        return words;
    }
    let words: &'static [&'static str] = Box::leak(own.into());
    known.insert(words);
    words
}

crate::keep!(
    enum Means {
        Walk,
        Leap,
        Climb,
    }
);

crate::keep!(struct Entity { pairs, model });

impl Keep for String {
    fn shape(shape: &mut Shape) {
        shape.begin::<Self>("String");
    }

    fn put(&self, to: &mut Writer) {
        (self.len() as u32).put(to);
        to.bytes.extend_from_slice(self.as_bytes());
    }

    fn take(from: &mut Reader) -> Result<Self, String> {
        let count = from.count()?;
        let (own, rest) = from.bytes.split_at(count);
        from.bytes = rest;
        String::from_utf8(own.to_vec()).map_err(|_| "this is no text".into())
    }
}

impl<T: Keep> Keep for Option<T> {
    fn shape(shape: &mut Shape) {
        shape.begin::<Self>("Option");
        T::shape(shape);
    }

    fn put(&self, to: &mut Writer) {
        self.is_some().put(to);
        if let Some(own) = self {
            own.put(to);
        }
    }

    fn take(from: &mut Reader) -> Result<Self, String> {
        bool::take(from)?.then(|| T::take(from)).transpose()
    }
}

macro_rules! holders {
    ($($name:ident)*) => {$(
        impl<T: Keep> Keep for $name<T> {
            fn shape(shape: &mut Shape) {
                T::shape(shape);
            }

            fn put(&self, to: &mut Writer) {
                T::put(self, to);
            }

            fn take(from: &mut Reader) -> Result<Self, String> {
                T::take(from).map(Self::new)
            }
        }
    )*};
}
holders!(Arc Box Rc);

impl<T: Keep, const N: usize> Keep for [T; N] {
    fn shape(shape: &mut Shape) {
        shape.begin::<Self>(&N.to_string());
        T::shape(shape);
    }

    fn put(&self, to: &mut Writer) {
        self.iter().for_each(|own| own.put(to));
    }

    fn take(from: &mut Reader) -> Result<Self, String> {
        let all: Vec<T> = (0..N).map(|_| T::take(from)).collect::<Result<_, _>>()?;
        all.try_into().map_err(|_| "a wrong number".into())
    }
}

/// Several of the same: how many, and then one after the other in their order.
macro_rules! lists {
    ($($name:ident: $first:ident $(+ $more:ident)*;)*) => {$(
        impl<T: $first $(+ $more)*> Keep for $name<T> {
            fn shape(shape: &mut Shape) {
                shape.begin::<Self>(stringify!($name));
                T::shape(shape);
            }

            fn put(&self, to: &mut Writer) {
                (self.len() as u32).put(to);
                self.iter().for_each(|own| own.put(to));
            }

            fn take(from: &mut Reader) -> Result<Self, String> {
                let count = from.count()?;
                (0..count).map(|_| T::take(from)).collect()
            }
        }
    )*};
}
lists! {
    Vec: Keep;
    VecDeque: Keep;
    BTreeSet: Keep + Ord;
}

impl<K: Keep + Ord, V: Keep> Keep for BTreeMap<K, V> {
    fn shape(shape: &mut Shape) {
        shape.begin::<Self>("BTreeMap");
        K::shape(shape);
        V::shape(shape);
    }

    fn put(&self, to: &mut Writer) {
        (self.len() as u32).put(to);
        for (key, value) in self {
            key.put(to);
            value.put(to);
        }
    }

    fn take(from: &mut Reader) -> Result<Self, String> {
        let count = from.count()?;
        (0..count).map(|_| Keep::take(from)).collect()
    }
}

macro_rules! tuples {
    ($(($($item:ident $number:tt)+))*) => {$(
        impl<$($item: Keep),+> Keep for ($($item,)+) {
            fn shape(shape: &mut Shape) {
                $($item::shape(shape);)+
            }

            fn put(&self, to: &mut Writer) {
                $(self.$number.put(to);)+
            }

            fn take(from: &mut Reader) -> Result<Self, String> {
                Ok(($($item::take(from)?,)+))
            }
        }
    )*};
}
tuples! {
    (A 0)
    (A 0 B 1)
    (A 0 B 1 C 2)
    (A 0 B 1 C 2 D 3)
    (A 0 B 1 C 2 D 3 E 4)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Clone, Debug, Default, PartialEq)]
    struct Whole {
        name: String,
        numbers: [f64; 2],
        next: Option<Box<Whole>>,
        kinds: Vec<Kind>,
        seen: u32,
    }
    keep!(struct Whole { name, numbers, next, kinds } new { seen: String::len(&name) as u32 });

    #[derive(Clone, Debug, PartialEq)]
    enum Kind {
        Plain,
        Pair(u8, &'static str),
        Named {
            is_on: bool,
            all: BTreeMap<u32, DVec3>,
        },
        Newer(u8),
        Newest {
            one: u8,
        },
    }
    keep!(enum Kind { Plain, Pair(a, b), Named { is_on, all } } later { Newer, Newest });

    fn whole() -> Whole {
        let named = Kind::Named {
            is_on: true,
            all: [(7, DVec3::new(-0.0, 1e-300, f64::MAX))].into(),
        };
        let inner = Whole {
            kinds: vec![Kind::Plain, named, Kind::Pair(9, "word")],
            ..Whole::default()
        };
        Whole {
            name: "ä name".to_owned(),
            numbers: [0.1 + 0.2, f64::INFINITY],
            next: Some(inner.into()),
            kinds: Vec::new(),
            seen: 7,
        }
    }

    fn version<T: Keep>() -> u32 {
        let mut shape = Shape::default();
        T::shape(&mut shape);
        shape.version()
    }

    #[test]
    fn everything_comes_back_as_it_was() {
        let mut to = Writer::default();
        whole().put(&mut to);
        assert_eq!(to.refusal, None);
        let mut from = Reader { bytes: &to.bytes };
        assert_eq!(Whole::take(&mut from), Ok(whole()));
        assert!(from.bytes.is_empty());

        for newer in [Kind::Newer(1), Kind::Newest { one: 1 }] {
            newer.put(&mut to);
        }
        assert_eq!(to.refusal.as_deref(), Some("Newer"));
    }

    #[test]
    fn any_damage_is_an_error_or_another_state() {
        let mut to = Writer::default();
        whole().put(&mut to);
        for end in 0..to.bytes.len() {
            let bytes = &to.bytes[..end];
            assert!(Whole::take(&mut Reader { bytes }).is_err());
        }
        for place in 0..to.bytes.len() {
            for value in [0, 1, 0x7f, 0xff] {
                let mut bytes = to.bytes.clone();
                bytes[place] = value;
                let _ = Whole::take(&mut Reader { bytes: &bytes });
            }
        }
        let no_number = f64::NAN.to_be_bytes();
        assert!(f64::take(&mut Reader { bytes: &no_number }).is_err());
    }

    /// Types with the same fields and other names or numbers in them are another format.
    #[test]
    fn the_version_follows_every_field() {
        mod other {

            pub struct Whole {
                name: String,
                numbers: [f32; 2],
            }
            keep!(struct Whole { name, numbers });

            pub struct Outer {
                whole: Whole,
            }
            keep!(struct Outer { whole });

            pub mod third {

                pub struct Whole {
                    name: String,
                    numbers: [f64; 2],
                }
                keep!(struct Whole { name, numbers });

                pub struct Outer {
                    whole: Whole,
                }
                keep!(struct Outer { whole });
            }
        }
        let versions = [
            version::<Whole>(),
            version::<other::Whole>(),
            version::<other::third::Whole>(),
            version::<other::Outer>(),
            version::<other::third::Outer>(),
        ];
        assert_eq!(BTreeSet::from(versions).len(), versions.len());
        assert_eq!(version::<Whole>(), versions[0]);
    }

    #[test]
    fn two_states_are_compared_by_their_fields() {
        let written = |own: &Whole| {
            let mut to = Writer::with_marks();
            own.put(&mut to);
            to
        };
        let mut other = whole();
        assert_eq!(differences(&written(&whole()), &written(&other)), []);
        other.next.as_mut().unwrap().numbers[1] = 2.5;
        let found = differences(&written(&whole()), &written(&other));
        let expected = Difference {
            name: " Whole.numbers".to_owned(),
            sayings: ["[0.0, 0.0]", "[0.0, 2.5]"].map(str::to_owned),
            far: Some(2.5),
        };
        assert_eq!(found, [expected]);
    }
}
