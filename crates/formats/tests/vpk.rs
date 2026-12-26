use headwater_formats::vpk::{Entry, Vpk};
use headwater_formats::{GamePath, crc32};
use headwater_test_game::{Archive, PackedFile, common, pak};

fn read(data: &[u8]) -> Result<Vpk, String> {
    Vpk::read(data, data.len() as u64)
}

fn get(vpk: &Vpk, name: &str) -> Entry {
    *vpk.get(&GamePath::new(name).unwrap()).expect(name)
}

/// Written out by hand from the description, independent of the archive writer.
#[rustfmt::skip]
const BY_HAND: &[u8] = &[
    0x34, 0x12, 0xaa, 0x55,  1, 0, 0, 0,  53, 0, 0, 0,
    b't', b'x', b't', 0,
        b'd', b'/', b'e', 0,
            b'a', 0,
                0x78, 0x56, 0x34, 0x12,  2, 0,  0xff, 0x7f,  1, 0, 0, 0,  3, 0, 0, 0,  0xff, 0xff,
                b'P', b'Q',
            b'B', 0,
                0, 0, 0, 0,  0, 0,  0xfe, 0x7f,  9, 0, 0, 0,  0xff, 0xff, 0xff, 0xff,  0xff, 0xff,
            0,
        0,
    0,
    b'-', b'x', b'y', b'z',
];

#[test]
fn reads_the_described_layout() {
    let vpk = read(BY_HAND).unwrap();
    assert_eq!(vpk.warnings, [""; 0]);
    assert_eq!(vpk.len(), 2);
    let inside = Entry {
        crc32: 0x1234_5678,
        preload_offset: 40,
        preload_length: 2,
        part: None,
        offset: 12 + 53 + 1,
        length: 3,
    };
    assert_eq!(get(&vpk, r"D\E\A.TXT"), inside);
    let entry = get(&vpk, "d/e/b.txt");
    assert_eq!(
        (entry.part, entry.offset, entry.length),
        (Some(0x7ffe), 9, u32::MAX)
    );
}

#[test]
fn every_truncation_is_an_error() {
    for archive in [pak(), common()] {
        let data = archive.encode().directory;
        assert_eq!(read(&data).unwrap().len(), archive.files.len());
        for length in 0..data.len() {
            assert!(read(&data[..length]).is_err(), "cut to {length} bytes");
        }
    }
}

#[test]
fn damaged_fields_are_named() {
    let damage = |at: usize, bytes: &[u8]| {
        let mut data = BY_HAND.to_vec();
        data[at..at + bytes.len()].copy_from_slice(bytes);
        read(&data).unwrap_err()
    };
    for (at, bytes, reason) in [
        (0, &[0][..], "signature"),
        (4, &[3], "version 0x3"),
        (4, &[2, 0, 3], "version 0x30002"),
        (8, &[0xff; 4], "truncated"),
        (8, &[52], "damaged"),
        (26, &[0xff, 0xff], "cut off"),
        (28, &[0, 0x80], "part number"),
        (30, &[0xff; 4], "truncated"),
        (34, &[4], "truncated"),
        (38, &[0], "end of a record"),
    ] {
        let error = damage(at, bytes);
        assert!(error.contains(reason), "byte {at}: {error}");
    }
}

#[test]
fn questionable_names_are_skipped_or_reported() {
    let file = |name: &str| PackedFile::new(name, name);
    let archive = Archive {
        version: 1,
        files: vec![
            file("../../escape.txt"),
            file("/root/absolute.txt"),
            file("c:/drive.txt"),
            file("Dir/Twice.txt"),
            file("dir/twice.TXT"),
        ],
    };
    let mut data = archive.encode().directory;
    let vpk = read(&data).unwrap();
    assert_eq!(vpk.len(), 1);
    assert_eq!(get(&vpk, "dir/twice.txt").crc32, crc32(b"Dir/Twice.txt"));
    assert_eq!(vpk.warnings.len(), 2, "{:?}", vpk.warnings);
    assert!(vpk.warnings[0].contains(": 3,") && vpk.warnings[1].contains(": 1,"));

    // A tree that ends early leaves its remainder unused; that is reported too.
    data[12] = 0;
    let vpk = read(&data).unwrap();
    assert!(vpk.is_empty() && vpk.warnings[0].contains("unused"));
}

/// Long folder names repeated by short records must not expand without limit.
#[test]
fn memory_for_names_is_limited() {
    let mut tree = [&[b'e'; 1024][..], &[0], &[b'f'; 1024], &[0]].concat();
    for _ in 0..100_000 {
        tree.extend(b"n\0");
        tree.extend([0; 16]);
        tree.extend([0xff; 2]);
    }
    tree.extend([0; 3]);
    let mut data = Vec::new();
    for number in [0x55aa_1234, 1, tree.len() as u32] {
        data.extend(number.to_le_bytes());
    }
    data.extend(tree);
    assert!(read(&data).unwrap_err().contains("too large"));

    // A huge promised size is refused before anything is read.
    data[8..12].copy_from_slice(&u32::MAX.to_le_bytes());
    let error = Vpk::read(&data[..], u64::MAX).unwrap_err();
    assert!(error.contains("too large"), "{error}");
}
