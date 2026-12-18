import { describe, expect, test } from "vitest";
import {
  columnLabel,
  formatCellAddress,
  inferCellType,
  normalizeRange,
  parseCellAddress,
  parseGridFromText,
  parseGridMapJson,
  rangeContainsCell,
  serializeGridToText,
} from "./gridModel";
import {
  addColumn,
  addRow,
  buildEmptyGrid,
  buildGridFromRows,
  computeGridDimensions,
  getCellValue,
  getRange,
  removeColumn,
  removeRow,
  resizeColumn,
  resizeRow,
  setRange,
  updateGridCell,
} from "./gridBuilder";
import {
  createInitialSelection,
  getVisibleRange,
  hitTestCell,
  moveSelection,
  selectColumn,
  selectRange,
  selectRow,
} from "./gridInteraction";

describe("gridModel & gridBuilder", () => {
  test("creates empty grid with dimensions and default sizes", () => {
    const model = buildEmptyGrid("Ledger", 5, 4);
    expect(model.sheets.length).toBe(1);
    expect(model.sheets[0].name).toBe("Ledger");
    expect(computeGridDimensions(model.sheets[0])).toEqual({ rowCount: 5, colCount: 4 });
    expect(model.sheets[0].rowHeights.length).toBe(5);
    expect(model.sheets[0].colWidths.length).toBe(4);
  });

  test("address parsing, formatting, and range normalization", () => {
    expect(columnLabel(0)).toBe("A");
    expect(columnLabel(27)).toBe("AB");
    expect(parseCellAddress("AB12")).toEqual({ row: 11, col: 27 });
    expect(formatCellAddress({ row: 0, col: 2 })).toBe("C1");
    const norm = normalizeRange({ start: { row: 4, col: 3 }, end: { row: 1, col: 1 } });
    expect(norm).toEqual({ start: { row: 1, col: 1 }, end: { row: 4, col: 3 } });
    expect(rangeContainsCell(norm, { row: 2, col: 2 })).toBe(true);
    expect(rangeContainsCell(norm, { row: 0, col: 2 })).toBe(false);
  });

  test("cell and range read/write + type inference", () => {
    let model = buildEmptyGrid("Sheet1", 2, 2);
    model = setRange(model, 0, { row: 1, col: 1 }, [
      ["Item", "Qty"],
      ["Coffee", "42"],
    ]);
    expect(getCellValue(model, 0, { row: 2, col: 2 })).toBe("42");
    expect(inferCellType(getCellValue(model, 0, { row: 2, col: 2 }))).toBe("number");
    expect(inferCellType(getCellValue(model, 0, { row: 2, col: 1 }))).toBe("text");
    expect(inferCellType(getCellValue(model, 0, { row: 0, col: 0 }))).toBe("empty");
    expect(getRange(model, 0, { start: { row: 1, col: 1 }, end: { row: 2, col: 2 } })).toEqual([
      ["Item", "Qty"],
      ["Coffee", "42"],
    ]);
  });

  test("row/col add, remove, and clamped resize", () => {
    let model = buildGridFromRows([
      ["A1", "B1"],
      ["A2", "B2"],
    ]);
    model = addRow(model, 0, 1);
    model = updateGridCell(model, 0, 1, 0, "MID");
    expect(model.sheets[0].rows.length).toBe(3);
    expect(getCellValue(model, 0, { row: 1, col: 0 })).toBe("MID");

    model = addColumn(model, 0, 1);
    expect(model.sheets[0].rows[0].length).toBe(3);

    model = removeColumn(model, 0, 1);
    model = removeRow(model, 0, 1);
    expect(model.sheets[0].rows).toEqual([
      ["A1", "B1"],
      ["A2", "B2"],
    ]);

    model = resizeRow(model, 0, 0, 10);
    model = resizeColumn(model, 0, 1, 200);
    expect(model.sheets[0].rowHeights[0]).toBe(model.config.minRowHeight);
    expect(model.sheets[0].colWidths[1]).toBe(200);
  });

  test("parses pipe table and serializes back to text", () => {
    const model = parseGridFromText("| Name | Total |\n| --- | --- |\n| Tea | 15000 |", "report.csv");
    expect(model.sourceFormat).toBe("pipe");
    expect(model.sheets[0].rows).toEqual([
      ["Name", "Total"],
      ["Tea", "15000"],
    ]);
    expect(serializeGridToText(model)).toContain("Name,Total");
  });

  test("selection, keyboard movement, row/col selection, and hit testing", () => {
    let sel = createInitialSelection();
    sel = moveSelection(sel, 2, 1, 10, 5, false);
    expect(sel.activeCell).toEqual({ row: 2, col: 1 });
    sel = moveSelection(sel, 2, 2, 10, 5, true);
    expect(sel.mode).toBe("range");
    expect(sel.range).toEqual({ start: { row: 2, col: 1 }, end: { row: 4, col: 3 } });

    const rowSel = selectRow(3, 10, 5);
    expect(rowSel.mode).toBe("row");
    expect(rowSel.range).toEqual({ start: { row: 3, col: 0 }, end: { row: 3, col: 4 } });

    const colSel = selectColumn(2, 10, 5);
    expect(colSel.mode).toBe("col");
    expect(colSel.range).toEqual({ start: { row: 0, col: 2 }, end: { row: 9, col: 2 } });

    const rangeSel = selectRange({ row: 1, col: 1 }, { row: 0, col: 0 }, 10, 5);
    expect(rangeSel.range).toEqual({ start: { row: 0, col: 0 }, end: { row: 1, col: 1 } });

    expect(hitTestCell(150, 40, [100, 100, 100], [28, 28, 28])).toEqual({ row: 1, col: 1 });
    expect(hitTestCell(500, 40, [100, 100], [28, 28])).toBeNull();
  });

  test("virtualized visible range calculation on large grid", () => {
    const rowHeights = Array.from({ length: 1000 }, () => 30);
    const colWidths = Array.from({ length: 100 }, () => 100);
    const vis = getVisibleRange(3000, 500, 300, 400, rowHeights, colWidths, 2);
    expect(vis.startRow).toBe(98);
    expect(vis.endRow).toBe(112);
    expect(vis.startCol).toBe(3);
    expect(vis.endCol).toBe(11);
    expect(vis.topSpacerPx).toBe(98 * 30);
    expect(vis.totalHeightPx).toBe(30000);
  });

  test("e2e grid workflow: parse -> edit -> resize -> virtualize -> serialize", () => {
    let model = parseGridFromText("Item,Qty\nCoffee,2\nTea,5", "order.csv");
    model = addRow(model, 0);
    model = updateGridCell(model, 0, 3, 0, "Cake");
    model = updateGridCell(model, 0, 3, 1, "1");
    model = resizeColumn(model, 0, 0, 150);
    model = resizeRow(model, 0, 1, 36);

    const dims = computeGridDimensions(model.sheets[0]);
    expect(dims).toEqual({ rowCount: 4, colCount: 2 });
    const vis = getVisibleRange(0, 0, 200, 300, model.sheets[0].rowHeights, model.sheets[0].colWidths, 1);
    expect(vis.startRow).toBe(0);
    expect(vis.endRow).toBe(3);

    const csv = serializeGridToText(model);
    expect(csv).toContain("Cake,1");
  });

  test("maps Rust parse-excel richSheets with styles, formulas, merges, and freeze panes", () => {
    const model = parseGridMapJson(
      {
        success: true,
        sheetName: "Budget",
        richSheets: [
          {
            name: "Budget",
            rows: [
              ["Category", "Total"],
              ["Ops", "25,000"],
            ],
            styles: {
              "0,0": { bold: true, fillHex: "FEF3C7", align: "center" },
            },
            formulas: {
              "1,1": "=SUM(B2:B5)",
            },
            merges: [
              { start: { row: 0, col: 0 }, end: { row: 0, col: 1 } },
            ],
            freezePanes: { row: 1, col: 0 },
            rowHeights: [36, 28],
            colWidths: [160, 112],
          },
        ],
      },
      "budget.xlsx"
    );
    expect(model.sheets.length).toBe(1);
    expect(model.sheets[0].styles?.["0,0"]?.bold).toBe(true);
    expect(model.sheets[0].formulas?.["1,1"]).toBe("=SUM(B2:B5)");
    expect(model.sheets[0].merges?.length).toBe(1);
    expect(model.sheets[0].freezePanes).toEqual({ row: 1, col: 0 });
    expect(model.sheets[0].colWidths[0]).toBe(160);
  });
});
