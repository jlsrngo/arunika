# DESIGN.md — Desktop UI System (Tailwind CSS — Strict Flat Edition)

> **Instruction for AI Agents:** This document is a strict design guardrail contract for building **Desktop** application interfaces using **TypeScript, Vite, and Tailwind CSS**. It is **brand-agnostic** (does not lock specific hex colors) and **strictly flat** (zero drop-shadows and zero gradients). Use the existing project's color palette, while strictly obeying all hierarchy rules, semantic tokens, geometry formulas, and prohibited patterns below.

## 1. Core Philosophy (Desktop-First & Strict Flat)

* **High Information Density, Zero Visual Pollution:** Design for wide screens and pointer precision, not oversized mobile-style buttons.
* **100% Flat Surface (No Shadows & No Gradients):** No shadow effects (`shadow-*`) and no gradients (`bg-gradient-*`). Depth and separation between elements are formed **only** through:
  1. Surface tone differences (`--surface-canvas`, `--surface-sidebar`, `--surface-elevated`).
  2. Thin hairline dividers (`--separator`).
  3. Disciplined whitespace.
* **Strict Layer Separation:** Separate the **Content Layer** (flat, clean, data-focused) from the **Control Layer** (sidebar, toolbar, popover, modal distinguished via background tone, optional `backdrop-blur`, and `border-[var(--separator)]`).
* **Native Feel:** Prioritize system fonts, low-opacity hairline borders, and fast, responsive micro-interactions.

## 2. Locked Design Tokens (Tailwind CSS)

Agents **must** follow the typography scale, semantic color roles, and spacing below. Avoid arbitrary values like `p-[13px]` or `rounded-[7px]` except where explicitly permitted below.

### A. Typography (Desktop Scale)

Always apply `font-sans antialiased` at the application root. Use `tabular-nums` on all numbers, tables, prices, timestamps, or metrics so columns never shift.

| Role | Tailwind Class | Size | Notes |
| --- | --- | --- | --- |
| **Window / Page Title** | `text-xl font-semibold tracking-tight` | `20px` | Main page title. |
| **Section Heading** | `text-base font-semibold tracking-tight` | `16px` | Major section heading. |
| **Card / Panel Title** | `text-sm font-semibold` | `14px` | Group or dialog title. |
| **Body (Default)** | `text-[13px] leading-5 font-normal` or `text-sm` | `13px–14px` | Desktop application reading standard. |
| **Secondary / Meta** | `text-xs leading-4 text-[var(--label-secondary)]` | `12px` | Descriptions, labels, timestamps. |
| **Micro / Badge** | `text-[11px] font-medium leading-none` | `11px` | Minimum text size floor. |
| **Code / Shortcut** | `font-mono text-[11px]` | `11px` | Keyboard shortcuts (`⌘K`), IDs, logs. |

### B. Color Hierarchy (Brand-Agnostic — Light & Dark Semantic Roles)

This document **does not lock specific hex values**. AI agents must map the project's color palette into the following 4 semantic role layers (switch themes via the `.dark` class at root — **forbidden** to stack repetitive `dark:...` classes on every component):

#### 1. Semantic Token Contract (Define in `src/index.css`)

| Layer | Token Name | Role & Contrast / Tone Rule |
| --- | --- | --- |
| **Layer 1: Surface** | `--surface-canvas` | Main content background (flattest and most neutral). |
|  | `--surface-sidebar` | Sidebar / inset toolbar background (slightly distinct tone from canvas). |
|  | `--surface-elevated` | Popover, menu, modal background (must differ in tone from canvas + `border-[var(--separator-strong)]` instead of shadow). |
|  | `--surface-scrim` | Semi-transparent solid dimming layer behind modals/dialogs. |
| **Layer 2: Label** | `--label-primary` | Titles, primary copy, active icons (must pass $\ge 4.5:1$ contrast against surface). |
|  | `--label-secondary` | Subtitles, metadata, section headers (medium contrast, clearly legible). |
|  | `--label-tertiary` | Placeholders, non-essential hints (supporting text only). |
|  | `--label-quaternary` | Disabled text/icons or decorative watermarks. |
| **Layer 3: Separator & Fill** | `--separator` | Low-opacity `1px` hairline divider (~8%–12% opacity), never harsh solid gray. |
|  | `--separator-strong` | Light focus control/input border & modal/popover outer border (~15%–22% opacity). |
|  | `--fill-hover` | Subtle neutral hover state for list rows / ghost buttons. |
|  | `--fill-active` | Pressed state, input background, or neutral pill. |
|  | `--fill-inactive-select` | Item selection color when window/panel is unfocused (`blur`). |
| **Layer 4: Accent & Status** | `--accent` | **1 primary solid project accent color** for primary CTA, focus rings, and links. |
|  | `--accent-hover` | Solid hover variant of `--accent` (slightly darker/lighter per mode). |
|  | `--accent-fg` | Text/icon color on top of `--accent` (must pass $\ge 4.5:1$ contrast). |
|  | `--accent-subtle` | Soft transparent variant of `--accent` (~12%–20%) for active row selection. |
|  | `--status-danger` / `-warning` / `-success` | Solid functional semantic colors for errors, warnings, and success. |

*(Map these tokens to Tailwind v4 via `@theme inline` or Tailwind v3 via `theme.extend.colors`.)*

#### 2. Color Hierarchy Usage Rules

* **90 / 10 Proportion:** At least 90% of screen area must use neutral tokens (`--surface-*`, `--label-*`, `--separator`, `--fill-*`).
* **Readable Text:** Body copy and active controls may only use `--label-primary` or `--label-secondary` (never use `--label-tertiary` for essential readable text).
* **Accent Cap:** At most **1 solid `--accent` button (primary CTA)** per view, toolbar, panel, or modal. All others use secondary (`--fill-active`) or ghost (`--fill-hover`) styles.
* **Desktop States (Active vs. Inactive):** Selected items use `--accent-subtle` when the panel is active/focused, dropping to `--fill-inactive-select` when the panel loses focus (`window` blur or inactive pane).
* **Status Colors:** `--status-danger`, `--status-warning`, and `--status-success` are used only for system status, badges, form validation, and destructive actions.

### C. Spacing & Density

Use the `4px` multiple scale:

* **Micro (`gap-1` / `4px`):** Icon-to-text gap inside buttons.
* **Tight (`gap-2` / `8px`):** Gap between toolbar buttons or list items.
* **Standard (`p-3` / `12px` or `p-4` / `16px`):** Internal padding for panels, cards, and dialogs.
* **Section (`gap-6` / `24px`):** Separation between distinct content blocks.

## 3. Geometry & Concentric Corner Rules

Rounded elements inside rounded containers **must** follow the concentric formula:

$$
R_{\text{inner}} = R_{\text{outer}} - P
$$

Use these Tailwind class pairs so corners never clash:

* **Outer Container `rounded-2xl` (`16px`) + Padding `p-2` (`8px`)** $\rightarrow$ Inner Element `rounded-lg` (`8px`).
* **Outer Container `rounded-xl` (`12px`) + Padding `p-1` (`4px`)** $\rightarrow$ Inner Element `rounded-lg` (`8px`).
* **Standard Controls (Button, Input, Select):** `rounded-md` (`6px`) or `rounded-lg` (`8px`).
* **Pill / Capsule (Badge, Search Bar, Segmented Control):** `rounded-full`.

## 4. Layout Architecture & Desktop Ergonomics

* **Standard Window Structure:**
  * **Left Sidebar:** Fixed width `w-56` or `w-60` (`shrink-0`), `bg-[var(--surface-sidebar)]` with right border `border-r border-[var(--separator)]`.
  * **Main Content:** `flex-1 min-w-0 overflow-y-auto bg-[var(--surface-canvas)]` (`min-w-0` is mandatory to prevent flex container overflow).
  * **Top Toolbar:** Height `h-12` (`48px`), `sticky top-0 z-10`, `bg-[var(--surface-canvas)] border-b border-[var(--separator)]`.
  * **Floating Elements (Modal, Popover, Dropdown):** Use `bg-[var(--surface-elevated)] border border-[var(--separator-strong)]` **without `shadow-*`** (for modals, add semi-transparent solid backdrop `bg-[var(--surface-scrim)]`).
* **Click Target Sizes (Pointer Ergonomics):**
  * Toolbar buttons & nav items: height `h-7` (`28px`) or `h-8` (`32px`).
  * Primary buttons in modals/forms: height `h-8` (`32px`) or `h-9` (`36px`).
  * Standard icons: `w-4 h-4` (`16px`), `strokeWidth={1.75}`.
* **Readable Content Guide:** For long text, articles, or settings forms, constrain width with `max-w-2xl` or `max-w-prose` (`65ch`) for comfortable wide-monitor reading.
* **Keyboard Accessibility:** Every interactive element **must** have a clear focus indicator:
  `focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-[var(--accent)]/60`

## 5. Animation & Micro-Interactions

* **Never use `linear` easing** for UI transitions.
* Use fast, smooth transitions: `transition-all duration-150 ease-out` or spring curve `ease-[cubic-bezier(0.22,1,0.36,1)]`.
* Provide subtle press feedback on primary buttons: `active:scale-[0.98]`.
* Hover on list items (sidebar/menu): `hover:bg-[var(--fill-hover)]`.

## 6. Negative Constraints (STRICTLY PROHIBITED)

AI Agents are **FORBIDDEN** from doing the following:

1. **No Shadows of Any Kind:** Never use `shadow-sm`, `shadow`, `shadow-md`, `shadow-lg`, `shadow-xl`, `shadow-2xl`, `drop-shadow-*`, or custom `box-shadow`—even on modals, dropdowns, tooltips, or popovers.
2. **No Gradients of Any Kind:** Never use `bg-gradient-to-*`, `from-*`, `via-*`, `to-*`, `linear-gradient`, or `radial-gradient` on backgrounds, buttons, text, or borders. All colors must be **solid flat**.
3. **No Card-Inside-Card Nesting:** When data is already inside a panel/card, separate sub-sections with whitespace or `divide-y divide-[var(--separator)]`, not another bordered box.
4. **No Raw Color Utilities:** Never use `bg-gray-*`, `bg-slate-*`, `text-zinc-*`, `bg-blue-*`, or literal hex values in `.tsx`. Always use semantic tokens (`--surface-*`, `--label-*`, `--separator`, `--fill-*`, `--accent`).
5. **No Thick/Solid Borders:** Never use `border-2`, `border-gray-200`, `border-gray-300`, or `border-neutral-700`. Always use low-opacity hairlines (`border-[var(--separator)]` or `--separator-strong`).
6. **No Mobile Sizing on Desktop:** Never build `h-12` (`48px`) buttons or `text-lg` body text for standard desktop UI.
7. **No Multiple Primary CTAs:** Within one toolbar, modal, or view, allow at most **1 primary accent button** (`--accent`). Other actions must use secondary or ghost styles.
8. **No Broken Layouts on Long Content:** Always add `truncate` on single-line titles and `min-w-0` on flex children so text never pushes layout off-screen.

## 7. Agent Self-Verification Checklist

Before completing UI code, agents must verify all 8 points:

* [ ] **100% Flat (No Shadow):** Zero `shadow-*` or `drop-shadow-*` classes across all components (including modals/popovers)?
* [ ] **100% Solid (No Gradient):** Zero `bg-gradient-*` or `linear-gradient` in backgrounds, buttons, or text?
* [ ] **Color Hierarchy & Tokens:** All colors use semantic tokens without raw classes (`bg-gray-*`, `bg-blue-*`, or literal hex), pass $\ge 4.5:1$ contrast, and maintain >= 90% neutral area?
* [ ] **Concentric Radius:** Inner element radius is smaller than its outer container (`inner = outer - padding`)?
* [ ] **Desktop Scale:** Button heights are `h-7`–`h-9` and body text is `13px–14px`?
* [ ] **Dark Mode:** Theme switching works automatically via root `.dark` class without `dark:` class clutter in components?
* [ ] **Tabular Numbers:** Numbers in tables/stats use `tabular-nums`?
* [ ] **Keyboard Focus:** All buttons and inputs include `focus-visible:ring-2`?
