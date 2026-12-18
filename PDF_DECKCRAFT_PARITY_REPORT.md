# DeckCraft PDF export parity report

**Status:** Partial implementation; not equivalent to DeckCraft.  
**Date:** 2026-12-18  
**Scope:** Native PDF export from `arunika-deck`, compared with `deckcraft_ref/crates/pdf`.

## Implemented in current working tree

- Added crates.io `krilla` 0.8 with `simple-text` and `raster-images` features, plus `kurbo`.
- Added `core/arunika-deck/src/pdf.rs` and exported its API from `core/arunika-deck/src/lib.rs`.
- Added slide-selection and hidden-slide filtering, slide/notes/handout page planning, paper sizes, PDF metadata, and slide-title outline entries.
- Added basic rendering for slide backgrounds, text, common shapes, tables, bar-like charts, SmartArt boxes, and PNG/JPEG images.
- Added a PDF smoke test for valid PDF header and empty slide selection.
- Used Windows Arial at runtime as fallback font; no font is bundled.

These features are a basic exporter, not DeckCraft parity. The user explicitly requires final output to match DeckCraft; do not treat this batch as complete or release it as equivalent.

## Not finished

### Fidelity and renderer

- DeckCraft uses its `deckcraft-render` engine to rasterize full slide artwork at print resolution, then overlays selectable text. Arunika currently draws selected elements directly with simple Krilla primitives.
- No parity for gradients, theme/style inheritance, master/layout shapes, shadows, glow, soft edges, bevels, 3D effects, custom geometry, groups, crop/rotation, transparency/blending, pattern fills, line dashes/arrows, or other DrawingML effects.
- Shape mapping is partial. Several kinds fall back to rectangles; exact geometry and text positioning are not preserved.
- Text rendering is simplified: run-level styles are discarded, paragraphs are approximated, wrapping/overflow and rich paragraph properties are absent. No DeckCraft text shaping/placement or invisible selectable text layer.
- Chart rendering currently approximates every chart as bars. It does not preserve chart kinds, series colors, data labels, axes, legends, gridlines, trendlines, or combo behavior.
- SmartArt rendering is a row of simple boxes, not DeckCraft's layout/render semantics.
- Notes layout currently plans a slide box but does not render speaker notes. Handouts have page planning but lack DeckCraft's exact frames, note lines, and master content.
- No hyperlinks/action annotations. Outline entries exist, but destinations and metadata behavior have not been validated against DeckCraft.
- Animations/transitions are not represented in static PDF output beyond DeckCraft's own behavior (normally static frame).

### Model and assets

- Arunika's `DeckDocument` is not DeckCraft's `Presentation`; no lossless conversion layer exists. Current code renders Arunika's compact IR directly, so DeckCraft-native master/layout/style data cannot be reconstructed.
- Images only attempt PNG/JPEG decoding. Other image formats and media types are not rendered as DeckCraft does.
- Font fallback reads `WINDIR/Fonts/arial.ttf` at runtime. Non-Windows environments, missing fonts, and font licensing/distribution behavior are unhandled. Font output can differ by machine.
- No font subsetting or verified font embedding parity.

### Integration and quality

- `deck_ir` does not yet write `.pdf`; it currently exports `.pptx`, `.md`, `.html`, or `.txt` only.
- Desktop PDF export route/UI integration is absent. Existing `/api/desktop/parse-pdf` is import/extraction only.
- Tests do not compare rendering with DeckCraft reference outputs or inspect PDF content, pages, fonts, bookmarks, links, notes, handouts, images, or Unicode text.
- The broad `cargo fmt --all -- --check` currently reports pre-existing formatting diffs across unrelated workspace files; do not format the entire workspace as part of this task.

## Remaining batches

1. **Finish and harden current exporter:** correct coordinate transforms and PDF page-layout behavior; handle invalid/unsupported media and missing fonts predictably; add tests covering representative model elements and metadata/bookmarks.
2. **Deck IR integration:** add `.pdf` output path handling and validated layout/options to `deck_ir`; test direct workspace file output.
3. **DeckCraft renderer port:** bring in the renderer/font/text/model dependency closure or implement a documented model bridge to those crates. Resolve workspace/version/toolchain conflicts and confirm license/attribution obligations before vendoring source/assets.
4. **Parity features:** raster/effects, text shaping and selectable text layer, images/charts/shapes, speaker notes and handouts, links/bookmarks.
5. **Visual verification:** render identical representative decks through DeckCraft and Arunika; compare output at the agreed tolerance and add durable regression tests.
6. **Build/runtime verification:** verify Windows target and any supported non-Windows targets, including font availability and asset packaging.

## Dependency/source findings

- `krilla` is available from crates.io; copying its source is not required merely to use the library. The current `Cargo.toml` dependency downloads/builds `krilla` as an external crate. It does **not** embed Krilla source files in this repository. The compiled application links the crate, but Cargo keeps its source in the registry cache and records its version/checksum in `Cargo.lock`.
- Code-size accounting in this report distinguishes Arunika-owned checked-in code from dependency code: the Krilla source is **not included** in the changed-line/file counts for this repository. It is an external dependency, not a source port or vendored copy. If Krilla source is copied into the repository later, count those checked-in source files/lines separately and retain required license/attribution notices.
- DeckCraft's `crates/pdf/src/lib.rs` depends on `craft-pdf`, `deckcraft-render`, `deckcraft-fonts`, `deckcraft-text`, and DeckCraft's richer `Presentation` model. Copying the PDF wrapper alone cannot provide matching rendering.
- `deckcraft-render` itself depends on additional DeckCraft crates and `craft-libs` components. These need a deliberate source-port/build plan rather than assuming they are already part of Arunika.
- `craft-libs` and DeckCraft source are MIT/Apache licensed; Arunika is GPL-3.0-or-later. Confirm attribution and license compatibility for copied source and font assets.

## Verification performed

- `cargo check -p krilla` passed when the temporary vendor copy was present; that vendor copy was removed and is not part of the current intended dependency configuration.
- `cargo check -p arunika-deck` passed after switching to crates.io `krilla` with `simple-text` and `raster-images` and using Windows Arial fallback.
- `cargo test -p arunika-deck pdf::tests::pdf_exports_slide_page_and_rejects_empty_selection` passed.
- `cargo test -p arunika-deck --lib` passed before the latest element rendering additions; full crate test needs rerun after the final changes.
- `cargo fmt --all -- --check` failed due to widespread pre-existing formatting differences, including files outside this work; no workspace-wide formatting was applied.
- No visual comparison against DeckCraft was performed.

## Completion criteria

Do not mark this task complete until PDF export is reachable through the intended user/tool flow, exporter covers the supported Arunika deck model, and representative outputs are visually verified against DeckCraft with remaining model limitations explicitly agreed and documented.
