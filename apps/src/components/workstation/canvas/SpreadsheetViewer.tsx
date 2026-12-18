import { useState, useCallback, useEffect, memo } from "react";
import { apiFetch } from "../../../lib/api";
import {
  GridModel,
  parseGridFromText,
  parseGridMapJson,
} from "../grid/gridModel";
import { buildEmptyGrid, resizeColumn, resizeRow } from "../grid/gridBuilder";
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
  title,
}: SpreadsheetViewerProps) {
  const [model, setModel] = useState<GridModel>(() =>
    content ? parseGridFromText(content, title || filePath || "") : buildEmptyGrid("Sheet1", 12, 6)
  );
  const [isLoading, setIsLoading] = useState(false);
  const [error, setError] = useState<string | null>(null);

  const resolvedFilePath = filePath
    ? filePath.includes(":") || filePath.startsWith("/") || filePath.startsWith("\\")
      ? filePath
      : activeFolder
      ? `${activeFolder.replace(/[\\/]+$/, "")}/${filePath.replace(/^[\\/]+/, "")}`
      : filePath
    : undefined;

  const isSpreadsheetFile = Boolean(
    resolvedFilePath &&
      /\.(xlsx|xls|xlsm|xlsb|csv|tsv)$/i.test(resolvedFilePath)
  );

  const loadFromDiskOrContent = useCallback(async () => {
    if (isSpreadsheetFile && resolvedFilePath) {
      setIsLoading(true);
      setError(null);
      try {
        const res = await apiFetch("/api/desktop/parse-excel", {
          method: "POST",
          headers: { "Content-Type": "application/json" },
          body: JSON.stringify({ filePath: resolvedFilePath }),
        });
        const json = await res.json();
        if (res.ok && json?.success) {
          setModel(parseGridMapJson(json, title || resolvedFilePath));
          return;
        }
        if (!content) {
          setError(String(json?.error || "Failed to parse spreadsheet"));
        }
      } catch (e) {
        if (!content) {
          setError(e instanceof Error ? e.message : "Failed to parse spreadsheet");
        }
      } finally {
        setIsLoading(false);
      }
    }

    if (content) {
      setModel(parseGridFromText(content, title || resolvedFilePath || ""));
    }
  }, [isSpreadsheetFile, resolvedFilePath, content, title]);

  useEffect(() => {
    loadFromDiskOrContent();
  }, [loadFromDiskOrContent]);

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
      title={title}
      isLoading={isLoading}
      error={error}
      onReload={isSpreadsheetFile ? loadFromDiskOrContent : undefined}
      onSelectSheet={handleSelectSheet}
      onResizeRow={handleResizeRow}
      onResizeColumn={handleResizeColumn}
    />
  );
});
