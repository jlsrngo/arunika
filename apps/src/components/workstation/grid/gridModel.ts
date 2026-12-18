import * as XLSX from "xlsx";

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

function workbookToModel(wb: XLSX.WorkBook, sourceFormat: GridSourceFormat): GridModel {
  const sheets: GridSheet[] = wb.SheetNames.map((name) => {
    const ws = wb.Sheets[name];
    const aoa = XLSX.utils.sheet_to_json<unknown[]>(ws, { header: 1, raw: false, defval: "" });
    return createSheet(name, aoa.length > 0 ? normalizeRows(aoa) : [[""]]);
  });
  return {
    sheets: sheets.length > 0 ? sheets : [createSheet("Sheet1", [[""]])],
    activeSheet: 0,
    sourceFormat,
    config: { ...DEFAULT_GRID_CONFIG },
  };
}

export function parseGridFromBytes(bytes: Uint8Array, fileName = ""): GridModel {
  const lower = fileName.toLowerCase();
  const fmt: GridSourceFormat = lower.endsWith(".csv")
    ? "csv"
    : lower.endsWith(".tsv")
    ? "tsv"
    : "xlsx";
  const wb = XLSX.read(bytes, { type: "array" });
  return workbookToModel(wb, fmt);
}

export function parseGridFromText(text: string, fileName = ""): GridModel {
  const trimmed = text.trim();
  const lower = fileName.toLowerCase();

  if (trimmed.startsWith("UEsDB") || trimmed.includes(";base64,")) {
    const rawB64 = trimmed.includes(";base64,") ? trimmed.split(";base64,")[1] : trimmed;
    const binaryStr = atob(rawB64.trim());
    const bytes = new Uint8Array(binaryStr.length);
    for (let i = 0; i < binaryStr.length; i++) {
      bytes[i] = binaryStr.charCodeAt(i);
    }
    return parseGridFromBytes(bytes, fileName);
  }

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

  const wb = XLSX.read(trimmed, { type: "string" });
  return workbookToModel(wb, lower.endsWith(".csv") ? "csv" : "xlsx");
}

export function serializeGridToXlsxBase64(model: GridModel): string {
  const wb = XLSX.utils.book_new();
  for (const sheet of model.sheets) {
    const ws = XLSX.utils.aoa_to_sheet(sheet.rows);
    XLSX.utils.book_append_sheet(wb, ws, sheet.name || "Sheet1");
  }
  return XLSX.write(wb, { type: "base64", bookType: "xlsx" }) as string;
}

export function serializeGridToText(model: GridModel): string {
  const sheet = model.sheets[model.activeSheet] || model.sheets[0];
  if (!sheet) return "";
  if (model.sourceFormat === "tsv") {
    return sheet.rows.map((r) => r.join("\t")).join("\n");
  }
  const ws = XLSX.utils.aoa_to_sheet(sheet.rows);
  return XLSX.utils.sheet_to_csv(ws);
}
