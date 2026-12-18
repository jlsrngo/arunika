
const CACHE_NAME = "artcraft-wasm-cache-v1";

const ARTCRAFT_RESOURCES = [
  "/artcraft/pdfcraft/index.html",
  "/artcraft/pdfcraft/pdfcraft-web-81b252c29472c32d.js",
  "/artcraft/pdfcraft/pdfcraft-web-81b252c29472c32d_bg.wasm",
  "/artcraft/deckcraft/index.html",
  "/artcraft/deckcraft/deckcraft-web-fab210fd8f1d65cb.js",
  "/artcraft/deckcraft/deckcraft-web-fab210fd8f1d65cb_bg.wasm",
];

let preloaded = false;

export function initArtCraftPreloader() {
  if (preloaded || typeof window === "undefined") return;
  preloaded = true;

  const scheduleIdle = window.requestIdleCallback || ((cb) => setTimeout(cb, 600));

  scheduleIdle(async () => {
    try {
      if ("caches" in window) {
        const cache = await caches.open(CACHE_NAME);
        for (const url of ARTCRAFT_RESOURCES) {
          const match = await cache.match(url);
          if (!match) {
            fetch(url, { cache: "force-cache" })
              .then((res) => {
                if (res.ok) {
                  cache.put(url, res.clone());
                }
              })
              .catch(() => {});
          }
        }
      } else {
        for (const url of ARTCRAFT_RESOURCES) {
          fetch(url, { cache: "force-cache" }).catch(() => {});
        }
      }

    } catch (err) {
      console.warn("[ArtCraft Preloader] Background cache warning:", err);
    }
  });
}

export function disableDefaultWebBehaviors(targetWindow: Window, isChildIframe = false) {
  if (!targetWindow) return;
  try {
    targetWindow.addEventListener(
      "contextmenu",
      (e) => {
        e.preventDefault();
      },
      { capture: true }
    );

    targetWindow.print = () => {
      window.top?.dispatchEvent(new CustomEvent("arunika-quick-open-file"));
    };
    try {
      (targetWindow as any).find = () => false;
    } catch {}

    targetWindow.addEventListener(
      "keydown",
      (e) => {
        const key = e.key.toLowerCase();
        const isMod = e.ctrlKey || e.metaKey;

        if (isMod && key === "p") {
          e.preventDefault();
          if (isChildIframe) {
            e.stopPropagation();
            window.top?.dispatchEvent(new CustomEvent("arunika-quick-open-file"));
          }
          return;
        }

        if (isMod && e.shiftKey && key === "f") {
          e.preventDefault();
          if (isChildIframe) {
            e.stopPropagation();
            window.top?.dispatchEvent(new CustomEvent("arunika-workspace-search"));
          }
          return;
        }

        if (isChildIframe && e.key === "Escape") {
          window.top?.dispatchEvent(new KeyboardEvent("keydown", { key: "Escape", bubbles: true }));
        }

        if (
          e.key === "F1" ||
          e.key === "F3" ||
          e.key === "F5" ||
          e.key === "F6" ||
          e.key === "F7" ||
          e.key === "F10" ||
          e.key === "F12"
        ) {
          e.preventDefault();
          return;
        }

        if (
          e.key === "BrowserBack" ||
          e.key === "BrowserForward" ||
          e.key === "BrowserRefresh" ||
          e.key === "BrowserStop" ||
          e.key === "BrowserSearch" ||
          e.key === "BrowserFavorites" ||
          e.key === "BrowserHome"
        ) {
          e.preventDefault();
          return;
        }

        if (
          e.altKey &&
          !isMod &&
          (e.key === "ArrowLeft" || e.key === "ArrowRight" || e.key === "Home" || key === "d")
        ) {
          e.preventDefault();
          return;
        }

        if (isMod) {
          const blockedCtrlKeys = new Set([
            "r",
            "g",
            "f",
            "h",
            "j",
            "d",
            "u",
            "t",
            "n",
            "w",
            "l",
            "k",
            "e",
            "m",
            "o",
            "y",
          ]);
          if (blockedCtrlKeys.has(key)) {
            e.preventDefault();
            return;
          }
          if (e.shiftKey && (key === "i" || key === "c" || key === "delete")) {
            e.preventDefault();
            return;
          }
        }
      },
      { capture: true }
    );

    const blockBrowserMouseButtons = (e: MouseEvent) => {
      if (e.button === 3 || e.button === 4) {
        e.preventDefault();
        e.stopPropagation();
      } else if (e.button === 1) {
        const target = e.target as HTMLElement | null;
        if (target && target.closest?.("a")) {
          e.preventDefault();
        }
      }
    };
    targetWindow.addEventListener("mousedown", blockBrowserMouseButtons, { capture: true });
    targetWindow.addEventListener("mouseup", blockBrowserMouseButtons, { capture: true });
    targetWindow.addEventListener("auxclick", blockBrowserMouseButtons, { capture: true });

    if (!isChildIframe) {
      targetWindow.addEventListener(
        "wheel",
        (e) => {
          if (e.ctrlKey || e.metaKey) {
            e.preventDefault();
          }
        },
        { capture: true, passive: false }
      );
    }

    targetWindow.addEventListener(
      "dragstart",
      (e) => {
        const target = e.target as HTMLElement | null;
        if (
          target &&
          (target.tagName === "IMG" || target.tagName === "A") &&
          target.getAttribute("draggable") !== "true"
        ) {
          e.preventDefault();
        }
      },
      { capture: true }
    );

    targetWindow.addEventListener("dragover", (e) => e.preventDefault(), { capture: false });
    targetWindow.addEventListener("drop", (e) => e.preventDefault(), { capture: false });
  } catch {}
}

export function bindArtCraftIframeGuards(iframe: HTMLIFrameElement | null) {
  if (!iframe || !iframe.contentWindow) return;
  disableDefaultWebBehaviors(iframe.contentWindow, true);
}
