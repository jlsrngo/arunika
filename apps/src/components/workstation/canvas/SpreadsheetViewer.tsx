import { useState, useCallback, useEffect, useRef, memo } from "react";
import { toast } from "sonner";
import { apiFetch } from "../../../lib/api";
import {
  GridModel,
  parseGridFromBytes,
  parseGridFromText,
  serializeGridToText,
  serializeGridToXlsxBase64,
} from "../grid/gridModel";
import { buildEmptyGrid, resizeColumn, resizeRow, updateGridCell } from "../grid/gridBuilder";
import { GridRenderer } from "../grid/GridRenderer";

export interface SpreadsheetViewerProps {
  content: string;
  filePath?: string;
  activeFolder?: string;
  tabId?: string;
  title: string;
  onContentChange?: (newContent: string) => void;
  onSave?: () => Promise<void> | void;
  onDirtyChange?: (dirty: boolean) => void;
}

export const SpreadsheetViewer = memo(function SpreadsheetViewer({
  content,
  filePath,
  activeFolder,
  tabId,
  title,
  onContentChange,
  onSave,
  onDirtyChange,
}: SpreadsheetViewerProps) {
  const [model, setModel] = useState<GridModel>(() =>
    content ? parseGridFromText(content, title || filePath || "") : buildEmptyGrid("Sheet1", 12, 6)
  );
  const lastSavedB64Ref = useRef<string | null>(null);
  const modelRef = useRef(model);
  modelRef.current = model;

  const resolvedFilePath = filePath
    ? filePath.includes(":") || filePath.startsWith("/") || filePath.startsWith("\\")
      ? filePath
      : activeFolder
      ? `${activeFolder.replace(/[\\/]+$/, "")}\\${filePath.replace(/^[\\/]+/, "")}`
      : filePath
    : activeFolder && title
    ? `${activeFolder.replace(/[\\/]+$/, "")}\\${title}`
    : undefined;

  const loadFromDiskOrContent = useCallback(async () => {
    if (
      resolvedFilePath &&
      (resolvedFilePath.toLowerCase().endsWith(".xlsx") ||
        resolvedFilePath.toLowerCase().endsWith(".xls"))
    ) {
      try {
        const res = await apiFetch("/api/desktop/read-file", {
          method: "POST",
          headers: { "Content-Type": "application/json" },
          body: JSON.stringify({ filePath: resolvedFilePath, directory: activeFolder }),
        });
        const json = await res.json();
        if (json?.content) {
          const b64 = String(json.content).trim();
          if (lastSavedB64Ref.current && b64 === lastSavedB64Ref.current) {
            return;
          }
          const binaryStr = atob(b64);
          const bytes = new Uint8Array(binaryStr.length);
          for (let i = 0; i < binaryStr.length; i++) {
            bytes[i] = binaryStr.charCodeAt(i);
          }
          setModel(parseGridFromBytes(bytes, title || resolvedFilePath));
          return;
        }
      } catch {}
    }

    if (content) {
      setModel(parseGridFromText(content, title || resolvedFilePath || ""));
    }
  }, [resolvedFilePath, activeFolder, content, title]);

  useEffect(() => {
    loadFromDiskOrContent();
  }, [loadFromDiskOrContent]);

  const persistCurrentGrid = useCallback(
    async (silent = false) => {
      const current = modelRef.current;
      const isXlsx =
        resolvedFilePath &&
        (resolvedFilePath.toLowerCase().endsWith(".xlsx") ||
          resolvedFilePath.toLowerCase().endsWith(".xls"));
      if (isXlsx && resolvedFilePath) {
        try {
          const b64 = serializeGridToXlsxBase64(current);
          lastSavedB64Ref.current = b64;
          await apiFetch("/api/desktop/write-file", {
            method: "POST",
            headers: { "Content-Type": "application/json" },
            body: JSON.stringify({
              filePath: resolvedFilePath,
              directory: activeFolder,
              content:
                "data:application/vnd.openxmlformats-officedocument.spreadsheetml.sheet;base64," +
                b64,
            }),
          });
          window.dispatchEvent(
            new CustomEvent("arunika:file.edited", { detail: { file: resolvedFilePath } })
          );
          if (!silent) {
            toast.success(`Saved ${title} to local disk`, { id: `save-${title}` });
          }
        } catch {}
      } else {
        onContentChange?.(serializeGridToText(current));
        await onSave?.();
      }
      onDirtyChange?.(false);
    },
    [resolvedFilePath, activeFolder, title, onContentChange, onSave, onDirtyChange]
  );

  useEffect(() => {
    const handleTriggerSave = (e: Event) => {
      const detail = (e as CustomEvent)?.detail;
      if (
        (tabId && detail?.tabId === tabId) ||
        (filePath && detail?.filePath === filePath) ||
        (title && detail?.title === title)
      ) {
        persistCurrentGrid(false);
      }
    };
    const handleDiffCleared = (e: Event) => {
      const detail = (e as CustomEvent)?.detail;
      if (detail?.action !== "revert") return;
      const targetName = String(detail?.fileName || detail?.filePath || "")
        .split(/[/\\]/)
        .pop()
        ?.toLowerCase();
      const myName = (title || filePath || "").split(/[/\\]/).pop()?.toLowerCase();
      if (targetName && myName && targetName === myName) {
        lastSavedB64Ref.current = null;
        loadFromDiskOrContent();
      }
    };
    window.addEventListener("arunika:artcraft-trigger-save", handleTriggerSave);
    window.addEventListener("arunika:diff-cleared", handleDiffCleared);
    return () => {
      window.removeEventListener("arunika:artcraft-trigger-save", handleTriggerSave);
      window.removeEventListener("arunika:diff-cleared", handleDiffCleared);
    };
  }, [tabId, filePath, title, persistCurrentGrid, loadFromDiskOrContent]);

  const handleCellChange = useCallback(
    (sheetIdx: number, rowIdx: number, colIdx: number, value: string) => {
      const next = updateGridCell(modelRef.current, sheetIdx, rowIdx, colIdx, value);
      setModel(next);
      onContentChange?.(serializeGridToText(next));
      onDirtyChange?.(true);
    },
    [onContentChange, onDirtyChange]
  );

  const handleSelectSheet = useCallback((sheetIndex: number) => {
    setModel((prev) => ({ ...prev, activeSheet: sheetIndex }));
  }, []);

  const handleResizeRow = useCallback((sheetIdx: number, rowIdx: number, height: number) => {
    setModel((prev) => resizeRow(prev, sheetIdx, rowIdx, height));
  }, []);

  const handleResizeColumn = useCallback((sheetIdx: number, colIdx: number, width: number) => {
    setModel((prev) => resizeColumn(prev, sheetIdx, colIdx, width));
  }, []);

  return (
    <GridRenderer
      model={model}
      onSelectSheet={handleSelectSheet}
      onCellChange={handleCellChange}
      onResizeRow={handleResizeRow}
      onResizeColumn={handleResizeColumn}
    />
  );
});
