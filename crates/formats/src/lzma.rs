use std::io::Read;

use lzma_rs::decompress::{Options, UnpackedSize};

/// Size of the properties: one byte of settings and the dictionary size.
pub const PROPERTIES: usize = 5;

/// Unpacks a raw LZMA stream that must give exactly `size` bytes. The caller limits `size`.
/// Memory grows with the data that really comes out, not with what the file promises.
pub fn unpack(properties: &[u8], stream: &[u8], size: usize) -> Result<Vec<u8>, String> {
    let &[settings, a, b, c, d] = properties else {
        return Err(format!(
            "LZMA properties take {} bytes, not {PROPERTIES}",
            properties.len()
        ));
    };
    // The file may ask for up to 4 GiB; more than the output is never needed.
    let dictionary = (u32::from_le_bytes([a, b, c, d]) as usize)
        .min(size)
        .max(4096);
    let mut header = [settings, 0, 0, 0, 0];
    header[1..].copy_from_slice(&(dictionary as u32).to_le_bytes());

    let options = Options {
        unpacked_size: UnpackedSize::UseProvided(Some(size as u64)),
        memlimit: Some(dictionary),
        allow_incomplete: false,
    };
    let mut output = Vec::new();
    lzma_rs::lzma_decompress_with_options(&mut header.chain(stream), &mut output, &options)
        .map_err(|error| format!("cannot unpack LZMA data: {error:?}"))?;
    Ok(output)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Made by another program: `printf 'abcabcabcabcabcabcabcabcabcabc, headwater headwater' |
    /// xz --format=lzma`. Unlike the test archive writer, it packs repeats.
    const PACKED: &[u8] = &[
        0x5d, 0x00, 0x00, 0x80, 0x00, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0x00, 0x30,
        0x98, 0x88, 0xaa, 0xfc, 0x07, 0x5d, 0x45, 0xe8, 0x0c, 0x34, 0x96, 0x16, 0xb6, 0xe4, 0xbd,
        0x42, 0x0c, 0x1a, 0x9f, 0xd1, 0x5b, 0xff, 0xff, 0x18, 0xe8, 0x00, 0x00,
    ];

    #[test]
    fn unpacks_repeats_written_by_xz() {
        let text = b"abcabcabcabcabcabcabcabcabcabc, headwater headwater";
        let (properties, stream) = (&PACKED[..5], &PACKED[13..]);
        assert!(stream.len() < text.len());
        assert_eq!(unpack(properties, stream, text.len()).unwrap(), text);
        // A shorter stated size must not give extra bytes.
        assert!(unpack(properties, stream, 1).unwrap() == b"a");
        assert!(unpack(properties, stream, text.len() + 1).is_err());
        assert!(unpack(properties, &stream[..10], text.len()).is_err());
        assert!(unpack(&[225, 0, 0, 0, 0], stream, text.len()).is_err());
        assert!(unpack(&properties[1..], stream, text.len()).is_err());
    }
}
