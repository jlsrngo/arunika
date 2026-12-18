import * as XLSX from "xlsx";

export type GridSourceFormat = "xlsx" | "csv" | "tsv" | "pipe";

export interface GridSheet {
  name: string;
  rows: string[][];
}

export interface GridModel {
  sheets: GridSheet[];
  activeSheet: number;
  sourceFormat: GridSourceFormat;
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

function workbookToModel(wb: XLSX.WorkBook, sourceFormat: GridSourceFormat): GridModel {
  const sheets: GridSheet[] = wb.SheetNames.map((name) => {
    const ws = wb.Sheets[name];
    const aoa = XLSX.utils.sheet_to_json<unknown[]>(ws, { header: 1, raw: false, defval: "" });
    return {
      name,
      rows: aoa.length > 0 ? normalizeRows(aoa) : [[""]],
    };
  });
  return {
    sheets: sheets.length > 0 ? sheets : [{ name: "Sheet1", rows: [[""]] }],
    activeSheet: 0,
    sourceFormat,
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
        sheets: [{ name: "Sheet1", rows: normalizeRows(aoa) }],
        activeSheet: 0,
        sourceFormat: "pipe",
      };
    }
  }

  if (lower.endsWith(".tsv") || (!lower.endsWith(".csv") && trimmed.includes("\t"))) {
    const rows = trimmed
      .split(/\r?\n/)
      .map((line) => line.split("\t"));
    return {
      sheets: [{ name: "Sheet1", rows: rows.length > 0 ? normalizeRows(rows) : [[""]] }],
      activeSheet: 0,
      sourceFormat: "tsv",
    };
  }

  if (!trimmed) {
    return {
      sheets: [{ name: "Sheet1", rows: [[""]] }],
      activeSheet: 0,
      sourceFormat: lower.endsWith(".csv") ? "csv" : "xlsx",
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
  const out = XLSX.write(wb, { type: "base64", bookType: "xlsx" }) as string;
  return out;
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
