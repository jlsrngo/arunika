import { memo, useCallback, useEffect, useMemo, useRef, useState } from "react";
import { GridModel, columnLabel, rangeContainsCell } from "./gridModel";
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
  onSelectSheet: (sheetIndex: number) => void;
  onCellChange: (sheetIndex: number, rowIndex: number, colIndex: number, value: string) => void;
  onResizeRow?: (sheetIndex: number, rowIndex: number, height: number) => void;
  onResizeColumn?: (sheetIndex: number, colIndex: number, width: number) => void;
}

export const GridRenderer = memo(function GridRenderer({
  model,
  onSelectSheet,
  onCellChange,
  onResizeRow,
  onResizeColumn,
}: GridRendererProps) {
  const containerRef = useRef<HTMLDivElement>(null);
  const [scrollPos, setScrollPos] = useState({ top: 0, left: 0 });
  const [viewport, setViewport] = useState({ width: 960, height: 600 });
  const [selection, setSelection] = useState<GridSelectionState>(() => createInitialSelection());
  const [editingCell, setEditingCell] = useState<{ row: number; col: number } | null>(null);
  const [draftValue, setDraftValue] = useState("");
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

  const commitEdit = useCallback(() => {
    if (!editingCell) return;
    onCellChange(sheetIdx, editingCell.row, editingCell.col, draftValue);
    setEditingCell(null);
  }, [editingCell, draftValue, onCellChange, sheetIdx]);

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
      if (editingCell) return;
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
      } else if (e.key === "Enter" || e.key === "F2") {
        e.preventDefault();
        const { row, col } = selection.activeCell;
        setEditingCell({ row, col });
        setDraftValue(sheet.rows[row]?.[col] ?? "");
      }
    },
    [editingCell, rowCount, colCount, selection.activeCell, sheet.rows]
  );

  const visibleRowIndices: number[] = [];
  for (let r = visible.startRow; r <= visible.endRow; r++) visibleRowIndices.push(r);

  const visibleColIndices: number[] = [];
  for (let c = visible.startCol; c <= visible.endCol; c++) visibleColIndices.push(c);

  return (
    <div
      className="w-full h-full flex flex-col bg-white dark:bg-[#18181b] text-neutral-900 dark:text-neutral-100 overflow-hidden outline-none"
      tabIndex={0}
      onKeyDown={handleKeyDown}
    >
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
                  className="relative border border-neutral-200 dark:border-neutral-800 px-2 py-1 text-center text-[11px] font-medium text-neutral-600 dark:text-neutral-400 select-none cursor-pointer hover:bg-neutral-200/60 dark:hover:bg-neutral-800"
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
              return (
                <tr key={rowIdx} style={{ height: rHeight }}>
                  <td
                    onClick={() => setSelection(selectRow(rowIdx, rowCount, colCount))}
                    className="relative border border-neutral-200 dark:border-neutral-800 bg-neutral-50 dark:bg-neutral-900/90 px-1.5 py-0.5 text-center text-[11px] text-neutral-500 select-none sticky left-0 z-10 cursor-pointer hover:bg-neutral-200/60 dark:hover:bg-neutral-800"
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
                    const cellVal = row[colIdx] ?? "";
                    const isEditing =
                      editingCell?.row === rowIdx && editingCell?.col === colIdx;
                    const isActive =
                      selection.activeCell.row === rowIdx && selection.activeCell.col === colIdx;
                    const isSelected = rangeContainsCell(selection.range, {
                      row: rowIdx,
                      col: colIdx,
                    });
                    return (
                      <td
                        key={colIdx}
                        style={{ width: colWidths[colIdx], minWidth: colWidths[colIdx], height: rHeight }}
                        onMouseDown={() => {
                          if (editingCell && (editingCell.row !== rowIdx || editingCell.col !== colIdx)) {
                            commitEdit();
                          }
                          setSelection(selectCell({ row: rowIdx, col: colIdx }, rowCount, colCount));
                          setIsDraggingRange(true);
                        }}
                        onMouseEnter={() => {
                          if (!isDraggingRange) return;
                          setSelection((prev) =>
                            selectRange(prev.anchorCell, { row: rowIdx, col: colIdx }, rowCount, colCount)
                          );
                        }}
                        onDoubleClick={() => {
                          setEditingCell({ row: rowIdx, col: colIdx });
                          setDraftValue(cellVal);
                        }}
                        className={cn(
                          "border border-neutral-200 dark:border-neutral-800 px-2 py-0.5 align-middle truncate select-none",
                          isSelected && !isActive && "bg-[#cf6613]/10 dark:bg-[#cf6613]/20",
                          isActive && !isEditing && "ring-2 ring-inset ring-[#cf6613]",
                          isEditing && "p-0 ring-2 ring-inset ring-[#cf6613]"
                        )}
                      >
                        {isEditing ? (
                          <input
                            autoFocus
                            value={draftValue}
                            onChange={(e) => setDraftValue(e.target.value)}
                            onBlur={commitEdit}
                            onKeyDown={(e) => {
                              if (e.key === "Enter") {
                                e.preventDefault();
                                commitEdit();
                              } else if (e.key === "Escape") {
                                setEditingCell(null);
                              }
                            }}
                            className="w-full h-full px-2 py-0.5 bg-white dark:bg-neutral-950 text-xs font-mono outline-none"
                          />
                        ) : (
                          <span>{cellVal}</span>
                        )}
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
                commitEdit();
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
