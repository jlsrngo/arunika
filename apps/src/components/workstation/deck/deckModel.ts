export interface DeckRunView {
  text: string;
  bold?: boolean;
  italic?: boolean;
  underline?: boolean;
  color?: string;
  fontSizePt?: number;
}

export type DeckElementView =
  | {
      kind: "text_box";
      xPt: number;
      yPt: number;
      wPt: number;
      hPt: number;
      paragraphs: DeckRunView[][];
      align?: "left" | "center" | "right";
      fillColor?: string;
      bullet?: boolean;
    }
  | {
      kind: "shape";
      shape: "rect" | "round_rect" | "ellipse" | "line";
      xPt: number;
      yPt: number;
      wPt: number;
      hPt: number;
      fillColor?: string;
      lineColor?: string;
      text?: string;
    }
  | {
      kind: "table";
      xPt: number;
      yPt: number;
      wPt: number;
      hPt: number;
      rows: string[][];
      hasHeader?: boolean;
    }
  | {
      kind: "image";
      mediaId: string;
      xPt: number;
      yPt: number;
      wPt: number;
      hPt: number;
      alt?: string;
    }
  | {
      kind: "chart";
      xPt: number;
      yPt: number;
      wPt: number;
      hPt: number;
      chartTitle: string;
      chartKind: string;
      categories: string[];
      series: { name: string; values: number[] }[];
    }
  | {
      kind: "smart_art";
      xPt: number;
      yPt: number;
      wPt: number;
      hPt: number;
      smartKind: string;
      items: string[];
    }
  | {
      kind: "media";
      xPt: number;
      yPt: number;
      wPt: number;
      hPt: number;
      mediaKind: string;
      label: string;
    };

export interface DeckSlideView {
  title: string;
  subtitle?: string;
  backgroundColor?: string;
  elements: DeckElementView[];
  notes?: string;
  transition?: string;
  hidden?: boolean;
}

export interface DeckDocumentView {
  title: string;
  author: string;
  aspect: "widescreen16x9" | "standard4x3";
  themeBg: string;
  themePrimary: string;
  themeAccent: string;
  themeText: string;
  slides: DeckSlideView[];
  mediaBase64: Record<string, string>;
}

export function parseDeckMapJson(raw: unknown, fallbackTitle: string): DeckDocumentView {
  const data = (raw && typeof raw === "object" ? raw : {}) as Record<string, unknown>;
  const title = typeof data.title === "string" && data.title.trim() ? data.title : fallbackTitle;
  const author = typeof data.author === "string" ? data.author : "Arunika";
  const aspect = data.aspect === "standard4x3" ? "standard4x3" : "widescreen16x9";
  const theme = (data.theme && typeof data.theme === "object" ? data.theme : {}) as Record<
    string,
    unknown
  >;
  const mediaBase64: Record<string, string> = {};
  if (data.media_base64 && typeof data.media_base64 === "object") {
    for (const [k, v] of Object.entries(data.media_base64 as Record<string, unknown>)) {
      if (typeof v === "string") mediaBase64[k] = v;
    }
  }

  const slides: DeckSlideView[] = [];
  const rawSlides = Array.isArray(data.slides) ? data.slides : [];
  for (const rs of rawSlides) {
    if (!rs || typeof rs !== "object") continue;
    const s = rs as Record<string, unknown>;
    const elements: DeckElementView[] = [];
    const rawEls = Array.isArray(s.elements) ? s.elements : [];
    for (const re of rawEls) {
      if (!re || typeof re !== "object") continue;
      const e = re as Record<string, unknown>;
      const xPt = typeof e.x_pt === "number" ? e.x_pt : 48;
      const yPt = typeof e.y_pt === "number" ? e.y_pt : 110;
      const wPt = typeof e.w_pt === "number" ? e.w_pt : 400;
      const hPt = typeof e.h_pt === "number" ? e.h_pt : 180;
      if (e.kind === "text_box") {
        const paragraphs: DeckRunView[][] = Array.isArray(e.paragraphs)
          ? e.paragraphs.map((p) =>
              Array.isArray(p)
                ? p.map((r) => {
                    const ro = (r && typeof r === "object" ? r : {}) as Record<string, unknown>;
                    return {
                      text: String(ro.text || ""),
                      bold: Boolean(ro.bold),
                      italic: Boolean(ro.italic),
                      underline: Boolean(ro.underline),
                      color: typeof ro.color === "string" ? ro.color : undefined,
                      fontSizePt: typeof ro.font_size_pt === "number" ? ro.font_size_pt : undefined,
                    };
                  })
                : []
            )
          : [];
        elements.push({
          kind: "text_box",
          xPt,
          yPt,
          wPt,
          hPt,
          paragraphs,
          align:
            e.align === "center" || e.align === "right" || e.align === "left"
              ? e.align
              : "left",
          fillColor: typeof e.fill_color === "string" ? e.fill_color : undefined,
          bullet: Boolean(e.bullet),
        });
      } else if (e.kind === "shape") {
        elements.push({
          kind: "shape",
          shape:
            e.shape === "round_rect" || e.shape === "ellipse" || e.shape === "line"
              ? e.shape
              : "rect",
          xPt,
          yPt,
          wPt,
          hPt,
          fillColor: typeof e.fill_color === "string" ? e.fill_color : undefined,
          lineColor: typeof e.line_color === "string" ? e.line_color : undefined,
          text: typeof e.text === "string" ? e.text : undefined,
        });
      } else if (e.kind === "table" && Array.isArray(e.rows)) {
        const rows = e.rows.map((r) =>
          Array.isArray(r) ? r.map((c) => String(c ?? "")) : []
        );
        elements.push({
          kind: "table",
          xPt,
          yPt,
          wPt,
          hPt,
          rows,
          hasHeader: e.has_header !== false,
        });
      } else if (e.kind === "image" && typeof e.media_id === "string") {
        elements.push({
          kind: "image",
          mediaId: e.media_id,
          xPt,
          yPt,
          wPt,
          hPt,
          alt: typeof e.alt === "string" ? e.alt : undefined,
        });
      } else if (e.kind === "chart" && e.chart && typeof e.chart === "object") {
        const ch = e.chart as Record<string, unknown>;
        elements.push({
          kind: "chart",
          xPt,
          yPt,
          wPt,
          hPt,
          chartTitle: String(ch.title || "Chart"),
          chartKind: typeof ch.kind === "string" ? ch.kind : "column",
          categories: Array.isArray(ch.categories) ? ch.categories.map(String) : [],
          series: Array.isArray(ch.series)
            ? ch.series.map((sr) => {
                const sro = (sr && typeof sr === "object" ? sr : {}) as Record<string, unknown>;
                return {
                  name: String(sro.name || ""),
                  values: Array.isArray(sro.values)
                    ? sro.values.map((v) => Number(v) || 0)
                    : [],
                };
              })
            : [],
        });
      } else if (e.kind === "smart_art") {
        elements.push({
          kind: "smart_art",
          xPt,
          yPt,
          wPt,
          hPt,
          smartKind: typeof e.smart_kind === "string" ? e.smart_kind : "list",
          items: Array.isArray(e.items) ? e.items.map(String) : [],
        });
      } else if (e.kind === "media") {
        elements.push({
          kind: "media",
          xPt,
          yPt,
          wPt,
          hPt,
          mediaKind: typeof e.media_kind === "string" ? e.media_kind : "audio",
          label: typeof e.label === "string" && e.label ? e.label : String(e.media_id || "Media"),
        });
      }
    }

    slides.push({
      title: typeof s.title === "string" ? s.title : "",
      subtitle: typeof s.subtitle === "string" ? s.subtitle : undefined,
      backgroundColor: typeof s.background_color === "string" ? s.background_color : undefined,
      elements,
      notes: typeof s.notes === "string" ? s.notes : undefined,
      transition: typeof s.transition === "string" ? s.transition : undefined,
      hidden: Boolean(s.hidden),
    });
  }

  return {
    title,
    author,
    aspect,
    themeBg: typeof theme.bg_color === "string" ? theme.bg_color : "#FFFFFF",
    themePrimary: typeof theme.primary_color === "string" ? theme.primary_color : "#0F172A",
    themeAccent: typeof theme.accent_color === "string" ? theme.accent_color : "#2563EB",
    themeText: typeof theme.text_color === "string" ? theme.text_color : "#1E293B",
    slides,
    mediaBase64,
  };
}

export function parseDeckFromText(content: string, fallbackTitle: string): DeckDocumentView {
  const trimmed = content.trim();
  if (trimmed.startsWith("{")) {
    try {
      const parsed = JSON.parse(trimmed);
      if (parsed && Array.isArray(parsed.slides)) {
        return parseDeckMapJson(parsed, fallbackTitle);
      }
    } catch {
    }
  }
  const sections = content.split(/\n---\n/);
  const slides: DeckSlideView[] = sections
    .map((sec) => {
      const lines = sec.split(/\r?\n/).filter((l) => l.trim().length > 0);
      const heading = lines.find((l) => l.startsWith("#"))?.replace(/^#+\s*/, "") || "";
      const bullets = lines
        .filter((l) => l.startsWith("- ") || l.startsWith("* "))
        .map((l) => [{ text: l.slice(2).trim() }]);
      return {
        title: heading || fallbackTitle,
        elements:
          bullets.length > 0
            ? [
                {
                  kind: "text_box" as const,
                  xPt: 48,
                  yPt: 110,
                  wPt: 864,
                  hPt: 360,
                  paragraphs: bullets,
                  bullet: true,
                },
              ]
            : [],
      };
    })
    .filter((s) => s.title || s.elements.length > 0);

  return {
    title: fallbackTitle,
    author: "Arunika",
    aspect: "widescreen16x9",
    themeBg: "#FFFFFF",
    themePrimary: "#0F172A",
    themeAccent: "#2563EB",
    themeText: "#1E293B",
    slides: slides.length > 0 ? slides : [{ title: fallbackTitle, elements: [] }],
    mediaBase64: {},
  };
}
