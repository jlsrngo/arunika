export interface PdfChartSeriesView {
  name: string;
  values: number[];
}

export type PdfElementView =
  | {
      kind: "heading";
      level: number;
      text: string;
      xPt: number;
      yPt: number;
      color?: string;
    }
  | {
      kind: "text";
      text: string;
      xPt: number;
      yPt: number;
      fontSizePt: number;
      bold?: boolean;
      italic?: boolean;
      color?: string;
      maxWidthPt?: number;
    }
  | {
      kind: "table";
      xPt: number;
      yPt: number;
      colWidthsPt: number[];
      rows: string[][];
      hasHeader?: boolean;
    }
  | {
      kind: "shape";
      shape: "rect" | "line" | "circle";
      xPt: number;
      yPt: number;
      wPt: number;
      hPt: number;
      fillColor?: string;
      strokeColor?: string;
      lineWidthPt?: number;
    }
  | {
      kind: "chart";
      xPt: number;
      yPt: number;
      wPt: number;
      hPt: number;
      chartKind: string;
      title: string;
      categories: string[];
      series: PdfChartSeriesView[];
    };

export interface PdfAnnotationView {
  xPt: number;
  yPt: number;
  text: string;
  author: string;
}

export interface PdfBookmarkView {
  title: string;
  pageIndex: number;
  level: number;
}

export interface PdfPageView {
  widthPt: number;
  heightPt: number;
  rotationDeg: number;
  elements: PdfElementView[];
  header?: string;
  footer?: string;
  watermark?: string;
  annotations: PdfAnnotationView[];
}

export interface PdfDocumentView {
  title: string;
  author: string;
  subject: string;
  pages: PdfPageView[];
  bookmarks: PdfBookmarkView[];
}

export function parsePdfMapJson(raw: unknown, fallbackTitle = "Document.pdf"): PdfDocumentView {
  const obj = (raw && typeof raw === "object" ? raw : {}) as Record<string, unknown>;
  const rawPages = Array.isArray(obj.pages) ? obj.pages : [];
  const pages: PdfPageView[] = rawPages.map((pRaw) => {
    const p = (pRaw && typeof pRaw === "object" ? pRaw : {}) as Record<string, unknown>;
    const rawElements = Array.isArray(p.elements) ? p.elements : [];
    const elements: PdfElementView[] = rawElements.map((eRaw) => {
      const e = (eRaw && typeof eRaw === "object" ? eRaw : {}) as Record<string, unknown>;
      const kind = String(e.kind || "text");
      if (kind === "heading") {
        return {
          kind: "heading",
          level: Number(e.level || 1),
          text: String(e.text || ""),
          xPt: Number(e.x_pt ?? 54),
          yPt: Number(e.y_pt ?? 56),
          color: typeof e.color === "string" ? e.color : undefined,
        };
      }
      if (kind === "table") {
        return {
          kind: "table",
          xPt: Number(e.x_pt ?? 54),
          yPt: Number(e.y_pt ?? 120),
          colWidthsPt: Array.isArray(e.col_widths_pt) ? e.col_widths_pt.map(Number) : [],
          rows: Array.isArray(e.rows)
            ? e.rows.map((r) => (Array.isArray(r) ? r.map(String) : []))
            : [],
          hasHeader: e.has_header !== false,
        };
      }
      if (kind === "shape") {
        const s = String(e.shape || "rect");
        return {
          kind: "shape",
          shape: s === "line" || s === "circle" ? s : "rect",
          xPt: Number(e.x_pt ?? 54),
          yPt: Number(e.y_pt ?? 100),
          wPt: Number(e.w_pt ?? 120),
          hPt: Number(e.h_pt ?? 60),
          fillColor: typeof e.fill_color === "string" ? e.fill_color : undefined,
          strokeColor: typeof e.stroke_color === "string" ? e.stroke_color : undefined,
          lineWidthPt: typeof e.line_width_pt === "number" ? e.line_width_pt : 1,
        };
      }
      if (kind === "chart") {
        return {
          kind: "chart",
          xPt: Number(e.x_pt ?? 54),
          yPt: Number(e.y_pt ?? 180),
          wPt: Number(e.w_pt ?? 360),
          hPt: Number(e.h_pt ?? 160),
          chartKind: String(e.chart_kind || "bar"),
          title: String(e.title || "Chart"),
          categories: Array.isArray(e.categories) ? e.categories.map(String) : [],
          series: Array.isArray(e.series)
            ? e.series.map((s) => {
                const so = (s && typeof s === "object" ? s : {}) as Record<string, unknown>;
                return {
                  name: String(so.name || ""),
                  values: Array.isArray(so.values) ? so.values.map(Number) : [],
                };
              })
            : [],
        };
      }
      return {
        kind: "text",
        text: String(e.text || ""),
        xPt: Number(e.x_pt ?? 54),
        yPt: Number(e.y_pt ?? 80),
        fontSizePt: Number(e.font_size_pt ?? 11),
        bold: Boolean(e.bold),
        italic: Boolean(e.italic),
        color: typeof e.color === "string" ? e.color : undefined,
        maxWidthPt: typeof e.max_width_pt === "number" ? e.max_width_pt : undefined,
      };
    });

    const rawAnn = Array.isArray(p.annotations) ? p.annotations : [];
    const annotations: PdfAnnotationView[] = rawAnn.map((aRaw) => {
      const a = (aRaw && typeof aRaw === "object" ? aRaw : {}) as Record<string, unknown>;
      return {
        xPt: Number(a.x_pt ?? 0),
        yPt: Number(a.y_pt ?? 0),
        text: String(a.text || ""),
        author: String(a.author || ""),
      };
    });

    return {
      widthPt: Number(p.width_pt ?? 595.28),
      heightPt: Number(p.height_pt ?? 841.89),
      rotationDeg: Number(p.rotation_deg ?? 0),
      elements,
      header: typeof p.header === "string" ? p.header : undefined,
      footer: typeof p.footer === "string" ? p.footer : undefined,
      watermark: typeof p.watermark === "string" ? p.watermark : undefined,
      annotations,
    };
  });

  const rawBookmarks = Array.isArray(obj.bookmarks) ? obj.bookmarks : [];
  const bookmarks: PdfBookmarkView[] = rawBookmarks.map((bRaw) => {
    const b = (bRaw && typeof bRaw === "object" ? bRaw : {}) as Record<string, unknown>;
    return {
      title: String(b.title || ""),
      pageIndex: Number(b.page_index ?? 0),
      level: Number(b.level ?? 1),
    };
  });

  return {
    title: String(obj.title || fallbackTitle),
    author: String(obj.author || ""),
    subject: String(obj.subject || ""),
    pages:
      pages.length > 0
        ? pages
        : [
            {
              widthPt: 595.28,
              heightPt: 841.89,
              rotationDeg: 0,
              elements: [],
              annotations: [],
            },
          ],
    bookmarks,
  };
}

export function parsePdfFromText(content: string, fallbackTitle = "Document.pdf"): PdfDocumentView {
  const trimmed = (content || "").trim();
  const lines = trimmed
    ? trimmed.split(/\r?\n/).filter((l) => l.trim().length > 0)
    : [];
  const elements: PdfElementView[] = lines.map((line, i) => ({
    kind: i === 0 ? "heading" : "text",
    level: 1,
    text: line,
    xPt: 54,
    yPt: 56 + i * 20,
    fontSizePt: 11,
  }));
  return {
    title: fallbackTitle,
    author: "",
    subject: "",
    pages: [
      {
        widthPt: 595.28,
        heightPt: 841.89,
        rotationDeg: 0,
        elements,
        annotations: [],
      },
    ],
    bookmarks: [],
  };
}
