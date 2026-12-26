//! Names of files inside a game. Rules: `docs/formats/game-content.md`, section 4.2.

use std::fmt;

/// A relative file name with `/` between folders that cannot lead out of the place it is looked up in.
/// Not always UTF-8: names come from game data as raw bytes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GamePath {
    original: Vec<u8>,
    lowercase: Vec<u8>,
}

impl GamePath {
    pub fn new(name: impl AsRef<[u8]>) -> Result<Self, String> {
        let name = name.as_ref();
        let fail = |reason| Err(format!("bad file name {}: {reason}", printable(name)));
        let is_separator = |byte: &u8| matches!(byte, b'/' | b'\\');

        if name.first().is_some_and(is_separator)
            || matches!(name, [drive, b':', ..] if drive.is_ascii_alphabetic())
        {
            return fail("it is absolute");
        }
        if name.contains(&0) {
            return fail("it contains a zero byte");
        }
        let mut original = Vec::with_capacity(name.len());
        for part in name.split(is_separator) {
            match part {
                b"" | b"." => continue,
                b".." => return fail("it contains `..`"),
                _ => {}
            }
            if !original.is_empty() {
                original.push(b'/');
            }
            original.extend(part);
        }
        if original.is_empty() {
            return fail("it is empty");
        }
        let lowercase = original.to_ascii_lowercase();
        Ok(Self {
            original,
            lowercase,
        })
    }

    /// Folders and the file name, in the case they were given.
    pub fn parts(&self) -> Vec<&[u8]> {
        self.original.split(|&byte| byte == b'/').collect()
    }

    /// The form in which names are compared.
    pub fn lowercase(&self) -> &[u8] {
        &self.lowercase
    }
}

impl fmt::Display for GamePath {
    fn fmt(&self, formatter: &mut fmt::Formatter) -> fmt::Result {
        formatter.write_str(&printable(&self.original))
    }
}

/// Text for a message. Names in damaged files can hold anything, including terminal control codes.
pub fn printable(name: &[u8]) -> String {
    String::from_utf8_lossy(name)
        .chars()
        .map(|c| if c.is_control() { '\u{fffd}' } else { c })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn separators_and_case_do_not_matter() {
        for name in [
            r"Brick\Wall01",
            "brick/wall01",
            "./BRICK//wall01/",
            r"brick\/wall01",
        ] {
            assert_eq!(
                GamePath::new(name).unwrap().lowercase(),
                b"brick/wall01",
                "{name}"
            );
        }
        let path = GamePath::new(r"Brick\Wall01").unwrap();
        assert_eq!(path.parts(), [b"Brick".as_slice(), b"Wall01"]);
        // Only A-Z is folded: the rules for other letters are unknown.
        assert_eq!(GamePath::new(b"\xc4A").unwrap().lowercase(), b"\xc4a");
    }

    #[test]
    fn names_leading_outside_are_rejected() {
        for name in [
            "..", "../a", r"a\..\b", "a/..", "/a", r"\a", "//a", "c:/a", r"C:\a", "c:a", "a\0b",
            "", "./",
        ] {
            assert!(GamePath::new(name).is_err(), "{name:?}");
        }
        for name in ["a..b", "...", "a/.b"] {
            assert!(GamePath::new(name).is_ok(), "{name}");
        }
    }
}
