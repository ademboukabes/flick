# Flick

Sort hundreds of photos in minutes, without touching the mouse.

Flick is a free, native Windows app that opens the photos already on your PC.
No account, no network, no telemetry.

> **Status: prototype.** Flick opens JPEG files and lets you keep or reject them.
> It never modifies, moves or deletes a photo, and decisions are lost when it closes.

## Usage

Drop a photo or a folder on the window, or run `flick <photo or folder>`.

| Key | Action |
| --- | --- |
| `→` / `←` | Next / previous photo |
| `Space` | Keep, then go to the next photo |
| `X` | Reject, then go to the next photo |
| `Ctrl+Z` | Undo the last decision |
| `F` | Full screen |
| `Esc` | Leave full screen |

## Building

You need [Rust](https://rustup.rs), [CMake](https://cmake.org) and
[NASM](https://www.nasm.us), which builds the SIMD code of libjpeg-turbo.

```sh
cargo run --release -- path/to/photos
```

Before sending a change:

```sh
cargo fmt --check
cargo clippy --all-targets
cargo test
```

## Performance

Flick decodes the next three photos and the previous one in the background, at
screen size rather than full resolution. Measure it on your own machine:

```sh
cargo run --release --example generate_photos -- photos
cargo run --release --example measure -- photos
```

| Measure | Target (95th percentile) |
| --- | --- |
| Next photo, preloaded | 50 ms |
| Next photo, not preloaded | 200 ms |

Targets are for a 4-core Windows 11 PC with 8 GB of memory, an SSD and a 1080p
screen, with 12-megapixel photos.

## Code map

| Module | Role |
| --- | --- |
| `photo_list` | Lists the photos of a folder in Explorer order |
| `orientation` | Applies the EXIF orientation |
| `decode` | Decodes a JPEG at display size |
| `preload` | Decodes nearby photos on background threads |
| `triage` | Tracks position, decisions and undo |
| `app` | Window, keyboard and drawing |

## License

[MIT](LICENSE)
