import { GridModel, GridSheet } from "./gridModel";

export function buildEmptyGrid(sheetName = "Sheet1", rowCount = 20, colCount = 8): GridModel {
  const rows: string[][] = [];
  for (let r = 0; r < rowCount; r++) {
    rows.push(Array.from({ length: colCount }, () => ""));
  }
  return {
    sheets: [{ name: sheetName, rows }],
    activeSheet: 0,
    sourceFormat: "xlsx",
  };
}

export function buildGridFromRows(
  rows: string[][],
  sheetName = "Sheet1",
  sourceFormat: GridModel["sourceFormat"] = "xlsx"
): GridModel {
  const maxCols = rows.reduce((m, r) => Math.max(m, r.length), 1);
  const normalized =
    rows.length > 0
      ? rows.map((r) => {
          const out = [...r];
          while (out.length < maxCols) out.push("");
          return out;
        })
      : [[""]];
  return {
    sheets: [{ name: sheetName, rows: normalized }],
    activeSheet: 0,
    sourceFormat,
  };
}

export function updateGridCell(
  model: GridModel,
  sheetIndex: number,
  rowIndex: number,
  colIndex: number,
  value: string
): GridModel {
  const sheets = model.sheets.map((sheet, idx) => {
    if (idx !== sheetIndex) return sheet;
    const rows = sheet.rows.map((r) => [...r]);
    while (rows.length <= rowIndex) {
      const cols = rows[0]?.length || colIndex + 1;
      rows.push(Array.from({ length: cols }, () => ""));
    }
    const targetColCount = Math.max(rows[rowIndex].length, colIndex + 1);
    for (const r of rows) {
      while (r.length < targetColCount) r.push("");
    }
    rows[rowIndex][colIndex] = value;
    return { ...sheet, rows };
  });
  return { ...model, sheets };
}

export function computeGridDimensions(sheet: GridSheet): { rowCount: number; colCount: number } {
  const rowCount = Math.max(sheet.rows.length, 1);
  const colCount = sheet.rows.reduce((m, r) => Math.max(m, r.length), 1);
  return { rowCount, colCount };
}
