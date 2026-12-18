export interface WordRunView {
  text: string;
  bold?: boolean;
  italic?: boolean;
  underline?: boolean;
  strike?: boolean;
  color?: string;
  highlight?: string;
  hyperlink?: string;
  revisionKind?: "insert" | "delete";
}

export interface WordTableCellView {
  text: string;
  span?: number;
  vMerge?: "restart" | "continue";
  shading?: string;
}

export type WordBlockView =
  | {
      kind: "heading";
      level: number;
      text: string;
      runs?: WordRunView[];
    }
  | {
      kind: "paragraph";
      text: string;
      align?: "left" | "center" | "right" | "justify";
      listKind?: "bullet" | "numbered";
      listLevel?: number;
      shading?: string;
      borderBottom?: boolean;
      indentLeftPt?: number;
      indentFirstPt?: number;
      spaceBeforePt?: number;
      spaceAfterPt?: number;
      lineSpacing?: number;
      runs?: WordRunView[];
    }
  | {
      kind: "table";
      rows: string[][];
      cellGrid?: WordTableCellView[][];
      hasHeader?: boolean;
    }
  | {
      kind: "page_break";
    }
  | {
      kind: "toc";
      title: string;
    }
  | {
      kind: "image";
      mediaId: string;
      widthPt: number;
      heightPt: number;
      alt: string;
    };

export interface WordCommentView {
  id: number;
  author: string;
  text: string;
}

export interface WordDocumentView {
  title: string;
  blocks: WordBlockView[];
  headerText?: string;
  footerText?: string;
  pageNumbers?: boolean;
  watermark?: string;
  mediaBase64?: Record<string, string>;
  comments: WordCommentView[];
  footnotes: { id: number; text: string }[];
  wordCount: number;
  charCount: number;
}

export function computeWordStats(blocks: WordBlockView[]): {
  wordCount: number;
  charCount: number;
} {
  let text = "";
  for (const b of blocks) {
    if (b.kind === "heading" || b.kind === "paragraph") {
      text += " " + b.text;
    } else if (b.kind === "table") {
      for (const r of b.rows) {
        text += " " + r.join(" ");
      }
    }
  }
  const trimmed = text.trim();
  const wordCount = trimmed ? trimmed.split(/\s+/).length : 0;
  const charCount = trimmed.replace(/\s+/g, "").length;
  return { wordCount, charCount };
}

export function parseWordMapJson(data: unknown, fallbackTitle = "Document"): WordDocumentView {
  if (!data || typeof data !== "object") {
    return {
      title: fallbackTitle,
      blocks: [],
      comments: [],
      footnotes: [],
      wordCount: 0,
      charCount: 0,
    };
  }
  const obj = data as Record<string, unknown>;
  const blocks: WordBlockView[] = [];

  if (Array.isArray(obj.blocks)) {
    for (const raw of obj.blocks) {
      if (!raw || typeof raw !== "object") continue;
      const b = raw as Record<string, unknown>;
      if (b.kind === "para") {
        const props = (b.props as Record<string, unknown>) || {};
        const styleId = typeof props.style_id === "string" ? props.style_id : "";
        const runsRaw = Array.isArray(b.runs) ? (b.runs as Record<string, unknown>[]) : [];
        const runs: WordRunView[] = runsRaw.map((r) => {
          const rp = (r.props as Record<string, unknown>) || {};
          const rev = (r.revision as Record<string, unknown>) || undefined;
          const revKind =
            rev?.kind === "insert" || rev?.kind === "delete" ? rev.kind : undefined;
          return {
            text: String(r.text || ""),
            bold: Boolean(rp.bold),
            italic: Boolean(rp.italic),
            underline: Boolean(rp.underline),
            strike: Boolean(rp.strike),
            color: typeof rp.color === "string" ? rp.color : undefined,
            highlight: typeof rp.highlight === "string" ? rp.highlight : undefined,
            hyperlink: typeof r.hyperlink === "string" ? r.hyperlink : undefined,
            revisionKind: revKind,
          };
        });
        const text = runs.map((r) => r.text).join("");
        if (styleId === "Title" || styleId.startsWith("Heading")) {
          const lvl =
            styleId === "Title" ? 1 : Number(styleId.replace("Heading", "")) || 1;
          blocks.push({ kind: "heading", level: lvl, text, runs });
        } else {
          blocks.push({
            kind: "paragraph",
            text,
            align:
              props.align === "center" ||
              props.align === "right" ||
              props.align === "justify"
                ? props.align
                : "left",
            listKind:
              props.list_kind === "bullet" || props.list_kind === "numbered"
                ? props.list_kind
                : undefined,
            listLevel: typeof props.list_level === "number" ? props.list_level : 0,
            shading: typeof props.shading === "string" ? props.shading : undefined,
            borderBottom: Boolean(props.border_bottom),
            indentLeftPt: typeof props.indent_left_pt === "number" ? props.indent_left_pt : undefined,
            indentFirstPt: typeof props.indent_first_pt === "number" ? props.indent_first_pt : undefined,
            spaceBeforePt: typeof props.space_before_pt === "number" ? props.space_before_pt : undefined,
            spaceAfterPt: typeof props.space_after_pt === "number" ? props.space_after_pt : undefined,
            lineSpacing: typeof props.line_spacing === "number" ? props.line_spacing : undefined,
            runs,
          });
        }
      } else if (b.kind === "table" && Array.isArray(b.rows)) {
        const rows: string[][] = [];
        const cellGrid: WordTableCellView[][] = [];
        let hasHeader = false;
        b.rows.forEach((r, ri) => {
          if (!r || typeof r !== "object") return;
          const rowObj = r as Record<string, unknown>;
          if (ri === 0 && rowObj.is_header) hasHeader = true;
          const cells = Array.isArray(rowObj.cells) ? rowObj.cells : [];
          const rowTexts: string[] = [];
          const rowCells: WordTableCellView[] = [];
          cells.forEach((c) => {
            if (!c || typeof c !== "object") {
              rowTexts.push("");
              rowCells.push({ text: "" });
              return;
            }
            const cObj = c as Record<string, unknown>;
            const cBlocks = Array.isArray(cObj.blocks) ? cObj.blocks : [];
            const txt = cBlocks
              .map((cb) => {
                const cbObj = cb as Record<string, unknown>;
                const cRuns = Array.isArray(cbObj.runs) ? cbObj.runs : [];
                return cRuns.map((cr) => String((cr as Record<string, unknown>).text || "")).join("");
              })
              .join("\n");
            rowTexts.push(txt);
            rowCells.push({
              text: txt,
              span: typeof cObj.span === "number" && cObj.span > 1 ? cObj.span : undefined,
              vMerge:
                cObj.v_merge === "restart" || cObj.v_merge === "continue"
                  ? cObj.v_merge
                  : undefined,
              shading: typeof cObj.shading === "string" ? cObj.shading : undefined,
            });
          });
          rows.push(rowTexts);
          cellGrid.push(rowCells);
        });
        blocks.push({ kind: "table", rows, cellGrid, hasHeader });
      } else if (b.kind === "page_break") {
        blocks.push({ kind: "page_break" });
      } else if (b.kind === "toc") {
        blocks.push({
          kind: "toc",
          title: typeof b.title === "string" ? b.title : "Table of Contents",
        });
      } else if (b.kind === "image") {
        blocks.push({
          kind: "image",
          mediaId: typeof b.media_id === "string" ? b.media_id : "",
          widthPt: typeof b.width_pt === "number" ? b.width_pt : 72,
          heightPt: typeof b.height_pt === "number" ? b.height_pt : 72,
          alt: typeof b.alt === "string" ? b.alt : "",
        });
      }
    }
    const stats = computeWordStats(blocks);
    const section = (obj.section as Record<string, unknown>) || {};
    const mediaRaw = (obj.media_base64 as Record<string, unknown>) || {};
    const mediaBase64: Record<string, string> = {};
    for (const [k, v] of Object.entries(mediaRaw)) {
      if (typeof v === "string") mediaBase64[k] = v;
    }
    return {
      title: typeof obj.title === "string" ? obj.title : fallbackTitle,
      blocks,
      headerText: typeof section.header_text === "string" ? section.header_text : undefined,
      footerText: typeof section.footer_text === "string" ? section.footer_text : undefined,
      pageNumbers: Boolean(section.page_numbers),
      watermark: typeof section.watermark === "string" ? section.watermark : undefined,
      mediaBase64: Object.keys(mediaBase64).length > 0 ? mediaBase64 : undefined,
      comments: Array.isArray(obj.comments)
        ? obj.comments.map((c, idx) => {
            const cm = c as Record<string, unknown>;
            return {
              id: Number(cm.id ?? idx + 1),
              author: String(cm.author || "Author"),
              text: String(cm.text || ""),
            };
          })
        : [],
      footnotes: Array.isArray(obj.footnotes)
        ? obj.footnotes.map((f, idx) => {
            const fn = f as Record<string, unknown>;
            return {
              id: Number(fn.id ?? idx + 1),
              text: String(fn.text || ""),
            };
          })
        : [],
      ...stats,
    };
  }

  const paragraphs = Array.isArray(obj.paragraphs) ? obj.paragraphs : [];
  const tables = Array.isArray(obj.tables) ? obj.tables : [];
  for (const p of paragraphs) {
    if (p && typeof p === "object") {
      const txt = String((p as Record<string, unknown>).text || "");
      if (txt.trim()) {
        blocks.push({ kind: "paragraph", text: txt });
      }
    }
  }
  for (const t of tables) {
    if (t && typeof t === "object" && Array.isArray((t as Record<string, unknown>).rows)) {
      const rows = ((t as Record<string, unknown>).rows as unknown[][]).map((r) =>
        Array.isArray(r) ? r.map((c) => String(c ?? "")) : []
      );
      blocks.push({ kind: "table", rows, hasHeader: true });
    }
  }
  const stats = computeWordStats(blocks);
  return {
    title: fallbackTitle,
    blocks,
    comments: [],
    footnotes: [],
    ...stats,
  };
}

export function parseWordFromText(content: string, title = "Document"): WordDocumentView {
  const trimmed = content.trim();
  if (trimmed.startsWith("{")) {
    try {
      const parsed = JSON.parse(trimmed);
      return parseWordMapJson(parsed, title);
    } catch {
      void 0;
    }
  }
  const lines = content.split(/\r?\n/);
  const blocks: WordBlockView[] = [];
  let i = 0;
  while (i < lines.length) {
    const line = lines[i].trim();
    if (!line) {
      i += 1;
      continue;
    }
    if (line === "---" || line === "***") {
      blocks.push({ kind: "page_break" });
      i += 1;
      continue;
    }
    const headingMatch = /^(#{1,6})\s+(.+)$/.exec(line);
    if (headingMatch) {
      blocks.push({
        kind: "heading",
        level: headingMatch[1].length,
        text: headingMatch[2],
      });
      i += 1;
      continue;
    }
    if (line.startsWith("|") && line.endsWith("|") && i + 1 < lines.length) {
      const next = lines[i + 1].trim();
      if (/^\|[\s\-:]+(\|[\s\-:]+)+\|$/.test(next)) {
        const rows: string[][] = [];
        const parseRow = (l: string) =>
          l
            .slice(1, -1)
            .split("|")
            .map((c) => c.trim());
        rows.push(parseRow(line));
        i += 2;
        while (i < lines.length && lines[i].trim().startsWith("|") && lines[i].trim().endsWith("|")) {
          rows.push(parseRow(lines[i].trim()));
          i += 1;
        }
        blocks.push({ kind: "table", rows, hasHeader: true });
        continue;
      }
    }
    const bulletMatch = /^[-*]\s+(.+)$/.exec(line);
    if (bulletMatch) {
      blocks.push({
        kind: "paragraph",
        text: bulletMatch[1],
        listKind: "bullet",
        listLevel: 0,
      });
      i += 1;
      continue;
    }
    const numMatch = /^\d+\.\s+(.+)$/.exec(line);
    if (numMatch) {
      blocks.push({
        kind: "paragraph",
        text: numMatch[1],
        listKind: "numbered",
        listLevel: 0,
      });
      i += 1;
      continue;
    }
    blocks.push({ kind: "paragraph", text: line });
    i += 1;
  }
  const stats = computeWordStats(blocks);
  return {
    title,
    blocks,
    comments: [],
    footnotes: [],
    ...stats,
  };
}
