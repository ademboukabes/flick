//! Generates a folder of 12-megapixel JPEG files to measure Flick with.
//!
//! Usage: `cargo run --release --example generate_photos -- <folder> [count]`

use std::error::Error;
use std::fs;
use std::path::PathBuf;

use turbojpeg::{Image, PixelFormat, Subsamp};

const WIDTH: u32 = 4000;
const HEIGHT: u32 = 3000;
const QUALITY: i32 = 90;
const DEFAULT_COUNT: u32 = 40;

fn main() -> Result<(), Box<dyn Error>> {
    let mut args = std::env::args_os().skip(1);
    let folder = PathBuf::from(args.next().ok_or("missing folder")?);
    let count = match args.next() {
        Some(count) => count.to_string_lossy().parse()?,
        None => DEFAULT_COUNT,
    };

    fs::create_dir_all(&folder)?;
    let (width, height) = (WIDTH as usize, HEIGHT as usize);
    for number in 1..=count {
        let pixels = pixels(number);
        let image = Image {
            pixels: pixels.as_slice(),
            width,
            pitch: width * 3,
            height,
            format: PixelFormat::RGB,
        };
        let jpeg = turbojpeg::compress(image, QUALITY, Subsamp::Sub2x2)?;
        fs::write(folder.join(format!("photo{number}.jpg")), &jpeg)?;
    }
    println!("{count} photos written to {}", folder.display());
    Ok(())
}

/// Draws gradients with grain, so files weigh as much as real photos.
fn pixels(number: u32) -> Vec<u8> {
    let mut noise = number | 1;
    let mut pixels = Vec::new();
    for y in 0..HEIGHT {
        for x in 0..WIDTH {
            // Xorshift: fast, and identical on every machine.
            noise ^= noise << 13;
            noise ^= noise >> 17;
            noise ^= noise << 5;
            let grain = noise % 16;
            let shade = |value: u32| (value % 240 + grain).to_le_bytes()[0];
            pixels.extend([
                shade(x / 17 + number * 40),
                shade(y / 13 + number * 25),
                shade((x + y) / 29),
            ]);
        }
    }
    pixels
}
