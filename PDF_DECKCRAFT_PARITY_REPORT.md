# DeckCraft PDF export parity report

**Status:** Pure-Rust vector PDF exporter complete and integrated across engine, tools, routes, and UI; architectural difference remains vs DeckCraft raster-first pipeline.  
**Date:** 2026-12-19  
**Scope:** Native PDF export from `arunika-deck` backed by in-repo `arunika-krilla`.

## Implemented in current HEAD

- **In-repo Krilla engine (`core/arunika-krilla`):** Ported `krilla` 0.8 directly into the workspace (`simple-text`, `raster-images`) with `UPSTREAM.md` attribution.
- **Deck PDF exporter (`core/arunika-deck/src/pdf.rs`):**
  - Slide-selection (`parse_slides_range`), hidden-slide filtering, `Slides` / `Notes` / `Handouts` (`1..=9`) layouts, paper sizes (`letter`, `a4`, `legal`, `a3`), PDF metadata, and slide-title outline entries.
  - Per-run mixed inline text styling (`bold`, `italic`, `bold+italic`, `underline`, per-run `color`, per-run `font_size_pt`, word wrapping, and alignment).
  - DrawingML shape primitives (`ShapeKind`), linear gradient fills (`gradient_end_color`, `gradient_angle_deg`), opacity (`opacity`), rotation (`rotation_deg`), dashed strokes (`line_dashed`), tables, charts (`ChartKind` + legend/gridlines/trendline), SmartArt (`SmartArtKind`), and PNG/JPEG/GIF/WebP images with graceful placeholder fallback for missing/corrupt media.
- **Tool, HTTP & UI integration:**
  - `deck_ir` tool (`core/arunika-tool-runtime/src/deck.rs`) exports `.pdf` with `pdf_layout`.
  - `core/arunika-doc-routes` exposes `/api/desktop/export-deck-pdf`.
  - `DeckViewer` (`ui/src/viewers/deck.rs`) provides an in-process **Export PDF** button alongside the `.pptx` viewer.

## Architectural note vs DeckCraft

- Arunika emits **native vector PDF primitives** via `arunika-krilla` from `DeckDocument`, rather than DeckCraft's `deckcraft-render` full-slide rasterization + invisible text overlay.
- System TrueType/OpenType fonts (`WINDIR/Fonts` on Windows, standard system fonts on Linux/macOS) are resolved at runtime with automatic bold/italic variant fallback.

## Verification performed

- `cargo test -p arunika-deck` -> 10 passed, 0 failed (including mixed inline styling, gradient/opacity/rotation/dashed strokes, image fallback, and PDF structural verification).
- `cargo test -p arunika-ui` -> 26 passed, 0 failed (including `deck_viewer_exports_pdf_alongside_pptx`).
