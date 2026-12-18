import {
  CellAddress,
  DEFAULT_GRID_CONFIG,
  GridConfig,
  GridModel,
  GridRange,
  GridSheet,
  createSheet,
  normalizeRange,
} from "./gridModel";

export function buildEmptyGrid(
  sheetName = "Sheet1",
  rowCount = 20,
  colCount = 8,
  config: Partial<GridConfig> = {}
): GridModel {
  const mergedConfig: GridConfig = { ...DEFAULT_GRID_CONFIG, ...config };
  const safeRows = Math.max(1, rowCount);
  const safeCols = Math.max(1, colCount);
  const rows: string[][] = [];
  for (let r = 0; r < safeRows; r++) {
    rows.push(Array.from({ length: safeCols }, () => ""));
  }
  return {
    sheets: [createSheet(sheetName, rows, mergedConfig)],
    activeSheet: 0,
    sourceFormat: "xlsx",
    config: mergedConfig,
  };
}

export function buildGridFromRows(
  rows: string[][],
  sheetName = "Sheet1",
  sourceFormat: GridModel["sourceFormat"] = "xlsx",
  config: Partial<GridConfig> = {}
): GridModel {
  const mergedConfig: GridConfig = { ...DEFAULT_GRID_CONFIG, ...config };
  return {
    sheets: [createSheet(sheetName, rows, mergedConfig)],
    activeSheet: 0,
    sourceFormat,
    config: mergedConfig,
  };
}

export function configureGrid(model: GridModel, patch: Partial<GridConfig>): GridModel {
  const nextConfig: GridConfig = { ...model.config, ...patch };
  return { ...model, config: nextConfig };
}

function updateActiveOrTargetSheet(
  model: GridModel,
  sheetIndex: number,
  updater: (sheet: GridSheet) => GridSheet
): GridModel {
  if (sheetIndex < 0 || sheetIndex >= model.sheets.length) return model;
  return {
    ...model,
    sheets: model.sheets.map((s, idx) => (idx === sheetIndex ? updater(s) : s)),
  };
}

export function getCellValue(
  model: GridModel,
  sheetIndex: number,
  addr: CellAddress
): string {
  const sheet = model.sheets[sheetIndex];
  if (!sheet || addr.row < 0 || addr.col < 0) return "";
  return sheet.rows[addr.row]?.[addr.col] ?? "";
}

export function updateGridCell(
  model: GridModel,
  sheetIndex: number,
  rowIndex: number,
  colIndex: number,
  value: string
): GridModel {
  if (rowIndex < 0 || colIndex < 0) return model;
  return updateActiveOrTargetSheet(model, sheetIndex, (sheet) => {
    const rows = sheet.rows.map((r) => [...r]);
    const rowHeights = [...sheet.rowHeights];
    const colWidths = [...sheet.colWidths];
    const baseCols = Math.max(rows[0]?.length || 1, colIndex + 1);

    while (rows.length <= rowIndex) {
      rows.push(Array.from({ length: baseCols }, () => ""));
      rowHeights.push(model.config.defaultRowHeight);
    }
    for (const r of rows) {
      while (r.length < baseCols) r.push("");
    }
    while (colWidths.length < baseCols) {
      colWidths.push(model.config.defaultColWidth);
    }
    rows[rowIndex][colIndex] = value;
    return { ...sheet, rows, rowHeights, colWidths };
  });
}

export function getRange(
  model: GridModel,
  sheetIndex: number,
  range: GridRange
): string[][] {
  const sheet = model.sheets[sheetIndex];
  if (!sheet) return [];
  const norm = normalizeRange(range);
  const out: string[][] = [];
  for (let r = Math.max(0, norm.start.row); r <= norm.end.row; r++) {
    const row: string[] = [];
    for (let c = Math.max(0, norm.start.col); c <= norm.end.col; c++) {
      row.push(sheet.rows[r]?.[c] ?? "");
    }
    out.push(row);
  }
  return out;
}

export function setRange(
  model: GridModel,
  sheetIndex: number,
  start: CellAddress,
  values: string[][]
): GridModel {
  let next = model;
  for (let r = 0; r < values.length; r++) {
    const row = values[r] || [];
    for (let c = 0; c < row.length; c++) {
      next = updateGridCell(next, sheetIndex, start.row + r, start.col + c, row[c] ?? "");
    }
  }
  return next;
}

export function addRow(
  model: GridModel,
  sheetIndex: number,
  atIndex?: number
): GridModel {
  return updateActiveOrTargetSheet(model, sheetIndex, (sheet) => {
    const colCount = Math.max(sheet.rows[0]?.length || 1, 1);
    const insertAt =
      atIndex === undefined
        ? sheet.rows.length
        : Math.max(0, Math.min(atIndex, sheet.rows.length));
    const rows = [...sheet.rows];
    const rowHeights = [...sheet.rowHeights];
    rows.splice(insertAt, 0, Array.from({ length: colCount }, () => ""));
    rowHeights.splice(insertAt, 0, model.config.defaultRowHeight);
    return { ...sheet, rows, rowHeights };
  });
}

export function removeRow(
  model: GridModel,
  sheetIndex: number,
  rowIndex: number
): GridModel {
  return updateActiveOrTargetSheet(model, sheetIndex, (sheet) => {
    if (sheet.rows.length <= 1 || rowIndex < 0 || rowIndex >= sheet.rows.length) {
      return sheet;
    }
    const rows = sheet.rows.filter((_, i) => i !== rowIndex);
    const rowHeights = sheet.rowHeights.filter((_, i) => i !== rowIndex);
    return { ...sheet, rows, rowHeights };
  });
}

export function addColumn(
  model: GridModel,
  sheetIndex: number,
  atIndex?: number
): GridModel {
  return updateActiveOrTargetSheet(model, sheetIndex, (sheet) => {
    const currentCols = Math.max(sheet.rows[0]?.length || 1, 1);
    const insertAt =
      atIndex === undefined
        ? currentCols
        : Math.max(0, Math.min(atIndex, currentCols));
    const rows = sheet.rows.map((r) => {
      const next = [...r];
      next.splice(insertAt, 0, "");
      return next;
    });
    const colWidths = [...sheet.colWidths];
    colWidths.splice(insertAt, 0, model.config.defaultColWidth);
    return { ...sheet, rows, colWidths };
  });
}

export function removeColumn(
  model: GridModel,
  sheetIndex: number,
  colIndex: number
): GridModel {
  return updateActiveOrTargetSheet(model, sheetIndex, (sheet) => {
    const currentCols = sheet.rows[0]?.length || 0;
    if (currentCols <= 1 || colIndex < 0 || colIndex >= currentCols) {
      return sheet;
    }
    const rows = sheet.rows.map((r) => r.filter((_, i) => i !== colIndex));
    const colWidths = sheet.colWidths.filter((_, i) => i !== colIndex);
    return { ...sheet, rows, colWidths };
  });
}

export function resizeRow(
  model: GridModel,
  sheetIndex: number,
  rowIndex: number,
  height: number
): GridModel {
  return updateActiveOrTargetSheet(model, sheetIndex, (sheet) => {
    if (rowIndex < 0 || rowIndex >= sheet.rows.length) return sheet;
    const clamped = Math.max(model.config.minRowHeight, Math.round(height));
    const rowHeights = [...sheet.rowHeights];
    while (rowHeights.length < sheet.rows.length) {
      rowHeights.push(model.config.defaultRowHeight);
    }
    rowHeights[rowIndex] = clamped;
    return { ...sheet, rowHeights };
  });
}

export function resizeColumn(
  model: GridModel,
  sheetIndex: number,
  colIndex: number,
  width: number
): GridModel {
  return updateActiveOrTargetSheet(model, sheetIndex, (sheet) => {
    const colCount = sheet.rows[0]?.length || 0;
    if (colIndex < 0 || colIndex >= colCount) return sheet;
    const clamped = Math.max(model.config.minColWidth, Math.round(width));
    const colWidths = [...sheet.colWidths];
    while (colWidths.length < colCount) {
      colWidths.push(model.config.defaultColWidth);
    }
    colWidths[colIndex] = clamped;
    return { ...sheet, colWidths };
  });
}

export function computeGridDimensions(sheet: GridSheet): { rowCount: number; colCount: number } {
  const rowCount = Math.max(sheet.rows.length, 1);
  const colCount = sheet.rows.reduce((m, r) => Math.max(m, r.length), 1);
  return { rowCount, colCount };
}
