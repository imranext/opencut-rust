# OpenCut

A fast, standalone native Rust desktop video editor rebuilt from [opencut-app/opencut-classic](https://github.com/opencut-app/opencut-classic) for **Windows** and **Ubuntu Linux**.

![OpenCut Desktop Screenshot](./assets/screenshot.png)

## Prebuilt Downloads (v1.2.0)

Both standalone builds are included in the repository and in [Releases](https://github.com/imranext/opencut-rust/releases):

- **Windows (x64):** [`opencut.exe`](./opencut.exe) — Single standalone executable (~9.4 MB) with embedded OpenCut icon, zero external DLLs or FFmpeg required (native Windows Media Foundation H.264/AAC hardware decoding & MP4 export).
- **Ubuntu / Debian Linux (amd64):** [`opencut_1.2.0_amd64.deb`](./opencut_1.2.0_amd64.deb) — Install with:
  ```bash
  sudo apt install ./opencut_1.2.0_amd64.deb
  ```
  Compatible with Ubuntu 22.04 LTS, 24.04 LTS, and newer (`glibc >= 2.35`), supporting both Wayland and X11.

## Highlights

- **16 Real Compositor Transitions (Intro, Outro & Cross-Clip A → B):** Cross Dissolve, Dip to Black, Dip to White, Blur Dissolve, Wipe Left/Right/Up/Down, Circle Iris, Slide Push Left/Right/Up/Down, Zoom In/Out, and Spin — with per-clip Intro/Outro duration controls in the Properties inspector, visual transition wedges & `⇄` cross-clip seam badges on the timeline, and one-click application from the Transitions panel.
- **100+ FPS 1080p MP4 Export Pipeline:** Multi-threaded producer/consumer decode + compositor + H.264/AAC encode pipeline, hardware-accelerated Media Foundation transforms, zero-copy `Arc` frame handling, fast-path memcpy & fixed-point integer compositing, and text/shape/sticker raster caching.
- **Full Multi-Track Timeline & Context Menus:**
  - Right-click context menus on **Timeline Clips** (`Split`, `Copy`, `Duplicate`, `Mute/Unmute`, `Extract/Recover audio`, `Hide/Show`, `Bring forward / Send backward`, `Expand/Collapse keyframes`, `Reveal media`, `Replace media`, `Add/Remove transitions`, `Delete`), **Empty Tracks** (`Paste`, `Mute/Hide/Delete track`), **Preview Canvas** (`Fit to screen`, `Full screen`, `Save snapshot`, `Copy snapshot`, `Show bookmark notes`), **Media Items** (`Add to timeline`, `Export clips`, `Delete`), and **Bookmarks** (edit note, color, duration range).
  - Speed-aware splitting & trimming (`S`, `Q`, `W`, left/right edge handles), inline expandable keyframe lanes with keyframe dragging, marquee box selection & multi-clip group move, magnetic snapping (`N`), ripple editing, freeze frame, and multi-scene switcher.
- **Compositor, Effects, Masks & Keyframes:** 17 blend modes, 9 visual effects, 7 feathered & invertible SDF masks, TrueType typography, vector shapes, 10 stickers, and auto-keyframing with cubic-bezier easing graph.
- **Preview Canvas:** On-canvas drag, corner scale, top rotation handle with angle snapping, clickable editable timecode (`HH:MM:SS:FF`), zoom (`Fit`, `25%`–`200%`), fullscreen toggle, and live bookmark notes overlay.
- **Audio & Subtitles:** MP3/WAV/OGG/FLAC/AAC decoding, real-time multi-track audio mixing & playback, 8 offline synthesized SFX, `.srt` subtitle import, and MP4/GIF/PNG/WAV export.

## Building from Source

Requires Rust (`cargo` / `rustc`):

```bash
cargo test --release
cargo build --release
```

## License

MIT License — see [LICENSE](./LICENSE).
