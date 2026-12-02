# bign-handheld-thumbnailer

![bign-handheld-thumbnailer preview](img/bign-handheld-thumbnailer-preview.png)

Thumbnailer for Nintendo handheld game consoles (DS and 3DS) roms and homebrew.

This project adheres to the [Freedesktop Thumbnail Managing Standard](https://specifications.freedesktop.org/thumbnail-spec/thumbnail-spec-latest.html).

Licensed under GPLv2+.

## Supported files and limitations

* Nintendo DS:
  * NDS roms and homebrew (`.nds`, `.srl`, `.dsi`) - DSi animated icons are not supported, the standard DS icon is used instead
* Nintendo 3DS:
  * CIA installer files (`.cia`) - extracts the SMDH from the Meta section if present, or falls back to the embedded CXI content if decrypted
  * SMDH metadata files (`.smdh`) - sometimes shipped separately for older homebrew, usually embedded on most 3DS formats (including modern homebrew)
  * 3DSX homebrew files (`.3dsx`) - only if the extended header is present and contains a valid SMDH
  * CXI / NCCH executable files (`.cxi`, `.cfa`, `.app`) - as long as the file is decrypted and contains an `icon` file in its ExeFS
  * CCI cartridge dumps (`.cci`, but more commonly `.3ds`) - as long as it's possible to access the contained CXI and extract the icon from there (see above, requires a decrypted rom)
  * Compressed or encrypted Azahar formats (`.z3dsx`, `.zcci`, `.zcxi`, `.zcia`, `.bcci`, `.bcxi`, `.bcia`) are not supported yet

## How to install

[![Packaging status](https://repology.org/badge/vertical-allrepos/bign-handheld-thumbnailer.svg?minversion=1.2.0)](https://repology.org/project/bign-handheld-thumbnailer/versions)

### Fedora Linux

For users running Fedora Linux 40+, **bign-handheld-thumbnailer** is available in the official repos as `bign-handheld-thumbnailer`.

It can be installed via `dnf install bign-handheld-thumbnailer` or `rpm-ostree install bign-handheld-thumbnailer` (for Atomic variants).

### Manual

You will need a Rust development environment and meson installed to
install the binaries and data files:
```sh
meson setup _build -Dprefix=/usr
ninja -C _build install
```

At this point thumbnails should be working, you likely will want to restart the file explorer (e.g. `nautilus -q`) or clear the cached thumbnails (`rm -R ~/.cache/thumbnails/`).

## CLI usage

`bign-handheld-thumbnailer` can also be invoked directly from the command line:

```
Usage: bign-handheld-thumbnailer -i <INPUT_FILE> [OPTIONS]

Options:
  -i, --input <FILE>   Input ROM or homebrew file
  -o, --output <FILE>  Output PNG file
  -s, --size <SIZE>    Target square thumbnail size in pixels (1-4096)
      --small          Extract the 24x24 small icon instead of 48x48 (3DS only)
  -n, --dry-run        Dry run (extract icon without resizing or saving)
  -h, --help           Show this help message
  -V, --version        Show version information
```
