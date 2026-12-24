//! `opaque <png>…`: each PNG rewritten without an alpha channel. App Store
//! Connect refuses an App Store icon that has one, and Tauri's icon tool
//! writes every iOS icon with one, its background composited but the
//! channel kept. The icon is drawn onto white, which the tile already is,
//! so no pixel changes. `icons` runs it after Tauri's icon tool.

use std::{
    error::Error,
    ffi::OsString,
    fs::{self, File},
    io::{BufReader, BufWriter},
    path::Path,
};

use png::{BitDepth, ColorType, Decoder, Encoder, Transformations};

const USAGE: &str = "usage: cargo xtask opaque <png>…";

/// The word: every path rewritten, each failure named; a failure 1, no
/// path 2.
pub fn word(paths: &[OsString]) -> u8 {
    if paths.is_empty() {
        eprintln!("{USAGE}");
        return 2;
    }
    let mut failed = false;
    for path in paths {
        let path = Path::new(path);
        if let Err(said) = rewrite(path) {
            eprintln!("shared-ci opaque: {}: {said}", path.display());
            failed = true;
        }
    }
    u8::from(failed)
}

/// The PNG at `path`'s width and height, from its header alone.
pub(crate) fn size_of(path: &Path) -> Result<(u32, u32), String> {
    let bytes = fs::read(path).map_err(|error| format!("{}: {error}", path.display()))?;
    dimensions(&bytes).ok_or_else(|| format!("{}: not a PNG", path.display()))
}

/// A PNG's width and height, from its header.
fn dimensions(bytes: &[u8]) -> Option<(u32, u32)> {
    if bytes.get(..8)? != b"\x89PNG\r\n\x1a\n" || bytes.get(12..16)? != b"IHDR" {
        return None;
    }
    let number = |at: usize| Some(u32::from_be_bytes(bytes.get(at..at + 4)?.try_into().ok()?));
    Some((number(16)?, number(20)?))
}

/// One PNG read, drawn onto white, and written back over itself.
fn rewrite(path: &Path) -> Result<(), String> {
    let image = read(path).map_err(|e| format!("not read ({e})"))?;
    let rgb = onto_white(&image).map_err(|e| format!("not read ({e})"))?;
    write(path, image.width, image.height, &rgb).map_err(|e| format!("not written ({e})"))
}

/// A decoded image, 8 bits a channel, palettes and low depths expanded.
struct Image {
    width: u32,
    height: u32,
    color: ColorType,
    pixels: Vec<u8>,
}

fn read(path: &Path) -> Result<Image, Box<dyn Error>> {
    let mut decoder = Decoder::new(BufReader::new(File::open(path)?));
    decoder.set_transformations(Transformations::normalize_to_color8());
    let mut reader = decoder.read_info()?;
    let size = reader
        .output_buffer_size()
        .ok_or("the image is too large")?;
    let mut pixels = vec![0; size];
    let frame = reader.next_frame(&mut pixels)?;
    pixels.truncate(frame.buffer_size());
    let (color, depth) = reader.output_color_type();
    if depth != BitDepth::Eight {
        return Err(format!("{depth:?} bits a channel after expanding").into());
    }
    Ok(Image {
        width: frame.width,
        height: frame.height,
        color,
        pixels,
    })
}

/// Red, green and blue alone, each pixel over white by its alpha.
fn onto_white(image: &Image) -> Result<Vec<u8>, String> {
    let over = |value: u8, alpha: u8| -> u8 {
        let (value, alpha) = (u32::from(value), u32::from(alpha));
        let mixed = (value * alpha + 255 * (255 - alpha) + 127) / 255;
        u8::try_from(mixed).unwrap_or(u8::MAX)
    };
    let rgb = match image.color {
        ColorType::Rgb => image.pixels.clone(),
        ColorType::Rgba => image
            .pixels
            .as_chunks::<4>()
            .0
            .iter()
            .flat_map(|&[r, g, b, a]| [over(r, a), over(g, a), over(b, a)])
            .collect(),
        ColorType::Grayscale => image.pixels.iter().flat_map(|&g| [g, g, g]).collect(),
        ColorType::GrayscaleAlpha => image
            .pixels
            .as_chunks::<2>()
            .0
            .iter()
            .flat_map(|&[grey, a]| {
                let g = over(grey, a);
                [g, g, g]
            })
            .collect(),
        ColorType::Indexed => return Err("a palette left after expanding".to_owned()),
    };
    Ok(rgb)
}

/// Written beside the icon, then put in its place, so a failed write
/// never leaves half an icon.
fn write(path: &Path, width: u32, height: u32, rgb: &[u8]) -> Result<(), Box<dyn Error>> {
    let beside = path.with_extension("png.opaque");
    encode(&beside, width, height, rgb)
        .and_then(|()| fs::rename(&beside, path).map_err(Into::into))
        .inspect_err(|_| {
            let _ = fs::remove_file(&beside);
        })
}

fn encode(path: &Path, width: u32, height: u32, rgb: &[u8]) -> Result<(), Box<dyn Error>> {
    let mut encoder = Encoder::new(BufWriter::new(File::create(path)?), width, height);
    encoder.set_color(ColorType::Rgb);
    encoder.set_depth(BitDepth::Eight);
    encoder.set_source_srgb(png::SrgbRenderingIntent::Perceptual);
    let mut writer = encoder.write_header()?;
    writer.write_image_data(rgb)?;
    writer.finish()?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_pngs_size_is_read_from_its_header() {
        let mut png = b"\x89PNG\r\n\x1a\n\0\0\0\x0dIHDR".to_vec();
        png.extend_from_slice(&1206_u32.to_be_bytes());
        png.extend_from_slice(&2622_u32.to_be_bytes());
        assert_eq!(dimensions(&png), Some((1206, 2622)));
        assert_eq!(dimensions(b"GIF89a"), None);
        assert_eq!(dimensions(&png[..20]), None);
    }

    fn png(color: ColorType, pixels: &[u8]) -> Vec<u8> {
        let mut bytes = Vec::new();
        let mut encoder = Encoder::new(&mut bytes, 2, 1);
        encoder.set_color(color);
        encoder.set_depth(BitDepth::Eight);
        let mut writer = encoder.write_header().expect("a header");
        writer.write_image_data(pixels).expect("the pixels");
        writer.finish().expect("the end");
        bytes
    }

    fn rewritten(color: ColorType, pixels: &[u8]) -> (u8, Vec<u8>) {
        let folder =
            std::env::temp_dir().join(format!("shared-ci-opaque-{}-{color:?}", std::process::id()));
        fs::create_dir_all(&folder).expect("a folder");
        let path = folder.join("icon.png");
        fs::write(&path, png(color, pixels)).expect("the icon");
        rewrite(&path).expect("rewritten");
        let bytes = fs::read(&path).expect("read back");
        let image = read(&path).expect("decoded");
        fs::remove_dir_all(&folder).expect("cleaned");
        (bytes[25], image.pixels)
    }

    /// An opaque pixel keeps its colour, a clear one turns white, a half
    /// one is mixed with white; the channel itself is gone (IHDR's colour
    /// type 2).
    #[test]
    fn an_icon_loses_its_alpha_onto_white() {
        let (kind, pixels) = rewritten(ColorType::Rgba, &[10, 20, 30, 255, 0, 0, 0, 0]);
        assert_eq!(kind, 2);
        assert_eq!(pixels, [10, 20, 30, 255, 255, 255]);
        let (_, half) = rewritten(ColorType::Rgba, &[0, 0, 0, 128, 0, 0, 0, 255]);
        assert_eq!(half, [127, 127, 127, 0, 0, 0]);
    }

    #[test]
    fn grey_and_plain_colour_come_out_as_red_green_and_blue() {
        assert_eq!(
            rewritten(ColorType::Grayscale, &[7, 9]).1,
            [7, 7, 7, 9, 9, 9]
        );
        assert_eq!(
            rewritten(ColorType::Rgb, &[1, 2, 3, 4, 5, 6]).1,
            [1, 2, 3, 4, 5, 6]
        );
        assert_eq!(
            rewritten(ColorType::GrayscaleAlpha, &[0, 0, 50, 255]).1,
            [255, 255, 255, 50, 50, 50]
        );
    }

    /// A file that is no PNG is named and left as it was; the word says 1,
    /// and 2 with no path.
    #[test]
    fn a_file_that_is_no_png_is_named_and_left_alone() {
        let path =
            std::env::temp_dir().join(format!("shared-ci-opaque-{}.png", std::process::id()));
        fs::write(&path, b"not a png").expect("the file");
        let said = rewrite(&path).expect_err("refused");
        assert!(said.starts_with("not read"), "{said}");
        assert_eq!(word(&[path.clone().into_os_string()]), 1);
        assert_eq!(fs::read(&path).expect("kept"), b"not a png");
        fs::remove_file(&path).expect("cleaned");
        assert_eq!(word(&[]), 2);
    }
}
