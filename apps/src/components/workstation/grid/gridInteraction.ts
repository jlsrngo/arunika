import { CellAddress, GridRange, normalizeRange } from "./gridModel";

export type SelectionMode = "cell" | "range" | "row" | "col";

export interface GridSelectionState {
  activeCell: CellAddress;
  anchorCell: CellAddress;
  range: GridRange;
  mode: SelectionMode;
}

export interface VisibleRange {
  startRow: number;
  endRow: number;
  startCol: number;
  endCol: number;
  topSpacerPx: number;
  bottomSpacerPx: number;
  leftSpacerPx: number;
  rightSpacerPx: number;
  totalHeightPx: number;
  totalWidthPx: number;
}

function clamp(n: number, min: number, max: number): number {
  return Math.max(min, Math.min(n, max));
}

export function createInitialSelection(): GridSelectionState {
  return {
    activeCell: { row: 0, col: 0 },
    anchorCell: { row: 0, col: 0 },
    range: { start: { row: 0, col: 0 }, end: { row: 0, col: 0 } },
    mode: "cell",
  };
}

export function selectCell(
  addr: CellAddress,
  rowCount: number,
  colCount: number
): GridSelectionState {
  const safe = {
    row: clamp(addr.row, 0, Math.max(0, rowCount - 1)),
    col: clamp(addr.col, 0, Math.max(0, colCount - 1)),
  };
  return {
    activeCell: safe,
    anchorCell: safe,
    range: { start: safe, end: safe },
    mode: "cell",
  };
}

export function selectRange(
  anchor: CellAddress,
  focus: CellAddress,
  rowCount: number,
  colCount: number
): GridSelectionState {
  const maxR = Math.max(0, rowCount - 1);
  const maxC = Math.max(0, colCount - 1);
  const safeAnchor = { row: clamp(anchor.row, 0, maxR), col: clamp(anchor.col, 0, maxC) };
  const safeFocus = { row: clamp(focus.row, 0, maxR), col: clamp(focus.col, 0, maxC) };
  const isSingle = safeAnchor.row === safeFocus.row && safeAnchor.col === safeFocus.col;
  return {
    activeCell: safeFocus,
    anchorCell: safeAnchor,
    range: normalizeRange({ start: safeAnchor, end: safeFocus }),
    mode: isSingle ? "cell" : "range",
  };
}

export function selectRow(
  rowIndex: number,
  rowCount: number,
  colCount: number
): GridSelectionState {
  const r = clamp(rowIndex, 0, Math.max(0, rowCount - 1));
  const maxC = Math.max(0, colCount - 1);
  return {
    activeCell: { row: r, col: 0 },
    anchorCell: { row: r, col: 0 },
    range: { start: { row: r, col: 0 }, end: { row: r, col: maxC } },
    mode: "row",
  };
}

export function selectColumn(
  colIndex: number,
  rowCount: number,
  colCount: number
): GridSelectionState {
  const c = clamp(colIndex, 0, Math.max(0, colCount - 1));
  const maxR = Math.max(0, rowCount - 1);
  return {
    activeCell: { row: 0, col: c },
    anchorCell: { row: 0, col: c },
    range: { start: { row: 0, col: c }, end: { row: maxR, col: c } },
    mode: "col",
  };
}

export function moveSelection(
  state: GridSelectionState,
  deltaRow: number,
  deltaCol: number,
  rowCount: number,
  colCount: number,
  extendRange = false
): GridSelectionState {
  const nextFocus = {
    row: clamp(state.activeCell.row + deltaRow, 0, Math.max(0, rowCount - 1)),
    col: clamp(state.activeCell.col + deltaCol, 0, Math.max(0, colCount - 1)),
  };
  if (extendRange) {
    return selectRange(state.anchorCell, nextFocus, rowCount, colCount);
  }
  return selectCell(nextFocus, rowCount, colCount);
}

function computeAxisVisible(
  sizes: number[],
  scrollOffset: number,
  viewportSize: number,
  overscan: number
): { start: number; end: number; beforePx: number; afterPx: number; totalPx: number } {
  const count = sizes.length;
  if (count === 0) {
    return { start: 0, end: -1, beforePx: 0, afterPx: 0, totalPx: 0 };
  }

  const totalPx = sizes.reduce((sum, s) => sum + s, 0);
  const viewStart = Math.max(0, scrollOffset);
  const viewEnd = viewStart + Math.max(0, viewportSize);

  let acc = 0;
  let rawStart = 0;
  while (rawStart < count && acc + sizes[rawStart] <= viewStart) {
    acc += sizes[rawStart];
    rawStart++;
  }

  let rawEnd = rawStart;
  let endAcc = acc;
  while (rawEnd < count && endAcc < viewEnd) {
    endAcc += sizes[rawEnd];
    rawEnd++;
  }
  rawEnd = Math.min(count - 1, Math.max(rawStart, rawEnd));

  const start = Math.max(0, rawStart - overscan);
  const end = Math.min(count - 1, rawEnd + overscan);

  let beforePx = 0;
  for (let i = 0; i < start; i++) beforePx += sizes[i];

  let afterPx = 0;
  for (let i = end + 1; i < count; i++) afterPx += sizes[i];

  return { start, end, beforePx, afterPx, totalPx };
}

export function getVisibleRange(
  scrollTop: number,
  scrollLeft: number,
  viewportHeight: number,
  viewportWidth: number,
  rowHeights: number[],
  colWidths: number[],
  overscan = 4
): VisibleRange {
  const rowAxis = computeAxisVisible(rowHeights, scrollTop, viewportHeight, overscan);
  const colAxis = computeAxisVisible(colWidths, scrollLeft, viewportWidth, overscan);
  return {
    startRow: rowAxis.start,
    endRow: rowAxis.end,
    startCol: colAxis.start,
    endCol: colAxis.end,
    topSpacerPx: rowAxis.beforePx,
    bottomSpacerPx: rowAxis.afterPx,
    leftSpacerPx: colAxis.beforePx,
    rightSpacerPx: colAxis.afterPx,
    totalHeightPx: rowAxis.totalPx,
    totalWidthPx: colAxis.totalPx,
  };
}

export function hitTestCell(
  offsetX: number,
  offsetY: number,
  colWidths: number[],
  rowHeights: number[]
): CellAddress | null {
  if (offsetX < 0 || offsetY < 0 || colWidths.length === 0 || rowHeights.length === 0) {
    return null;
  }
  let x = 0;
  let col = -1;
  for (let c = 0; c < colWidths.length; c++) {
    x += colWidths[c];
    if (offsetX < x) {
      col = c;
      break;
    }
  }
  let y = 0;
  let row = -1;
  for (let r = 0; r < rowHeights.length; r++) {
    y += rowHeights[r];
    if (offsetY < y) {
      row = r;
      break;
    }
  }
  if (row < 0 || col < 0) return null;
  return { row, col };
}
