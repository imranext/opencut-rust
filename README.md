# OpenCut Classic (Native Rust Edition)

A standalone native Rust desktop rebuild of [opencut-app/opencut-classic](https://github.com/opencut-app/opencut-classic) — a fast, private, multi-track video editor for **Windows** and **Ubuntu Linux**.

## Prebuilt Downloads

Both standalone builds are included directly in this repository:

- **Windows (x64):** [`opencut.exe`](./opencut.exe) — Single standalone executable (~9.2 MB), zero external DLLs or FFmpeg required (uses native Windows Media Foundation for H.264/AAC decoding & MP4 export).
- **Ubuntu / Debian Linux (amd64):** [`opencut_1.0.0_amd64.deb`](./opencut_1.0.0_amd64.deb) — Install with:
  ```bash
  sudo apt install ./opencut_1.0.0_amd64.deb
  ```
  Compatible with Ubuntu 22.04 LTS, 24.04 LTS, and newer (`glibc >= 2.35`), supporting both Wayland and X11.

## Features

- **Multi-Track Timeline:** Video, Text, Graphic/Sticker, Effect, and Audio tracks with filmstrip thumbnails, real audio waveforms, magnetic snapping (`N`), ripple editing, split (`S`), trim left/right (`Q`/`W`), freeze frame, extract source audio, bookmarks (`B`), multi-scene switching, and undo/redo (`Ctrl+Z`/`Ctrl+Y`).
- **Compositor & Effects:** 17 blend modes, 9 visual effects (Gaussian Blur, Color Adjustment, Vignette, Grayscale, Sepia, Invert, Pixelate, Sharpen, Chromatic Aberration), 7 feathered & invertible SDF masks (Rectangle, Ellipse, Split, Cinematic Bars, Diamond, Star, Heart), TrueType text styling, vector shapes, and stickers.
- **Keyframes & Transitions:** Per-property keyframe animation with cubic-bezier easing graph and 8 transition presets.
- **Audio & Subtitles:** MP3/WAV/OGG/FLAC/AAC decoding, live multi-track audio mixing & playback, 8 offline synthesized SFX, and `.srt` subtitle import.
- **Export Formats:** MP4 (H.264 + AAC), Animated GIF, PNG Image Sequence, and WAV Audio (48 kHz stereo).
- **Project Files:** Save and reopen projects as `.opencut` JSON files, with OS drag-and-drop import.

## Building from Source

Requires Rust (`cargo` / `rustc`):

```bash
# Run unit & integration tests
cargo test

# Build optimized release binary
cargo build --release
```

## License

MIT License — see [LICENSE](./LICENSE).
