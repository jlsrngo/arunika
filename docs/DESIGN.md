# DESIGN.md — Desktop UI System (GPUI + gpui-component — Strict Flat Edition)

> **Instruction for AI Agents:** This document is the strict design contract for the **native Rust desktop UI** in `core/arunika-ui`, built with **GPUI** (Zed's GPU UI framework) and **gpui-component** (shadcn-style component layer from [GPUI Kit](https://github.com/longbridge/gpui-kit), Apache-2.0). It is **brand-agnostic** (hex values live only in the theme file) and **strictly flat** (zero shadows, zero gradients). There is no WebView, HTML, CSS, or JavaScript in the target UI.
>
> **Transition:** The legacy React UI in `apps/` is frozen (bug fixes only, no new screens) until each screen is ported. See [`ARCHITECTURE.md`](./ARCHITECTURE.md) §5.

## 1. Core Philosophy (Desktop-First & Strict Flat)

* **High Information Density, Zero Visual Pollution:** Design for wide screens and pointer precision, not oversized mobile-style buttons.
* **100% Flat Surface (No Shadows & No Gradients):** Depth and separation come **only** from:
  1. Surface tone differences (`background`, `sidebar.background`, `popover.background`).
  2. Thin hairline borders (`border`).
  3. Disciplined whitespace.
* **Strict Layer Separation:** Separate the **Content Layer** (flat, data-focused) from the **Control Layer** (sidebar, title bar, toolbar, popover, dialog) via background tone and `border`.
* **Native Feel:** System UI font (`.SystemUIFont`, Segoe UI on Windows), hairline borders, fast micro-interactions, GPU-rendered at display refresh rate.

## 2. Theme & Design Tokens

### A. Single Source of Truth

* All colors, radii, and fonts are defined **only** in `core/arunika-ui/themes/arunika.json` (a GPUI Kit `ThemeSet` with one `light` and one `dark` `ThemeConfig`, validated against GPUI Kit's `.theme-schema.json`).
* Views read colors **only** through `cx.theme()`. Light/dark switches globally via `ThemeMode`; views must never branch on the mode.
* Required theme-level settings:

| Key | Value | Reason |
| --- | --- | --- |
| `shadow` | `false` | Disables built-in Input/Button shadows (Strict Flat). |
| `radius` | `6` | Standard controls (`rounded-md`). |
| `radius.lg` | `8` | Dialogs, panels, notifications (`rounded-lg`). |
| `font.size` | `16` | Keeps `text_xs`/`text_sm`/`text_base` at 12/14/16px. |
| `font.family` | `.SystemUIFont` | Native system font. |

### B. Semantic Role Mapping

Arunika's semantic roles map to GPUI Kit theme keys. Agents must use the mapped key and must not invent new colors in code.

| Layer | Arunika Role | GPUI Kit Theme Key | Rule |
| --- | --- | --- | --- |
| **Surface** | canvas | `background` | Main content background (flattest, most neutral). |
|  | sidebar | `sidebar.background`, `title_bar.background`, `tab_bar.background` | Slightly distinct tone from canvas. |
|  | elevated | `popover.background` | Popover, menu, dialog; differs from canvas + `border`, never a shadow. |
|  | scrim | `overlay` | Semi-transparent solid layer behind dialogs. |
| **Label** | primary | `foreground` | Titles, body, active icons (≥ 4.5:1 contrast). |
|  | secondary | `secondary.foreground` | Subtitles, metadata, section headers. |
|  | tertiary / disabled | `muted.foreground` | Placeholders, hints, disabled text only. |
| **Separator & Fill** | separator | `border`, `sidebar.border`, `table.row.border` | 1px hairline, ~8–12% opacity look. |
|  | separator-strong | `input.border` | Input/control border and popover outline. |
|  | fill-hover | `list.hover.background`, `secondary.hover.background` | Hover for rows and ghost buttons. |
|  | fill-active | `secondary.background`, `muted.background` | Pressed state, input fill, neutral pill. |
|  | selection (focused) | `list.active.background`, `table.active.background` | Active row selection in focused pane. |
| **Accent & Status** | accent | `primary.background`, `ring`, `link` | The single project accent: primary CTA, focus ring, links. |
|  | accent-hover | `primary.hover.background` | Hover variant of accent. |
|  | accent-fg | `primary.foreground` | Text on accent (≥ 4.5:1). |
|  | status | `danger.*`, `warning.*`, `success.*`, `info.*` | System status, validation, destructive actions only. |

> Note: GPUI Kit's `accent.background` means **neutral hover** (menu/list item), not the brand accent. The brand accent is `primary.background`.

### C. Color Usage Rules

* **90 / 10 Proportion:** At least 90% of screen area uses neutral roles (surface, label, separator, fill).
* **Readable Text:** Essential text uses `foreground` or `secondary.foreground`, never `muted.foreground`.
* **Accent Cap:** At most **one** `Button::primary()` per view, toolbar, panel, or dialog. Others use the default (secondary), `.ghost()`, or `.outline()` variants.
* **Status Colors:** `.danger()` / `warning` / `success` only for status, validation, and destructive actions.

### D. Typography (Desktop Scale)

Use `.tabular-nums` equivalent (OpenType `tnum` via `FontFeatures`) for numbers in tables, metrics, timestamps, and prices.

| Role | GPUI Style | Size |
| --- | --- | --- |
| **Window / Page Title** | `.text_xl().font_semibold()` | 20px |
| **Section Heading** | `.text_base().font_semibold()` | 16px |
| **Card / Panel Title** | `.text_sm().font_semibold()` | 14px |
| **Body (Default)** | `.text_size(px(13.))` or `.text_sm()` | 13–14px |
| **Secondary / Meta** | `.text_xs().text_color(cx.theme().secondary_foreground)` | 12px |
| **Micro / Badge** | `.text_size(px(11.)).font_medium()` | 11px (minimum) |
| **Code / Shortcut** | `.font_family(cx.theme().mono_font_family).text_size(px(11.))` or `Kbd` | 11px |

### E. Spacing & Density (4px scale)

* **Micro (`.gap_1()` / 4px):** Icon-to-text inside buttons.
* **Tight (`.gap_2()` / 8px):** Between toolbar buttons or list items.
* **Standard (`.p_3()` / 12px or `.p_4()` / 16px):** Panel, card, dialog padding.
* **Section (`.gap_6()` / 24px):** Between distinct content blocks.

Avoid arbitrary `px(..)` values except the 13px/11px text sizes and the fixed layout widths in §4.

## 3. Geometry & Concentric Corners

$$
R_{\text{inner}} = R_{\text{outer}} - P
$$

* **`.rounded_xl()` (12px) + `.p_1()` (4px)** → inner `.rounded_lg()` (8px).
* **`.rounded(px(16.))` + `.p_2()` (8px)** → inner `.rounded_lg()` (8px).
* **Standard controls (Button, Input, Select):** theme `radius` (6px) — let gpui-component apply it.
* **Pill / Capsule (Badge, search, segmented):** `.rounded_full()`.

## 4. Layout Architecture & Ergonomics

* **Window Structure:**
  * **Title Bar:** gpui-component `TitleBar` (client-decorated), `title_bar.background` + `title_bar.border`.
  * **Workstation Panels:** `DockArea` for left explorer / center tabs / right chat (resizable, serializable layout).
  * **Left Sidebar:** `Sidebar` or `.w(px(240.)).flex_shrink_0()`, `sidebar.background`, right `.border_r_1().border_color(cx.theme().sidebar_border)`.
  * **Main Content:** `.flex_1().min_w_0().overflow_hidden()` with `background` (`min_w_0` is mandatory).
  * **Toolbar:** `.h(px(48.))`, `background`, bottom hairline `border`.
  * **Floating (Dialog, Popover, PopupMenu, Tooltip):** `popover.background` + `border`; dialogs over `overlay`. Never a shadow.
* **Click Targets:**
  * Toolbar buttons & nav items: 28–32px (`.small()` or default size).
  * Primary buttons in dialogs/forms: 32–36px (default size). Never `.large()` in desktop chrome.
  * Icons: `Icon::new(IconName::..)` (Lucide) at `.size_4()` (16px).
* **Readable Content:** Long text, settings forms: `.max_w(px(672.))` (≈ `max-w-2xl`).
* **Large Data:** Lists and tables must virtualize (`uniform_list`, `List`, or `Table`). Never render all rows.
* **Keyboard Accessibility:** Every custom interactive element must `track_focus(&focus_handle)` and show a visible focus style using `cx.theme().ring`. Use GPUI `actions!` + key bindings for shortcuts; gpui-component controls already handle focus.

## 5. Animation & Micro-Interactions

* **Never use `linear` easing** for UI transitions.
* Use `Animation::new(Duration::from_millis(150))` with an ease-out curve (e.g. `ease_out_quint()`).
* Hover on rows/menus: `.hover(|s| s.bg(cx.theme().list_hover))`.
* Press feedback: `.active(|s| ..)` with `secondary.active.background` / `primary.active.background`.

## 6. Negative Constraints (STRICTLY PROHIBITED)

1. **No Shadows:** Never call `.shadow_sm()`, `.shadow_md()`, `.shadow_lg()`, `.shadow_xl()`, `.shadow_2xl()`, or `.shadow(..)` / `BoxShadow`. Theme `shadow` stays `false`.
2. **No Gradients:** Never use `linear_gradient(..)` or any gradient `Background`. All fills are solid.
3. **No Color Literals in Views:** Never use `rgb(0x..)`, `rgba(..)`, `hsla(..)`, `gpui::red()`/`white()`/`black()`, or hex strings in `core/arunika-ui/src/**`. Colors come from `cx.theme()` only; hex lives only in `themes/arunika.json`.
4. **No Mode Branching:** Never write `if cx.theme().mode.is_dark() { .. }` to pick colors. Put both values in the theme.
5. **No Thick Borders:** Only `.border_1()` hairlines with `border` / `input.border`. Never `.border_2()` or wider.
6. **No Card-Inside-Card:** Inside a panel, separate sub-sections with whitespace or hairline dividers, not another bordered box.
7. **No Mobile Sizing:** No 44–48px buttons or `.text_lg()` body text in desktop chrome.
8. **No Multiple Primary CTAs:** At most one `Button::primary()` per view/toolbar/dialog.
9. **No Layout Overflow:** Single-line titles truncate (`.truncate()` / `.text_ellipsis()`), flex children use `.min_w_0()`.
10. **No Web Runtime:** No WebView, HTML/CSS rendering, `gpui-shell` JavaScript runtime, or embedded web app in the UI.

**Allowed exceptions:** Document "paper" surfaces (Word/PDF/Deck/Grid viewers) render the document's own colors from the `core/` document engines; third-party brand logos (e.g. Google sign-in) ship as unmodified SVG assets.

## 7. Agent Self-Verification Checklist

* [ ] **Flat:** Zero `shadow*` calls; theme `shadow: false`?
* [ ] **Solid:** Zero `linear_gradient`?
* [ ] **Tokens:** Zero color literals in `src/**`; all colors from `cx.theme()`; ≥ 90% neutral area; ≥ 4.5:1 contrast?
* [ ] **Concentric Radius:** Inner radius = outer radius − padding?
* [ ] **Desktop Scale:** Controls 28–36px, body text 13–14px?
* [ ] **Theme Mode:** Light/dark switches via `ThemeMode` with no mode branching in views?
* [ ] **Tabular Numbers:** `tnum` on numeric columns/stats?
* [ ] **Keyboard Focus:** Custom interactive elements track focus and show a `ring` focus style?
* [ ] **Virtualized:** Large lists/tables use `uniform_list` / `List` / `Table`?
