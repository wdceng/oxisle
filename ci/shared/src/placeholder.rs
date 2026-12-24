//! `placeholder <webp>…`: each picture's low-quality placeholder (LQIP),
//! the picture 32px on its long side as a WebP at quality 40, a few
//! hundred bytes, for a page to draw blurred under the picture. Each is
//! decoded (`dwebp`), shrunk (`sips -Z 32`) and encoded again (`cwebp -q 40
//! -m 6`) in a scratch folder, then printed as the fields a project's
//! `Placeholder` takes: `<webp>: width: W, height: H, webp: "<base64>"`.

use std::{ffi::OsString, fs, path::Path};

use crate::{opaque, steps};

const USAGE: &str = "usage: cargo xtask placeholder <webp>…";

/// The long side's pixels.
const SIDE: &str = "32";

/// The word: 0 with every placeholder printed, 1 where one failed (each
/// named), 2 with no picture, 130 stopped.
pub fn word(paths: &[OsString]) -> u8 {
    if paths.is_empty() {
        eprintln!("{USAGE}");
        return 2;
    }
    if !steps::on_path("dwebp") || !steps::on_path("cwebp") {
        eprintln!("shared-ci placeholder: no dwebp and cwebp on the PATH: brew install webp");
        return 1;
    }
    let scratch =
        std::env::temp_dir().join(format!("shared-ci-placeholder-{}", std::process::id()));
    if let Err(error) = fs::create_dir_all(&scratch) {
        eprintln!("shared-ci placeholder: {}: {error}", scratch.display());
        return 1;
    }
    let mut failed = false;
    for path in paths {
        let path = Path::new(path);
        match made(path, &scratch) {
            Ok((width, height, webp)) => println!(
                "{}: width: {width}, height: {height}, webp: \"{webp}\"",
                path.display()
            ),
            // A stop is no picture's failure.
            Err(_) if steps::stopped() => {}
            Err(why) => {
                eprintln!("shared-ci placeholder: {}: {why}", path.display());
                failed = true;
            }
        }
        if steps::stopped() {
            break;
        }
    }
    let _ = fs::remove_dir_all(&scratch);
    if steps::stopped() {
        return 130;
    }
    u8::from(failed)
}

/// One picture's placeholder: its width, height and base64.
fn made(webp: &Path, scratch: &Path) -> Result<(u32, u32, String), String> {
    let png = scratch.join("full.png");
    let small = scratch.join("small.png");
    let out = scratch.join("small.webp");
    let text = |path: &Path| path.display().to_string();
    ran("dwebp", &["-quiet", &text(webp), "-o", &text(&png)])?;
    ran("sips", &["-Z", SIDE, &text(&png), "--out", &text(&small)])?;
    ran(
        "cwebp",
        &[
            "-quiet",
            "-q",
            "40",
            "-m",
            "6",
            &text(&small),
            "-o",
            &text(&out),
        ],
    )?;
    let (width, height) = opaque::size_of(&small)?;
    let webp = ran("base64", &["-i", &text(&out)])?
        .chars()
        .filter(|c| !c.is_whitespace())
        .collect();
    Ok((width, height, webp))
}

/// A program that must succeed: its output.
fn ran(program: &str, args: &[&str]) -> Result<String, String> {
    steps::must(steps::command(program).args(args))
}
