<div align="center">

<img src="assets/logo.svg" width="112" alt="">

# Flick

**Sort hundreds of photos in minutes, without touching the mouse.**

[![CI](https://github.com/ademboukabes/flick/actions/workflows/ci.yml/badge.svg)](https://github.com/ademboukabes/flick/actions/workflows/ci.yml)
[![License: MIT](https://img.shields.io/badge/license-MIT-blue.svg)](LICENSE)

<img src="assets/demo.gif" width="720" alt="Sorting photos in Flick with the keyboard, and choosing the best of three similar ones">

</div>

Back from a trip with 500 photos, and ten of the same cat? Open the folder and press
`Space` to keep a photo or `X` to reject it. The next one is already there.

- **Keep the best of a burst.** Flick notices similar photos. Press `C` to see them side by
  side, then the number of the best one: the others are rejected.
- **Never wait.** Nearby photos are decoded before you ask for them.
- **Change your mind.** Undo everything, close Flick and resume later. Rejected photos go to
  the Recycle Bin, and only after you confirm.
- **Keep your photos to yourself.** No account, no network, no telemetry.
- **Open iPhone photos.** HEIC works without any Windows extension, like JPEG, PNG and WebP.

Flick is a single Rust executable of a few megabytes, without a browser inside.

> [!NOTE]
> Flick is **young**. It was tested from the installer to the Recycle Bin on Windows 11 and
> Windows Server virtual machines, but nobody has used it on a real PC yet: try it on a
> copy of your photos first. See the [roadmap](#roadmap).

## Download

Each [release](https://github.com/ademboukabes/flick/releases) has two versions for
Windows 10 and 11, 64-bit:

- `Flick-Setup.exe` installs Flick for you only, without administrator rights. It can add
  "Sort with Flick" to the menu of folders.
- `Flick-Portable.zip` runs without installing anything.

Flick is not signed yet, so Windows may show a warning. `SHA256SUMS.txt` lets you check
your download. Uninstalling leaves your photos and `%LOCALAPPDATA%\Flick` alone.

## Usage

Press `O` to open a folder, drop one on the window, or run `flick <photo or folder>`.
Flick speaks English and French, following the language of Windows.

| Key | Action |
| --- | --- |
| `→` / `←` | Next / previous photo |
| `Space` | Keep, then go to the next photo |
| `X` | Reject, then go to the next photo |
| `Ctrl+Z` | Undo the last decision |
| `O` | Open a folder |
| `Z` | Actual size / fit to the window |
| `Shift` + arrows | Move around a zoomed photo |
| `C` | Compare similar photos side by side |
| `I` | Show the date, size and camera settings |
| `Enter` | Review the rejected photos |
| `Del` | In the review, send the rejected photos to the Recycle Bin |
| `F` | Full screen |
| `Esc` | Close the review or leave full screen |

The mouse is optional: buttons cover the main actions, the wheel zooms from 10% to
800%, and dragging moves the photo. Changing photo resets the zoom. Animated WebP files are
not supported.

In the comparison, `1` to `4` keep one photo and reject the others, `Space` keeps them all,
`X` rejects them all, and `Z` zooms into all of them at once. In a longer series, the
best photo is then compared with the next ones. When Flick sees no similar photo, `C`
compares with the next one. `Ctrl+Z` undoes the whole choice.

The review opens by itself once every photo has a decision. The same keys keep or
reject photos there, and the arrows move between them.

## Safety

- No file is touched before you press `Del` in the review, then `Enter` to confirm.
- Flick never deletes a photo permanently, and never changes its content.
- Without a Recycle Bin, as on most USB drives and network folders, photos stay in place.
  Flick then offers to move them to a folder called `_Flick_a_supprimer`, next to them.
- A photo that changed since you rejected it is left alone.
- Every photo left in place is listed, with the reason.

## Sessions

Close Flick whenever you want: opening the folder again resumes where you left off.
Decisions are saved in `%LOCALAPPDATA%\Flick`, never next to your photos. If a photo
changed in the meantime, Flick forgets its decision and asks again.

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
screen size rather than full resolution, which is only
decoded to zoom in. Measure it on your own machine:

```sh
cargo run --release --example generate_photos -- photos
cargo run --release --example measure -- photos
```

| Measure | Target (95th percentile) |
| --- | --- |
| Next photo, preloaded | 50 ms |
| Next photo, not preloaded | 200 ms |

Targets are for a 4-core Windows 11 PC with 8 GB of memory, an SSD and a 1080p
screen, with 12-megapixel photos. They have not been measured on that PC yet. On an
Apple M4, a preloaded photo appears in 11 ms and another one in 83 ms (95th percentile).

Zooming decodes the full resolution, which takes memory: a 48-megapixel photo brings Flick
to about 1 GB on that Mac, until you leave the zoom.

## Code map

| Module | Role |
| --- | --- |
| `photo_list` | Lists the photos of a folder in Explorer order |
| `orientation` | Applies the EXIF orientation |
| `decode` | Decodes a photo at display size, with one submodule per format |
| `info` | Reads when and how a photo was taken |
| `series` | Recognizes photos of the same scene |
| `preload` | Decodes nearby photos on background threads |
| `triage` | Tracks position, decisions and undo |
| `stamp` | Notices when a file changed since a decision |
| `journal` | Saves decisions to disk as they are made |
| `disposal` | Moves rejected photos away: the only module that touches them |
| `session` | Ties a folder, its decisions and its journal together |
| `app` | Window, keyboard, texts and drawing, with one submodule per screen |

## Roadmap

- [x] **Prototype:** JPEG, PNG, WebP and HEIC, navigation, keep, reject and undo
- [ ] **1.0:** ~~resuming a session~~, ~~a final review~~, ~~sending rejected photos to the
  Recycle Bin after confirmation~~, ~~zoom~~, ~~English and French~~, ~~an installer~~,
  ~~photo details~~, ~~side-by-side comparison of similar photos~~, tests on real PCs
- [ ] **1.1:** RAW + JPEG pairs, Live Photos, a light theme

Editing, cloud storage, albums and face recognition are out of scope.

## Contributing

Bug reports, ideas and pull requests are welcome: see [CONTRIBUTING.md](CONTRIBUTING.md).

## Credits

The photos of the demo are in the public domain (CC0), from Wikimedia Commons:
[cat](https://commons.wikimedia.org/wiki/File:209Askal_drinking_water_in_Bulacan_and_Sitting_cats_12.jpg)
by Judgefloro,
[cat on a desk](https://commons.wikimedia.org/wiki/File:Cat_sitting_on_a_desk_(42921038494).jpg)
by freestocks.org, and mountain lakes by
[Ales Krivec](https://commons.wikimedia.org/wiki/File:Clouds_mirrored_in_a_mountain_lake_(Unsplash).jpg),
[Nitish Meena](https://commons.wikimedia.org/wiki/File:Kayak_on_a_mountain_lake_(Unsplash).jpg),
[Dustin Groh](https://commons.wikimedia.org/wiki/File:Tower_viewer_on_a_mountain_lake_(Unsplash).jpg)
and [Héctor J. Rivas](https://commons.wikimedia.org/wiki/File:Peaceful_mountain_lake_(Unsplash).jpg).

## License

[MIT](LICENSE)
