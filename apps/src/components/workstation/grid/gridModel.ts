export type GridSourceFormat = "xlsx" | "csv" | "tsv" | "pipe";
export type GridCellType = "empty" | "number" | "boolean" | "text";

export interface CellAddress {
  row: number;
  col: number;
}

export interface GridRange {
  start: CellAddress;
  end: CellAddress;
}

export interface GridCellStyle {
  fillHex?: string;
  fontColorHex?: string;
  bold?: boolean;
  italic?: boolean;
  align?: "left" | "center" | "right";
  numFmt?: string;
}

export interface GridConfig {
  defaultRowHeight: number;
  defaultColWidth: number;
  minRowHeight: number;
  minColWidth: number;
}

export const DEFAULT_GRID_CONFIG: GridConfig = {
  defaultRowHeight: 28,
  defaultColWidth: 112,
  minRowHeight: 20,
  minColWidth: 48,
};

export interface GridSheet {
  name: string;
  rows: string[][];
  rowHeights: number[];
  colWidths: number[];
  styles?: Record<string, GridCellStyle>;
  formulas?: Record<string, string>;
  merges?: GridRange[];
  freezePanes?: CellAddress | null;
}

export interface GridModel {
  sheets: GridSheet[];
  activeSheet: number;
  sourceFormat: GridSourceFormat;
  config: GridConfig;
}

export function columnLabel(index: number): string {
  let n = index + 1;
  let label = "";
  while (n > 0) {
    const rem = (n - 1) % 26;
    label = String.fromCharCode(65 + rem) + label;
    n = Math.floor((n - 1) / 26);
  }
  return label;
}

export function formatCellAddress(addr: CellAddress): string {
  return `${columnLabel(Math.max(0, addr.col))}${Math.max(0, addr.row) + 1}`;
}

export function parseCellAddress(ref: string): CellAddress | null {
  const m = /^([A-Za-z]+)(\d+)$/.exec(ref.trim());
  if (!m) return null;
  const letters = m[1].toUpperCase();
  const rowNum = Number.parseInt(m[2], 10);
  if (!Number.isFinite(rowNum) || rowNum < 1) return null;
  let col = 0;
  for (let i = 0; i < letters.length; i++) {
    col = col * 26 + (letters.charCodeAt(i) - 64);
  }
  return { row: rowNum - 1, col: col - 1 };
}

export function normalizeRange(range: GridRange): GridRange {
  return {
    start: {
      row: Math.min(range.start.row, range.end.row),
      col: Math.min(range.start.col, range.end.col),
    },
    end: {
      row: Math.max(range.start.row, range.end.row),
      col: Math.max(range.start.col, range.end.col),
    },
  };
}

export function rangeContainsCell(range: GridRange, addr: CellAddress): boolean {
  const norm = normalizeRange(range);
  return (
    addr.row >= norm.start.row &&
    addr.row <= norm.end.row &&
    addr.col >= norm.start.col &&
    addr.col <= norm.end.col
  );
}

export function inferCellType(value: string): GridCellType {
  const trimmed = value.trim();
  if (trimmed === "") return "empty";
  if (trimmed === "true" || trimmed === "false" || trimmed === "TRUE" || trimmed === "FALSE") {
    return "boolean";
  }
  if (!Number.isNaN(Number(trimmed))) return "number";
  return "text";
}

function normalizeRows(raw: unknown[][]): string[][] {
  const maxCols = raw.reduce((m, r) => Math.max(m, Array.isArray(r) ? r.length : 0), 0);
  const cols = Math.max(maxCols, 1);
  return raw.map((r) => {
    const row = Array.isArray(r) ? r : [];
    const out: string[] = [];
    for (let c = 0; c < cols; c++) {
      const cell = row[c];
      out.push(cell === undefined || cell === null ? "" : String(cell));
    }
    return out;
  });
}

export function createSheet(
  name: string,
  rows: string[][],
  config: GridConfig = DEFAULT_GRID_CONFIG
): GridSheet {
  const normalized = rows.length > 0 ? normalizeRows(rows) : [[""]];
  const colCount = normalized[0]?.length || 1;
  return {
    name,
    rows: normalized,
    rowHeights: Array.from({ length: normalized.length }, () => config.defaultRowHeight),
    colWidths: Array.from({ length: colCount }, () => config.defaultColWidth),
  };
}

function parseCsvRows(text: string): string[][] {
  const rows: string[][] = [];
  let row: string[] = [];
  let cell = "";
  let inQuotes = false;

  for (let i = 0; i < text.length; i++) {
    const ch = text[i];
    if (inQuotes) {
      if (ch === '"' && text[i + 1] === '"') {
        cell += '"';
        i++;
      } else if (ch === '"') {
        inQuotes = false;
      } else {
        cell += ch;
      }
    } else if (ch === '"') {
      inQuotes = true;
    } else if (ch === ",") {
      row.push(cell);
      cell = "";
    } else if (ch === "\r" || ch === "\n") {
      if (ch === "\r" && text[i + 1] === "\n") {
        i++;
      }
      row.push(cell);
      rows.push(row);
      row = [];
      cell = "";
    } else {
      cell += ch;
    }
  }
  if (cell.length > 0 || row.length > 0) {
    row.push(cell);
    rows.push(row);
  }
  return rows.length > 0 ? normalizeRows(rows) : [[""]];
}

function serializeCsvRows(rows: string[][]): string {
  return rows
    .map((r) =>
      r
        .map((cell) => {
          const val = cell ?? "";
          if (val.includes(",") || val.includes('"') || val.includes("\n") || val.includes("\r")) {
            return `"${val.replace(/"/g, '""')}"`;
          }
          return val;
        })
        .join(",")
    )
    .join("\n");
}

function parseStylesRecord(raw: unknown): Record<string, GridCellStyle> | undefined {
  if (!raw || typeof raw !== "object") return undefined;
  const out: Record<string, GridCellStyle> = {};
  for (const [k, v] of Object.entries(raw as Record<string, unknown>)) {
    if (!v || typeof v !== "object") continue;
    const obj = v as Record<string, unknown>;
    const style: GridCellStyle = {};
    if (typeof obj.fillHex === "string" && obj.fillHex) style.fillHex = obj.fillHex;
    if (typeof obj.fontColorHex === "string" && obj.fontColorHex) style.fontColorHex = obj.fontColorHex;
    if (typeof obj.bold === "boolean" && obj.bold) style.bold = true;
    if (typeof obj.italic === "boolean" && obj.italic) style.italic = true;
    if (obj.align === "left" || obj.align === "center" || obj.align === "right") style.align = obj.align;
    if (typeof obj.numFmt === "string" && obj.numFmt) style.numFmt = obj.numFmt;
    out[k] = style;
  }
  return Object.keys(out).length > 0 ? out : undefined;
}

export function parseGridMapJson(data: unknown, fileName = ""): GridModel {
  const lower = fileName.toLowerCase();
  const sourceFormat: GridSourceFormat = lower.endsWith(".csv")
    ? "csv"
    : lower.endsWith(".tsv")
    ? "tsv"
    : "xlsx";
  const obj = (data && typeof data === "object" ? data : {}) as Record<string, unknown>;

  if (Array.isArray(obj.richSheets) && obj.richSheets.length > 0) {
    const sheets: GridSheet[] = obj.richSheets.map((item, idx) => {
      const s = (item && typeof item === "object" ? item : {}) as Record<string, unknown>;
      const rawRows = Array.isArray(s.rows) ? (s.rows as unknown[][]) : [[""]];
      const base = createSheet(
        typeof s.name === "string" && s.name ? s.name : `Sheet${idx + 1}`,
        normalizeRows(rawRows)
      );
      const rowCount = base.rows.length;
      const colCount = base.rows[0]?.length || 1;
      const rowHeights = Array.isArray(s.rowHeights)
        ? Array.from({ length: rowCount }, (_, r) => {
            const h = Number((s.rowHeights as unknown[])[r]);
            return Number.isFinite(h) && h > 0 ? h : DEFAULT_GRID_CONFIG.defaultRowHeight;
          })
        : base.rowHeights;
      const colWidths = Array.isArray(s.colWidths)
        ? Array.from({ length: colCount }, (_, c) => {
            const w = Number((s.colWidths as unknown[])[c]);
            return Number.isFinite(w) && w > 0 ? w : DEFAULT_GRID_CONFIG.defaultColWidth;
          })
        : base.colWidths;
      const merges: GridRange[] | undefined = Array.isArray(s.merges)
        ? (s.merges as Array<{ start?: { row?: number; col?: number }; end?: { row?: number; col?: number } }>)
            .filter((m) => m?.start && m?.end)
            .map((m) =>
              normalizeRange({
                start: { row: Number(m.start?.row) || 0, col: Number(m.start?.col) || 0 },
                end: { row: Number(m.end?.row) || 0, col: Number(m.end?.col) || 0 },
              })
            )
        : undefined;
      const rawFreeze = s.freezePanes as { row?: number; col?: number } | null | undefined;
      const freezePanes =
        rawFreeze && typeof rawFreeze === "object"
          ? { row: Number(rawFreeze.row) || 0, col: Number(rawFreeze.col) || 0 }
          : null;
      const formulas =
        s.formulas && typeof s.formulas === "object"
          ? Object.fromEntries(
              Object.entries(s.formulas as Record<string, unknown>).map(([k, v]) => [k, String(v ?? "")])
            )
          : undefined;
      return {
        ...base,
        rowHeights,
        colWidths,
        styles: parseStylesRecord(s.styles),
        formulas: formulas && Object.keys(formulas).length > 0 ? formulas : undefined,
        merges: merges && merges.length > 0 ? merges : undefined,
        freezePanes,
      };
    });

    return {
      sheets,
      activeSheet: 0,
      sourceFormat,
      config: { ...DEFAULT_GRID_CONFIG },
    };
  }

  if (obj.sheets && typeof obj.sheets === "object" && !Array.isArray(obj.sheets)) {
    const entries = Object.entries(obj.sheets as Record<string, unknown>);
    const sheets = entries.map(([name, rows]) =>
      createSheet(name, Array.isArray(rows) ? normalizeRows(rows as unknown[][]) : [[""]])
    );
    if (sheets.length > 0) {
      return {
        sheets,
        activeSheet: 0,
        sourceFormat,
        config: { ...DEFAULT_GRID_CONFIG },
      };
    }
  }

  if (Array.isArray(obj.rows)) {
    const name = typeof obj.sheetName === "string" && obj.sheetName ? obj.sheetName : "Sheet1";
    return {
      sheets: [createSheet(name, normalizeRows(obj.rows as unknown[][]))],
      activeSheet: 0,
      sourceFormat,
      config: { ...DEFAULT_GRID_CONFIG },
    };
  }

  return {
    sheets: [createSheet("Sheet1", [[""]])],
    activeSheet: 0,
    sourceFormat,
    config: { ...DEFAULT_GRID_CONFIG },
  };
}

export function parseGridFromText(text: string, fileName = ""): GridModel {
  const trimmed = text.trim();
  const lower = fileName.toLowerCase();

  if (trimmed.includes("|")) {
    const normalized = trimmed.replace(/\|\|/g, "|\n|");
    const lines = normalized
      .split(/\r?\n/)
      .map((l) => l.trim())
      .filter(Boolean);
    const tableLines = lines.filter((l) => l.startsWith("|") && l.endsWith("|"));
    const dataLines = tableLines.filter((l) => !/^\|[\s\-:]+(\|[\s\-:]+)+\|$/.test(l));
    if (dataLines.length > 0) {
      const aoa = dataLines.map((l) =>
        l
          .slice(1, -1)
          .split("|")
          .map((c) => c.trim())
      );
      return {
        sheets: [createSheet("Sheet1", normalizeRows(aoa))],
        activeSheet: 0,
        sourceFormat: "pipe",
        config: { ...DEFAULT_GRID_CONFIG },
      };
    }
  }

  if (lower.endsWith(".tsv") || (!lower.endsWith(".csv") && trimmed.includes("\t"))) {
    const rows = trimmed.split(/\r?\n/).map((line) => line.split("\t"));
    return {
      sheets: [createSheet("Sheet1", rows.length > 0 ? normalizeRows(rows) : [[""]])],
      activeSheet: 0,
      sourceFormat: "tsv",
      config: { ...DEFAULT_GRID_CONFIG },
    };
  }

  if (!trimmed) {
    return {
      sheets: [createSheet("Sheet1", [[""]])],
      activeSheet: 0,
      sourceFormat: lower.endsWith(".csv") ? "csv" : "xlsx",
      config: { ...DEFAULT_GRID_CONFIG },
    };
  }

  return {
    sheets: [createSheet("Sheet1", parseCsvRows(trimmed))],
    activeSheet: 0,
    sourceFormat: lower.endsWith(".csv") ? "csv" : "xlsx",
    config: { ...DEFAULT_GRID_CONFIG },
  };
}

export function serializeGridToText(model: GridModel): string {
  const sheet = model.sheets[model.activeSheet] || model.sheets[0];
  if (!sheet) return "";
  if (model.sourceFormat === "tsv") {
    return sheet.rows.map((r) => r.join("\t")).join("\n");
  }
  return serializeCsvRows(sheet.rows);
}
