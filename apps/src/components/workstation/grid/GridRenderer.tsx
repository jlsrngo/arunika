import { memo, useState } from "react";
import { GridModel, columnLabel } from "./gridModel";
import { computeGridDimensions } from "./gridBuilder";
import { cn } from "../../../lib/utils";

export interface GridRendererProps {
  model: GridModel;
  onSelectSheet: (sheetIndex: number) => void;
  onCellChange: (sheetIndex: number, rowIndex: number, colIndex: number, value: string) => void;
}

export const GridRenderer = memo(function GridRenderer({
  model,
  onSelectSheet,
  onCellChange,
}: GridRendererProps) {
  const [editingCell, setEditingCell] = useState<{ row: number; col: number } | null>(null);
  const [draftValue, setDraftValue] = useState("");

  const sheetIdx = Math.min(model.activeSheet, Math.max(model.sheets.length - 1, 0));
  const sheet = model.sheets[sheetIdx] || { name: "Sheet1", rows: [[""]] };
  const { rowCount, colCount } = computeGridDimensions(sheet);

  const commitEdit = () => {
    if (!editingCell) return;
    onCellChange(sheetIdx, editingCell.row, editingCell.col, draftValue);
    setEditingCell(null);
  };

  return (
    <div className="w-full h-full flex flex-col bg-white dark:bg-[#18181b] text-neutral-900 dark:text-neutral-100 overflow-hidden">
      <div className="flex-1 overflow-auto">
        <table className="border-collapse text-xs font-mono min-w-full">
          <thead className="sticky top-0 z-10 bg-neutral-100 dark:bg-neutral-900">
            <tr>
              <th className="w-10 min-w-10 border border-neutral-200 dark:border-neutral-800 px-1.5 py-1 text-center text-[11px] font-medium text-neutral-500 select-none" />
              {Array.from({ length: colCount }, (_, colIdx) => (
                <th
                  key={colIdx}
                  className="min-w-28 border border-neutral-200 dark:border-neutral-800 px-2 py-1 text-center text-[11px] font-medium text-neutral-600 dark:text-neutral-400 select-none"
                >
                  {columnLabel(colIdx)}
                </th>
              ))}
            </tr>
          </thead>
          <tbody>
            {Array.from({ length: rowCount }, (_, rowIdx) => {
              const row = sheet.rows[rowIdx] || [];
              return (
                <tr key={rowIdx} className="hover:bg-neutral-50/60 dark:hover:bg-neutral-900/40">
                  <td className="border border-neutral-200 dark:border-neutral-800 bg-neutral-50 dark:bg-neutral-900/70 px-1.5 py-1 text-center text-[11px] text-neutral-500 select-none">
                    {rowIdx + 1}
                  </td>
                  {Array.from({ length: colCount }, (_, colIdx) => {
                    const cellVal = row[colIdx] ?? "";
                    const isEditing =
                      editingCell?.row === rowIdx && editingCell?.col === colIdx;
                    return (
                      <td
                        key={colIdx}
                        onDoubleClick={() => {
                          setEditingCell({ row: rowIdx, col: colIdx });
                          setDraftValue(cellVal);
                        }}
                        onClick={() => {
                          if (editingCell && (editingCell.row !== rowIdx || editingCell.col !== colIdx)) {
                            commitEdit();
                          }
                        }}
                        className={cn(
                          "border border-neutral-200 dark:border-neutral-800 px-2 py-1 align-top whitespace-pre-wrap break-words max-w-xs",
                          isEditing && "p-0 ring-1 ring-[#cf6613]"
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
                            className="w-full h-full px-2 py-1 bg-white dark:bg-neutral-950 text-xs font-mono outline-none"
                          />
                        ) : (
                          <span>{cellVal}</span>
                        )}
                      </td>
                    );
                  })}
                </tr>
              );
            })}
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
