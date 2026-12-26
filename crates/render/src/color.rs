//! The only place that decides how stored colors turn into light and back.
//! Rules: `docs/formats/textures.md`, section 7, and `docs/formats/bsp-v20.md`, 11.1.
//!
//! Textures and the picture hold colors as the screen shows them, and nobody turns them into light:
//! `screen = color of the texture × light ^ (1 / SCREEN)`. What is mixed with the picture behind it
//! is mixed as the screen shows it too. For stickers that fits the pictures of the game best; for
//! glass and water it is a GUESS (`docs/formats/materials.md`, section 12, number 13).

use ash::vk;
use headwater_formats::bsp::Sample;
use headwater_formats::vtf::Format;
use headwater_world::light;

/// How the screen turns numbers into light. The game uses this power and not the curve of sRGB,
/// which is darker in dark places. Must match `surface.glsl`.
const SCREEN: f32 = 2.2;

/// Whether `$fogcolor` of water is stored the way textures are. Unknown, this is a guess.
pub const IS_WATER_STORED_LIKE_TEXTURES: bool = true;

/// The number in the baked light, with its exponent applied, that leaves a texture as bright as it
/// is painted. Brighter light is not cut off, only the finished color is.
const FULL_LIGHT: f32 = 255.0;

/// How the baked light of the vertices of a model turns into a factor for textures:
/// `(scale × byte / 255) ^ SCREEN` (`docs/formats/models.md`, section 7).
const VERTEX_LIGHT_SCALE: f32 = 2.0;

/// A factor for the light from three directions, whose shares together are 1. A HYPOTHESIS
/// (`docs/formats/bsp-v20.md`, 11.3): measured is only that it lies between 1.5 and 1.8. With the
/// root of 3 a flat surface in the light of one lamp is as bright as a neighbour without normals.
/// 1.0 switches it off.
pub const DIRECTED_LIGHT: f32 = 1.732_050_8;

/// How strong reflections on walls, floors and models are, 1 for all the light that
/// `docs/formats/materials.md`, 10.2, counts. A CHOICE between 0.25 and 0.5, which fit the pictures
/// behind the menu of the game equally well.
pub const REFLECTIONS: f32 = 0.5;

/// Shown where nothing is drawn if the map has no sky.
pub const BACKGROUND: [f32; 3] = [0.45, 0.6, 0.75];

/// Nine bits for each color and five for the exponent they share. Every device can smooth it, and
/// it holds a sample of the map without a loss.
pub const LIGHT_FORMAT: vk::Format = vk::Format::E5B9G9R9_UFLOAT_PACK32;

/// Turns a sample of the baked light into a factor for textures, in [`LIGHT_FORMAT`].
pub fn light(sample: Sample) -> u32 {
    share_exponent(light::colors(sample).map(|value| value / FULL_LIGHT))
}

/// The same for the baked light of a vertex.
pub fn vertex_light(color: [u8; 3]) -> [f32; 3] {
    color.map(|value| (VERTEX_LIGHT_SCALE * f32::from(value) / 255.0).powf(SCREEN))
}

/// The factor for a white texture that shows this color.
pub fn factor(color: [f32; 3]) -> [f32; 3] {
    color.map(|value| value.max(0.0).powf(SCREEN))
}

/// How much of its color, as the screen shows it, each of so many equal lights that lie on each other adds: light
/// adds up, the numbers of the screen do not. `docs/formats/materials.md`, 10.6.1.
pub fn share_of_layer(count: usize) -> f32 {
    (count as f32).powf(1.0 / SCREEN - 1.0)
}

fn share_exponent(color: [f32; 3]) -> u32 {
    const BITS: i32 = 9;
    const BIAS: i32 = 15;
    /// All nine bits with the highest exponent.
    const MAX: f32 = 65408.0;
    let color = color.map(|value| value.min(MAX));
    let largest = color[0].max(color[1]).max(color[2]);
    // Maps have millions of samples, so powers of two are read and written as the bits of a number.
    const ONE: i32 = 127;
    const FRACTION: i32 = 23;
    // The lowest power of two above all colors.
    let mut exponent = ((largest.to_bits() >> FRACTION) as i32 - ONE).max(-BIAS - 1) + 1;
    let step = |exponent: i32| f32::from_bits(((exponent - BITS + ONE) as u32) << FRACTION);
    // Not `round`, which is a slow call on processors without an instruction for it.
    let steps = |value: f32, exponent: i32| (value / step(exponent) + 0.5) as u32;
    if steps(largest, exponent) >= 1 << BITS {
        exponent += 1;
    }
    let [r, g, b] = color.map(|value| steps(value, exponent));
    r | g << BITS | b << (2 * BITS) | ((exponent + BIAS) as u32) << (3 * BITS)
}

/// Images that are not compressed, four bytes for a pixel: red, green, blue, alpha. Also the format
/// of pictures for files.
pub const UNPACKED: vk::Format = vk::Format::R8G8B8A8_UNORM;

/// Formats a window may have, the best first. A desktop of X11 with 30 bits offers only those with ten
/// bits for each color.
pub const WINDOW: [vk::Format; 4] = [
    vk::Format::B8G8R8A8_UNORM,
    vk::Format::R8G8B8A8_UNORM,
    vk::Format::A2B10G10R10_UNORM_PACK32,
    vk::Format::A2R10G10B10_UNORM_PACK32,
];

/// Red, green and blue of a pixel in one of these formats.
pub fn bytes(format: vk::Format, pixel: [u8; 4]) -> [u8; 3] {
    let [r, g, b, _] = pixel;
    // The upper eight of ten bits.
    let upper = |shift: u32| (u32::from_ne_bytes(pixel) >> (shift + 2)) as u8;
    match format {
        vk::Format::B8G8R8A8_UNORM => [b, g, r],
        vk::Format::A2B10G10R10_UNORM_PACK32 => [0, 10, 20].map(upper),
        vk::Format::A2R10G10B10_UNORM_PACK32 => [20, 10, 0].map(upper),
        _ => [r, g, b],
    }
}

/// How to upload an image without unpacking it. `None`: unpack it to [`UNPACKED`].
pub fn compressed(format: Format) -> Option<vk::Format> {
    match format {
        // Black in these blocks is just black.
        Format::Dxt1 => Some(vk::Format::BC1_RGB_UNORM_BLOCK),
        Format::Dxt1OneBitAlpha => Some(vk::Format::BC1_RGBA_UNORM_BLOCK),
        Format::Dxt3 => Some(vk::Format::BC2_UNORM_BLOCK),
        Format::Dxt5 => Some(vk::Format::BC3_UNORM_BLOCK),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What the graphics card makes of it, by the specification of Vulkan.
    fn unpack(packed: u32) -> [f32; 3] {
        let scale = ((packed >> 27) as f32 - 24.0).exp2();
        [0, 9, 18].map(|shift| (packed >> shift & 511) as f32 * scale)
    }

    #[test]
    fn light_keeps_its_value_in_the_format_of_the_card() {
        let samples = [
            ([255, 255, 255, 0], [1.0; 3]),
            ([255, 0, 1, 0], [1.0, 0.0, 1.0 / 255.0]),
            (
                [128, 64, 200, 1],
                [256.0 / 255.0, 128.0 / 255.0, 400.0 / 255.0],
            ),
            (
                [100, 200, 40, -3_i8 as u8],
                [100.0, 200.0, 40.0].map(|v| v / 2040.0),
            ),
            ([0; 4], [0.0; 3]),
        ];
        for (sample, expected) in samples {
            let seen = unpack(light(sample));
            let largest = expected.iter().copied().fold(0.0, f32::max);
            let is_near = |(a, b): (&f32, &f32)| (a - b).abs() <= largest / 500.0;
            assert!(
                seen.iter().zip(&expected).all(is_near),
                "{sample:?}: {seen:?}"
            );
        }
    }

    #[test]
    fn pixels_of_every_window_are_read() {
        let packed = |r: u32, g: u32, b: u32| (3 << 30 | r << 20 | g << 10 | b).to_ne_bytes();
        for (format, pixel) in WINDOW.into_iter().zip([
            [30, 20, 255, 9],
            [255, 20, 30, 9],
            packed(30 * 4 + 1, 20 * 4 + 3, 1023),
            packed(1023, 20 * 4 + 3, 30 * 4 + 1),
        ]) {
            assert_eq!(bytes(format, pixel), [255, 20, 30], "{format:?}");
        }
    }

    #[test]
    fn extreme_light_has_its_limits() {
        assert_eq!(unpack(light([255, 0, 255, 127])), [65408.0, 0.0, 65408.0]);
        assert_eq!(unpack(light([255, 255, 255, 128])), [0.0; 3]);
        // Every sample a file can hold is packed without a panic.
        for exponent in 0..=255 {
            for value in 0..=255 {
                let [r, g, b] = unpack(light([value, 0, 255, exponent]));
                assert!(r <= b && g == 0.0 && b.is_finite());
            }
        }
    }
}
