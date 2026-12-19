# DeckCraft PDF export parity report

**Status:** Functional native exporter integrated; partial visual parity with DeckCraft.  
**Date:** 2026-12-19  
**Scope:** Native PDF export from `arunika-deck` backed by in-repo `arunika-krilla`.

## Implemented in current HEAD

- **In-repo Krilla engine (`core/arunika-krilla`):** Ported `krilla` 0.8 directly into the workspace (`simple-text`, `raster-images`) with `UPSTREAM.md` attribution, replacing external crates.io `krilla`.
- **Deck PDF exporter (`core/arunika-deck/src/pdf.rs`):**
  - Slide-selection (`parse_slides_range`), hidden-slide filtering, `Slides` / `Notes` / `Handouts` (`1..=9`) layouts, paper sizes (`letter`, `a4`, `legal`, `a3`), PDF metadata, and slide-title outline entries.
  - Rendering for slide backgrounds, wrapped text, bold/italic/bold-italic system font variants, underline, shapes (`ShapeKind`), tables, charts (`ChartKind` + legend/gridlines/trendline), SmartArt (`SmartArtKind`), and PNG/JPEG/GIF/WebP images with graceful placeholder fallback for missing/corrupt media.
- **Tool, HTTP & UI integration:**
  - `deck_ir` tool (`core/arunika-tool-runtime/src/deck.rs`) exports `.pdf` with `pdf_layout`.
  - `core/arunika-doc-routes` exposes `/api/desktop/export-deck-pdf`.
  - `DeckViewer` (`ui/src/viewers/deck.rs`) provides an in-process **Export PDF** button alongside the `.pptx` viewer.

## Remaining parity gaps vs DeckCraft

- **Full `deckcraft-render` raster + selectable text overlay:** Arunika draws `DeckDocument` elements directly via `arunika-krilla` primitives rather than rasterizing full DrawingML artwork at print resolution with an invisible selectable text layer.
- **Advanced DrawingML effects & master inheritance:** Gradients, shadows, glow, soft edges, bevels, 3D effects, custom freeform geometry, element rotation/crop, transparency/blending, and master/layout shape inheritance are not yet represented in `DeckDocument` / `pdf.rs`.
- **Per-run mixed styling & bundled fonts:** Paragraph rendering uses paragraph-level font/color selection rather than mixed inline run styling; font resolution relies on OS system fonts (`WINDIR/Fonts` or Linux/macOS fallbacks) without bundled fallback fonts.
- **Visual regression oracle:** No automated pixel/visual diff comparison against DeckCraft reference PDFs yet.

## Verification performed

- `cargo test -p arunika-deck` -> 7 passed, 0 failed.
- `cargo test -p arunika-ui` -> 26 passed, 0 failed (including `deck_viewer_exports_pdf_alongside_pptx`).
