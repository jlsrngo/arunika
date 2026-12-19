# GPUI Kit UI Guidelines

Repository UI rules for `ui/` (`arunika-ui`). Every rule cites the checked-out `gpui-kit v1.0.0` source (`9c586e3a6ee147841a75aed97a33dcc8f47a870f`).

## 1. Backend Selection

- Use `gpui-kit`'s default `gpui-pre` backend on Windows rather than `gpui-fast` (`crates/kit/Cargo.toml:19-28`).
- `gpui-fast 0.1.23` on Windows can stall frame delivery when `VSyncProvider` skips `!is_window_presentable(hwnd)` before clearing `fast_frame_request.pending` (`gpui-fast-windows-0.1.23/src/platform.rs:520-531`, `gpui-fast-windows-0.1.23/src/fast/frame_schedule.rs:66-72`).
- Under `gpui-pre`, `ExtendBeyondWindow::extend_beyond_window` is a no-op and popups render inside the window (`crates/base/src/beyond_window.rs:54-58`).

## 2. Bootstrap and Single `Root`

- Call `gpui_kit::init(cx)` once inside `application().run(...)` before opening windows (`skills/gpui-kit/references/coding-guides.md:101-118`).
- Open windows with `gpui_kit::open_window(...)` and return the application view directly—never wrap it in a second `Root`. `open_window` wraps the returned view in `base::Root::new(view, window, cx)` (`crates/kit/src/lib.rs:194-213`).
- Detach or await the `Task` returned by `gpui_kit::open_window(...)`; dropping it cancels window creation (`crates/kit/src/lib.rs:190-193`).
- `Root` owns window-level plugins, overlays, focus traps, and text selection (`crates/base/src/root.rs:58-68`, `crates/base/src/root.rs:134-150`, `skills/gpui-kit/references/coding-guides.md:114-120`).

## 3. Title Bar and Window Drag Areas

- Base custom-title-bar windows on `TitleBar::window_options()`, which sets `titlebar: Some(Self::title_bar_options())` and `app_owns_titlebar_drag: true` (`crates/component/src/title_bar.rs:101-111`).
- Interactive control groups inside a custom title bar must call `.on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())` so presses on controls do not initiate window dragging (`crates/story/src/title_bar.rs:84`).
- `TitleBar` itself tracks `state.should_move = !window.default_prevented()` and suppresses text selection on caption presses (`crates/component/src/title_bar.rs:536-573`).

## 4. Top-Bar Menus and Popovers

- Coordinate top-bar menus through a single owner (matching `AppMenuBar`) holding `selected_index: Option<usize>` and `action_context: Option<FocusHandle>` captured from `window.focused(cx)` on open, clearing `_subscription` and `popup_menu` on dismiss (`crates/component/src/menu/app_menu_bar.rs:28-35`, `crates/component/src/menu/app_menu_bar.rs:98-115`, `crates/component/src/menu/app_menu_bar.rs:223-233`).
- Menu triggers inside a drag-capable title bar must call `window.prevent_default(); cx.stop_propagation();` on left mouse down before toggling (`crates/component/src/menu/app_menu_bar.rs:248-255`, `crates/component/src/menu/app_menu_bar.rs:283-290`).
- Do **not** use disconnected `Button::dropdown_menu` triggers for a desktop top menu bar: `DropdownMenuPopover` sets `.overlay_closable(false)` (`crates/component/src/menu/dropdown_menu.rs:111-116`) and `Popover::on_mouse_down` calls `cx.stop_propagation()` and flips `open` without emitting `DismissEvent` on `PopupMenu` (`crates/base/src/popover.rs:415-425`), leaving `DropdownMenuState.menu` stale until a `DismissEvent` fires (`crates/component/src/menu/dropdown_menu.rs:146-163`).
- Do **not** call `window.refresh()` inside `Popover::on_open_change`: `PopoverState::transition_to` calls `on_open_change` immediately before `cx.notify()` (`crates/base/src/popover.rs:196-199`).
- When subscribing to `PopupMenu` `DismissEvent`, capture `Weak` handles so `menu_state -> menu -> listener -> menu_state` cannot leak (`crates/component/src/menu/dropdown_menu.rs:146-163`).
- `PopupMenu` exposes `.id("popup-menu").test_support()`, emits `DismissEvent` on cancel/click-outside (`on_mouse_down_out`), and resolves shortcut hints in order `[action_context, trigger_focus_handle, previous_focus_handle, focus_handle]` (`crates/component/src/menu/popup_menu.rs:1237-1299`, `crates/component/src/menu/popup_menu.rs:1317-1326`, `crates/component/src/menu/popup_menu.rs:1767-1782`).
- Note that `Popup` captures trigger bounds via `canvas` and calls `window.request_animation_frame()` on the first open capture (`crates/base/src/popup.rs:183-201`).

## 5. Focus, Keys, and Actions

- Call `cx.bind_keys(...)` before building menus so shortcut hints and bindings exist when menus render (`skills/gpui-kit/references/coding-guides.md:470-476`).
- Attach `key_context` and `on_action` handlers to the same focused region (`skills/gpui-kit/references/coding-guides.md:494-498`).
- Retain `FocusHandle` in the owning entity, transfer focus when opening overlays, restore it on dismissal, and do not request focus unconditionally in `render` (`skills/gpui-kit/references/coding-guides.md:478-485`).
- Only call `cx.stop_propagation()` where a nested interaction must block its parent from handling the same event (`skills/gpui-kit/references/coding-guides.md:466-468`).

## 6. Async Work, UI Thread, and `cx.notify()`

- Do not perform disk I/O, blocking locks, or async launches unconditionally inside `render` (`skills/gpui-kit/references/coding-guides.md:509-515`, `skills/gpui-kit/references/coding-guides.md:845-855`).
- Start async work from events, lifecycle hooks, or named methods; capture weak entities; mutate entity state on the GPUI context; notify once after coherent state updates; reject stale results using identity or revision checks (`skills/gpui-kit/references/coding-guides.md:509-525`).
- Notify the narrowest owning entity and avoid rebuilding entities, subscriptions, or focus handles on every frame (`skills/gpui-kit/references/coding-guides.md:845-855`).
- Represent async states explicitly (`idle`, `loading`, `loaded`, `failed`) and keep usable previous data while refreshing (`skills/gpui-kit/references/coding-guides.md:516-519`).

## 7. Headless UI Interaction Testing

- Add `test-support` to `[dev-dependencies]` using the exact same `gpui-kit` version/source as `[dependencies]` (`skills/gpui-kit/references/gpui/test.md:21-28`).
- Use `#[gpui_kit::test]` and explicit imports from `gpui_kit::test::TestWindowExt`—avoid `use gpui_kit::*;` in test modules because it can shadow `#[test]` (`skills/gpui-kit/references/gpui/test.md:13-22`).
- Mark custom elements with `.id(...).test_support()` before `.track_focus(&handle)` (`skills/gpui-kit/references/gpui/test.md:52-57`).
- Dispatch real clicks and key presses through `TestWindowExt` instead of calling handlers directly (`skills/gpui-kit/references/gpui/test.md:58-62`).
- After pressing `escape` on a `PopupMenu`, await `cx.wait_for(..., |window, _| window.try_find("popup-menu").is_none()).await` because dismissal propagates asynchronously via `DismissEvent` (`crates/kit/tests/integration/menu.rs:88-102`).
