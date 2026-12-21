# Contributing to Flick

Bug reports, ideas and pull requests are welcome, in English or in French.

## Before you start

- **Found a bug?** Open an issue with the steps to reproduce it.
- **Have an idea?** Open an issue before writing code, to check that it fits. Editing,
  cloud storage, albums and face recognition are out of scope.
- **Lost a photo, or found a security problem?** See [SECURITY.md](SECURITY.md).

## Setup

You need [Rust](https://rustup.rs), [CMake](https://cmake.org) and
[NASM](https://www.nasm.us). Flick targets Windows, but builds and runs on macOS too.

```sh
cargo run --release -- path/to/photos
```

The [code map](README.md#code-map) says where things are.

## Rules

- **Photos are sacred.** Only `src/disposal.rs` may move a photo, and only after the user
  confirmed. Nothing may delete one permanently or change its content.
- **Speed is a feature.** Never read a file or decode a photo on the interface thread.
  Measure with the `measure` example if you touch decoding or preloading.
- **The keyboard comes first.** Everything must be possible without a mouse.
- **No network.** Flick never connects to anything.
- **Texts** live in `src/app/language.rs`, in every language. The compiler reports a
  missing translation.

## Pull requests

These commands must pass. CI also runs them on Windows, with the real Recycle Bin.

```sh
cargo fmt --check
cargo clippy --all-targets
cargo test
```

Some tests are ignored by default because they change the settings of the Recycle Bin.
Leave them to CI.

Keep commits small, and name them like the existing ones: `feat: zoom and move around
photos`. Your contribution is published under the [MIT license](LICENSE).
