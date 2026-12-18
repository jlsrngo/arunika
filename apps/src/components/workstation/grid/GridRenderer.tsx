import { memo, useCallback, useEffect, useMemo, useRef, useState } from "react";
import { FileSpreadsheet, RefreshCw } from "lucide-react";
import {
  GridModel,
  GridRange,
  columnLabel,
  formatCellAddress,
  rangeContainsCell,
} from "./gridModel";
import { computeGridDimensions } from "./gridBuilder";
import {
  GridSelectionState,
  createInitialSelection,
  getVisibleRange,
  moveSelection,
  selectCell,
  selectColumn,
  selectRange,
  selectRow,
} from "./gridInteraction";
import { cn } from "../../../lib/utils";

export interface GridRendererProps {
  model: GridModel;
  title?: string;
  isLoading?: boolean;
  error?: string | null;
  onReload?: () => void;
  onSelectSheet: (sheetIndex: number) => void;
  onResizeRow?: (sheetIndex: number, rowIndex: number, height: number) => void;
  onResizeColumn?: (sheetIndex: number, colIndex: number, width: number) => void;
}

function findMergeForCell(
  merges: GridRange[] | undefined,
  row: number,
  col: number
): GridRange | undefined {
  if (!merges || merges.length === 0) return undefined;
  return merges.find((m) => rangeContainsCell(m, { row, col }));
}

export const GridRenderer = memo(function GridRenderer({
  model,
  title,
  isLoading = false,
  error = null,
  onReload,
  onSelectSheet,
  onResizeRow,
  onResizeColumn,
}: GridRendererProps) {
  const containerRef = useRef<HTMLDivElement>(null);
  const [scrollPos, setScrollPos] = useState({ top: 0, left: 0 });
  const [viewport, setViewport] = useState({ width: 960, height: 600 });
  const [selection, setSelection] = useState<GridSelectionState>(() => createInitialSelection());
  const [isDraggingRange, setIsDraggingRange] = useState(false);

  const sheetIdx = Math.min(model.activeSheet, Math.max(model.sheets.length - 1, 0));
  const sheet = model.sheets[sheetIdx] || {
    name: "Sheet1",
    rows: [[""]],
    rowHeights: [model.config.defaultRowHeight],
    colWidths: [model.config.defaultColWidth],
  };
  const { rowCount, colCount } = computeGridDimensions(sheet);

  const rowHeights = useMemo(
    () =>
      Array.from(
        { length: rowCount },
        (_, i) => sheet.rowHeights[i] ?? model.config.defaultRowHeight
      ),
    [rowCount, sheet.rowHeights, model.config.defaultRowHeight]
  );

  const colWidths = useMemo(
    () =>
      Array.from(
        { length: colCount },
        (_, i) => sheet.colWidths[i] ?? model.config.defaultColWidth
      ),
    [colCount, sheet.colWidths, model.config.defaultColWidth]
  );

  useEffect(() => {
    const el = containerRef.current;
    if (!el || typeof ResizeObserver === "undefined") return;
    const update = () => {
      setViewport({ width: el.clientWidth || 960, height: el.clientHeight || 600 });
    };
    update();
    const ro = new ResizeObserver(update);
    ro.observe(el);
    return () => ro.disconnect();
  }, []);

  useEffect(() => {
    if (!isDraggingRange) return;
    const stop = () => setIsDraggingRange(false);
    window.addEventListener("mouseup", stop);
    return () => window.removeEventListener("mouseup", stop);
  }, [isDraggingRange]);

  const visible = useMemo(
    () =>
      getVisibleRange(
        scrollPos.top,
        scrollPos.left,
        viewport.height,
        viewport.width,
        rowHeights,
        colWidths,
        4
      ),
    [scrollPos.top, scrollPos.left, viewport.height, viewport.width, rowHeights, colWidths]
  );

  const startColResize = useCallback(
    (colIdx: number, startX: number) => {
      if (!onResizeColumn) return;
      const initialWidth = colWidths[colIdx] ?? model.config.defaultColWidth;
      const onMove = (ev: MouseEvent) => {
        onResizeColumn(sheetIdx, colIdx, initialWidth + (ev.clientX - startX));
      };
      const onUp = () => {
        window.removeEventListener("mousemove", onMove);
        window.removeEventListener("mouseup", onUp);
      };
      window.addEventListener("mousemove", onMove);
      window.addEventListener("mouseup", onUp);
    },
    [colWidths, model.config.defaultColWidth, onResizeColumn, sheetIdx]
  );

  const startRowResize = useCallback(
    (rowIdx: number, startY: number) => {
      if (!onResizeRow) return;
      const initialHeight = rowHeights[rowIdx] ?? model.config.defaultRowHeight;
      const onMove = (ev: MouseEvent) => {
        onResizeRow(sheetIdx, rowIdx, initialHeight + (ev.clientY - startY));
      };
      const onUp = () => {
        window.removeEventListener("mousemove", onMove);
        window.removeEventListener("mouseup", onUp);
      };
      window.addEventListener("mousemove", onMove);
      window.addEventListener("mouseup", onUp);
    },
    [rowHeights, model.config.defaultRowHeight, onResizeRow, sheetIdx]
  );

  const handleKeyDown = useCallback(
    (e: React.KeyboardEvent<HTMLDivElement>) => {
      const extend = e.shiftKey;
      if (e.key === "ArrowUp") {
        e.preventDefault();
        setSelection((prev) => moveSelection(prev, -1, 0, rowCount, colCount, extend));
      } else if (e.key === "ArrowDown") {
        e.preventDefault();
        setSelection((prev) => moveSelection(prev, 1, 0, rowCount, colCount, extend));
      } else if (e.key === "ArrowLeft") {
        e.preventDefault();
        setSelection((prev) => moveSelection(prev, 0, -1, rowCount, colCount, extend));
      } else if (e.key === "ArrowRight") {
        e.preventDefault();
        setSelection((prev) => moveSelection(prev, 0, 1, rowCount, colCount, extend));
      } else if (e.key === "Tab") {
        e.preventDefault();
        setSelection((prev) =>
          moveSelection(prev, 0, e.shiftKey ? -1 : 1, rowCount, colCount, false)
        );
      }
    },
    [rowCount, colCount]
  );

  const visibleRowIndices: number[] = [];
  for (let r = visible.startRow; r <= visible.endRow; r++) visibleRowIndices.push(r);

  const visibleColIndices: number[] = [];
  for (let c = visible.startCol; c <= visible.endCol; c++) visibleColIndices.push(c);

  const activeAddr = selection.activeCell;
  const activeKey = `${activeAddr.row},${activeAddr.col}`;
  const activeFormula = sheet.formulas?.[activeKey];
  const activeRawValue = sheet.rows[activeAddr.row]?.[activeAddr.col] ?? "";
  const activeInspection = activeFormula || activeRawValue;
  const freezeRows = sheet.freezePanes?.row ?? 0;
  const freezeCols = sheet.freezePanes?.col ?? 0;

  return (
    <div
      className="w-full h-full flex flex-col bg-white dark:bg-[#18181b] text-neutral-900 dark:text-neutral-100 overflow-hidden outline-none"
      tabIndex={0}
      onKeyDown={handleKeyDown}
    >
      <div className="flex items-center justify-between gap-3 px-3 h-10 bg-[var(--bg-header)] border-b border-[var(--border)] text-xs shrink-0">
        <div className="flex items-center gap-2 min-w-0">
          <FileSpreadsheet className="w-4 h-4 shrink-0 text-[var(--text-secondary)]" strokeWidth={1.75} />
          <span className="truncate font-medium text-[var(--text-primary)]">{title || sheet.name}</span>
          <span className="px-1.5 py-0.5 rounded bg-[var(--bg-panel)] border border-[var(--border)] text-[11px] text-[var(--text-muted)] shrink-0">
            Viewer
          </span>
        </div>
        <div className="flex items-center gap-2 min-w-0">
          <span className="px-1.5 py-0.5 rounded bg-[var(--bg-panel)] border border-[var(--border)] font-mono text-[11px] text-[var(--text-secondary)] shrink-0">
            {formatCellAddress(activeAddr)}
          </span>
          {activeInspection && (
            <span className="max-w-[340px] truncate font-mono text-[11px] text-[var(--text-muted)]">
              {activeInspection}
            </span>
          )}
          {onReload && (
            <button
              type="button"
              onClick={onReload}
              disabled={isLoading}
              className="h-7 w-7 flex items-center justify-center rounded-md hover:bg-[var(--bg-hover)] text-[var(--text-secondary)] shrink-0"
              title="Reload spreadsheet"
            >
              <RefreshCw className={cn("w-3.5 h-3.5", isLoading && "animate-spin")} strokeWidth={1.75} />
            </button>
          )}
        </div>
      </div>

      {error && (
        <div className="px-4 py-2 text-xs bg-rose-500/10 text-rose-500 border-b border-[var(--border)] shrink-0">
          {error}
        </div>
      )}

      <div
        ref={containerRef}
        className="flex-1 overflow-auto relative"
        onScroll={(e) => {
          const el = e.currentTarget;
          setScrollPos({ top: el.scrollTop, left: el.scrollLeft });
        }}
      >
        <table className="border-collapse text-xs font-mono table-fixed">
          <thead className="sticky top-0 z-20 bg-neutral-100 dark:bg-neutral-900">
            <tr>
              <th className="w-11 min-w-11 border border-neutral-200 dark:border-neutral-800 px-1.5 py-1 text-center text-[11px] font-medium text-neutral-500 select-none sticky left-0 z-30 bg-neutral-100 dark:bg-neutral-900" />
              {visible.leftSpacerPx > 0 && (
                <th style={{ width: visible.leftSpacerPx, minWidth: visible.leftSpacerPx }} />
              )}
              {visibleColIndices.map((colIdx) => (
                <th
                  key={colIdx}
                  style={{ width: colWidths[colIdx], minWidth: colWidths[colIdx] }}
                  onClick={() => setSelection(selectColumn(colIdx, rowCount, colCount))}
                  className={cn(
                    "relative border border-neutral-200 dark:border-neutral-800 px-2 py-1 text-center text-[11px] font-medium text-neutral-600 dark:text-neutral-400 select-none cursor-pointer hover:bg-neutral-200/60 dark:hover:bg-neutral-800",
                    freezeCols > 0 && colIdx === freezeCols - 1 && "border-r-2 border-r-[#cf6613]/60"
                  )}
                >
                  {columnLabel(colIdx)}
                  {onResizeColumn && (
                    <span
                      onMouseDown={(ev) => {
                        ev.stopPropagation();
                        startColResize(colIdx, ev.clientX);
                      }}
                      className="absolute right-0 top-0 bottom-0 w-1 cursor-col-resize hover:bg-[#cf6613]"
                    />
                  )}
                </th>
              ))}
              {visible.rightSpacerPx > 0 && (
                <th style={{ width: visible.rightSpacerPx, minWidth: visible.rightSpacerPx }} />
              )}
            </tr>
          </thead>
          <tbody>
            {visible.topSpacerPx > 0 && (
              <tr style={{ height: visible.topSpacerPx }}>
                <td colSpan={visibleColIndices.length + 3} />
              </tr>
            )}
            {visibleRowIndices.map((rowIdx) => {
              const row = sheet.rows[rowIdx] || [];
              const rHeight = rowHeights[rowIdx] ?? model.config.defaultRowHeight;
              const isFreezeRowBoundary = freezeRows > 0 && rowIdx === freezeRows - 1;
              return (
                <tr key={rowIdx} style={{ height: rHeight }}>
                  <td
                    onClick={() => setSelection(selectRow(rowIdx, rowCount, colCount))}
                    className={cn(
                      "relative border border-neutral-200 dark:border-neutral-800 bg-neutral-50 dark:bg-neutral-900/90 px-1.5 py-0.5 text-center text-[11px] text-neutral-500 select-none sticky left-0 z-10 cursor-pointer hover:bg-neutral-200/60 dark:hover:bg-neutral-800",
                      isFreezeRowBoundary && "border-b-2 border-b-[#cf6613]/60"
                    )}
                  >
                    {rowIdx + 1}
                    {onResizeRow && (
                      <span
                        onMouseDown={(ev) => {
                          ev.stopPropagation();
                          startRowResize(rowIdx, ev.clientY);
                        }}
                        className="absolute left-0 right-0 bottom-0 h-1 cursor-row-resize hover:bg-[#cf6613]"
                      />
                    )}
                  </td>
                  {visible.leftSpacerPx > 0 && (
                    <td style={{ width: visible.leftSpacerPx, minWidth: visible.leftSpacerPx }} />
                  )}
                  {visibleColIndices.map((colIdx) => {
                    const merge = findMergeForCell(sheet.merges, rowIdx, colIdx);
                    if (
                      merge &&
                      (merge.start.row !== rowIdx || merge.start.col !== colIdx) &&
                      merge.start.row >= visible.startRow &&
                      merge.start.col >= visible.startCol
                    ) {
                      return null;
                    }
                    const rowSpan =
                      merge && merge.start.row === rowIdx && merge.start.col === colIdx
                        ? Math.min(merge.end.row, visible.endRow) - rowIdx + 1
                        : undefined;
                    const colSpan =
                      merge && merge.start.row === rowIdx && merge.start.col === colIdx
                        ? Math.min(merge.end.col, visible.endCol) - colIdx + 1
                        : undefined;

                    const cellVal = row[colIdx] ?? "";
                    const cellStyle = sheet.styles?.[`${rowIdx},${colIdx}`];
                    const isActive =
                      selection.activeCell.row === rowIdx && selection.activeCell.col === colIdx;
                    const isSelected = rangeContainsCell(selection.range, {
                      row: rowIdx,
                      col: colIdx,
                    });
                    const isFreezeColBoundary = freezeCols > 0 && colIdx === freezeCols - 1;

                    return (
                      <td
                        key={colIdx}
                        rowSpan={rowSpan && rowSpan > 1 ? rowSpan : undefined}
                        colSpan={colSpan && colSpan > 1 ? colSpan : undefined}
                        style={{
                          width: colWidths[colIdx],
                          minWidth: colWidths[colIdx],
                          height: rHeight,
                          backgroundColor:
                            !isSelected && !isActive && cellStyle?.fillHex
                              ? `#${cellStyle.fillHex}`
                              : undefined,
                          color: cellStyle?.fontColorHex ? `#${cellStyle.fontColorHex}` : undefined,
                          fontWeight: cellStyle?.bold ? 700 : undefined,
                          fontStyle: cellStyle?.italic ? "italic" : undefined,
                          textAlign: cellStyle?.align,
                        }}
                        onMouseDown={() => {
                          setSelection(selectCell({ row: rowIdx, col: colIdx }, rowCount, colCount));
                          setIsDraggingRange(true);
                        }}
                        onMouseEnter={() => {
                          if (!isDraggingRange) return;
                          setSelection((prev) =>
                            selectRange(prev.anchorCell, { row: rowIdx, col: colIdx }, rowCount, colCount)
                          );
                        }}
                        className={cn(
                          "border border-neutral-200 dark:border-neutral-800 px-2 py-0.5 align-middle truncate select-text",
                          isFreezeRowBoundary && "border-b-2 border-b-[#cf6613]/60",
                          isFreezeColBoundary && "border-r-2 border-r-[#cf6613]/60",
                          isSelected && !isActive && "bg-[#cf6613]/10 dark:bg-[#cf6613]/20",
                          isActive && "ring-2 ring-inset ring-[#cf6613]"
                        )}
                      >
                        <span>{cellVal}</span>
                      </td>
                    );
                  })}
                  {visible.rightSpacerPx > 0 && (
                    <td style={{ width: visible.rightSpacerPx, minWidth: visible.rightSpacerPx }} />
                  )}
                </tr>
              );
            })}
            {visible.bottomSpacerPx > 0 && (
              <tr style={{ height: visible.bottomSpacerPx }}>
                <td colSpan={visibleColIndices.length + 3} />
              </tr>
            )}
          </tbody>
        </table>
      </div>

      {model.sheets.length > 1 && (
        <div className="flex items-center gap-1 px-2 py-1 border-t border-neutral-200 dark:border-neutral-800 bg-neutral-50 dark:bg-neutral-900 overflow-x-auto">
          {model.sheets.map((s, idx) => (
            <button
              key={s.name + idx}
              type="button"
              onClick={() => {
                setSelection(createInitialSelection());
                onSelectSheet(idx);
              }}
              className={cn(
                "px-2.5 py-0.5 rounded text-[11px] font-medium transition-colors cursor-pointer",
                idx === sheetIdx
                  ? "bg-[#cf6613] text-white"
                  : "text-neutral-600 dark:text-neutral-400 hover:bg-neutral-200/70 dark:hover:bg-neutral-800"
              )}
            >
              {s.name}
            </button>
          ))}
        </div>
      )}
    </div>
  );
});
