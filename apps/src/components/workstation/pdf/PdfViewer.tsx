import { memo, useCallback, useEffect, useMemo, useState } from "react";
import {
  Bookmark,
  ChevronLeft,
  ChevronRight,
  FileText,
  MessageSquare,
  RefreshCw,
  ZoomIn,
  ZoomOut,
} from "lucide-react";
import { apiFetch } from "../../../lib/api";
import { cn } from "../../../lib/utils";
import { PdfDocumentView, parsePdfFromText, parsePdfMapJson } from "./pdfModel";

export interface PdfViewerProps {
  content: string;
  filePath?: string;
  activeFolder?: string;
  title: string;
}

export const PdfViewer = memo(function PdfViewer({
  content,
  filePath,
  activeFolder,
  title,
}: PdfViewerProps) {
  const [zoom, setZoom] = useState(100);
  const [pageIdx, setPageIdx] = useState(0);
  const [showSidebar, setShowSidebar] = useState(false);
  const [isLoading, setIsLoading] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [parsedDoc, setParsedDoc] = useState<PdfDocumentView | null>(null);

  const resolvedFilePath = useMemo(() => {
    if (!filePath) return undefined;
    if (filePath.includes(":") || filePath.startsWith("/") || filePath.startsWith("\\")) {
      return filePath;
    }
    return activeFolder
      ? `${activeFolder.replace(/[\\/]+$/, "")}/${filePath.replace(/^[\\/]+/, "")}`
      : filePath;
  }, [activeFolder, filePath]);

  const loadFromDisk = useCallback(async () => {
    if (!resolvedFilePath || !resolvedFilePath.toLowerCase().endsWith(".pdf")) {
      setParsedDoc(null);
      return;
    }
    setIsLoading(true);
    setError(null);
    try {
      const res = await apiFetch("/api/desktop/parse-pdf", {
        method: "POST",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify({ filePath: resolvedFilePath }),
      });
      const json = await res.json();
      if (!res.ok || json.error) {
        setError(String(json.error || "Failed to parse PDF document"));
      } else if (json.data) {
        setParsedDoc(parsePdfMapJson(json.data, title));
        setPageIdx(0);
      }
    } catch (e) {
      setError(e instanceof Error ? e.message : "Failed to parse PDF document");
    } finally {
      setIsLoading(false);
    }
  }, [resolvedFilePath, title]);

  useEffect(() => {
    loadFromDisk();
  }, [loadFromDisk]);

  const doc = useMemo(
    () => parsedDoc || parsePdfFromText(content, title),
    [parsedDoc, content, title]
  );

  const safeIdx = Math.min(pageIdx, Math.max(0, doc.pages.length - 1));
  const page = doc.pages[safeIdx];
  const scale = zoom / 100;
  const hasMetadata = doc.bookmarks.length > 0 || page.annotations.length > 0;

  return (
    <div className="flex flex-col h-full w-full bg-[var(--bg-app)] select-text">
      <div className="flex items-center justify-between px-3 h-10 bg-[var(--bg-header)] border-b border-[var(--border)] text-xs">
        <div className="flex items-center gap-2 text-[var(--text-primary)] font-medium min-w-0 truncate">
          <FileText className="w-4 h-4 shrink-0 text-[var(--text-secondary)]" strokeWidth={1.75} />
          <span className="truncate">{doc.title || title}</span>
          <span className="px-1.5 py-0.5 rounded bg-[var(--bg-panel)] border border-[var(--border)] text-[11px] text-[var(--text-muted)] shrink-0">
            PDF
          </span>
        </div>

        <div className="flex items-center gap-1 shrink-0">
          <button
            type="button"
            onClick={() => setPageIdx((i) => Math.max(0, i - 1))}
            disabled={safeIdx <= 0}
            className="h-7 w-7 flex items-center justify-center rounded-md hover:bg-[var(--bg-hover)] disabled:opacity-40 text-[var(--text-secondary)]"
            title="Previous page"
          >
            <ChevronLeft className="w-3.5 h-3.5" strokeWidth={1.75} />
          </button>
          <span className="px-1.5 tabular-nums text-[var(--text-secondary)]">
            {safeIdx + 1} / {doc.pages.length}
          </span>
          <button
            type="button"
            onClick={() => setPageIdx((i) => Math.min(doc.pages.length - 1, i + 1))}
            disabled={safeIdx >= doc.pages.length - 1}
            className="h-7 w-7 flex items-center justify-center rounded-md hover:bg-[var(--bg-hover)] disabled:opacity-40 text-[var(--text-secondary)]"
            title="Next page"
          >
            <ChevronRight className="w-3.5 h-3.5" strokeWidth={1.75} />
          </button>

          {hasMetadata && (
            <button
              type="button"
              onClick={() => setShowSidebar((v) => !v)}
              className={cn(
                "h-7 px-2 flex items-center gap-1 rounded-md hover:bg-[var(--bg-hover)] text-[var(--text-secondary)]",
                showSidebar && "bg-[var(--bg-panel)]"
              )}
              title="Bookmarks and annotations"
            >
              <Bookmark className="w-3.5 h-3.5" strokeWidth={1.75} />
              <span className="tabular-nums">{doc.bookmarks.length + page.annotations.length}</span>
            </button>
          )}

          <button
            type="button"
            onClick={() => setZoom((z) => Math.max(60, z - 10))}
            className="h-7 w-7 flex items-center justify-center rounded-md hover:bg-[var(--bg-hover)] text-[var(--text-secondary)]"
            title="Zoom out"
          >
            <ZoomOut className="w-3.5 h-3.5" strokeWidth={1.75} />
          </button>
          <span className="w-10 text-center tabular-nums text-[var(--text-secondary)]">{zoom}%</span>
          <button
            type="button"
            onClick={() => setZoom((z) => Math.min(180, z + 10))}
            className="h-7 w-7 flex items-center justify-center rounded-md hover:bg-[var(--bg-hover)] text-[var(--text-secondary)]"
            title="Zoom in"
          >
            <ZoomIn className="w-3.5 h-3.5" strokeWidth={1.75} />
          </button>
          <button
            type="button"
            onClick={loadFromDisk}
            disabled={isLoading}
            className="h-7 w-7 flex items-center justify-center rounded-md hover:bg-[var(--bg-hover)] text-[var(--text-secondary)]"
            title="Reload PDF"
          >
            <RefreshCw className={cn("w-3.5 h-3.5", isLoading && "animate-spin")} strokeWidth={1.75} />
          </button>
        </div>
      </div>

      {error && (
        <div className="px-4 py-2 text-xs text-rose-600 bg-rose-50 dark:bg-rose-950/30 border-b border-[var(--border)]">
          {error}
        </div>
      )}

      <div className="flex flex-1 min-h-0 overflow-hidden">
        <div className="flex-1 overflow-auto p-6 flex justify-center">
          <div
            className="relative bg-white text-zinc-900 border border-zinc-200 rounded-sm px-12 py-10 origin-top shrink-0 space-y-3"
            style={{
              width: `${page.widthPt}px`,
              minHeight: `${page.heightPt}px`,
              transform: `scale(${scale})`,
            }}
          >
            {page.watermark && (
              <div className="pointer-events-none select-none absolute inset-0 flex items-center justify-center opacity-15">
                <span className="text-5xl font-bold tracking-widest text-zinc-500 -rotate-45">
                  {page.watermark}
                </span>
              </div>
            )}

            {page.header && (
              <div className="text-[11px] text-zinc-500 border-b border-zinc-200 pb-1.5">
                {page.header}
              </div>
            )}

            {page.elements.length === 0 ? (
              <p className="text-sm text-zinc-400 italic py-12 text-center">
                No extractable elements found on page {safeIdx + 1}.
              </p>
            ) : (
              page.elements.map((el, idx) => {
                if (el.kind === "heading") {
                  return (
                    <h2
                      key={idx}
                      className={cn(
                        "font-bold text-zinc-950",
                        el.level <= 1 ? "text-xl mt-2" : "text-base mt-1.5"
                      )}
                      style={el.color ? { color: el.color } : undefined}
                    >
                      {el.text}
                    </h2>
                  );
                }
                if (el.kind === "table") {
                  return (
                    <div key={idx} className="overflow-x-auto my-2">
                      <table className="w-full border-collapse border border-zinc-300 text-xs">
                        <tbody>
                          {el.rows.map((row, ri) => (
                            <tr
                              key={ri}
                              className={cn(
                                el.hasHeader && ri === 0 ? "bg-zinc-100 font-semibold" : "bg-white"
                              )}
                            >
                              {row.map((cell, ci) => (
                                <td
                                  key={ci}
                                  className="border border-zinc-300 px-2.5 py-1.5 align-top tabular-nums"
                                >
                                  {cell}
                                </td>
                              ))}
                            </tr>
                          ))}
                        </tbody>
                      </table>
                    </div>
                  );
                }
                if (el.kind === "chart") {
                  const maxVal = Math.max(
                    1,
                    ...el.series.flatMap((s) => s.values.map((v) => Math.max(0, v)))
                  );
                  return (
                    <div key={idx} className="border border-zinc-200 rounded p-3 bg-zinc-50 space-y-2">
                      <div className="text-xs font-semibold text-zinc-900">{el.title}</div>
                      {el.series.map((ser, si) => (
                        <div key={si} className="space-y-1">
                          <div className="text-[11px] text-zinc-600">{ser.name}</div>
                          <div className="space-y-1">
                            {ser.values.map((v, vi) => (
                              <div key={vi} className="flex items-center gap-2 text-[11px]">
                                <span className="w-16 truncate text-zinc-500">
                                  {el.categories[vi] || `Item ${vi + 1}`}
                                </span>
                                <div className="flex-1 h-2 bg-zinc-200 rounded-xs overflow-hidden">
                                  <div
                                    className="h-full bg-zinc-800"
                                    style={{ width: `${Math.min(100, (Math.max(0, v) / maxVal) * 100)}%` }}
                                  />
                                </div>
                                <span className="tabular-nums text-zinc-700">{v}</span>
                              </div>
                            ))}
                          </div>
                        </div>
                      ))}
                    </div>
                  );
                }
                if (el.kind === "shape") {
                  return (
                    <div
                      key={idx}
                      className={cn("border", el.shape === "circle" ? "rounded-full" : "rounded-xs")}
                      style={{
                        width: `${Math.min(480, Math.max(24, el.wPt))}px`,
                        height: `${Math.min(200, Math.max(12, el.hPt))}px`,
                        backgroundColor: el.fillColor || "transparent",
                        borderColor: el.strokeColor || "#94a3b8",
                        borderWidth: `${el.lineWidthPt || 1}px`,
                      }}
                    />
                  );
                }
                return (
                  <p
                    key={idx}
                    className={cn(
                      "text-sm leading-relaxed text-zinc-800 whitespace-pre-wrap",
                      el.bold && "font-semibold",
                      el.italic && "italic"
                    )}
                    style={{
                      fontSize: el.fontSizePt ? `${el.fontSizePt}px` : undefined,
                      color: el.color || undefined,
                    }}
                  >
                    {el.text}
                  </p>
                );
              })
            )}

            {page.footer && (
              <div className="text-[11px] text-zinc-500 border-t border-zinc-200 pt-1.5 mt-6">
                {page.footer.replace("{page}", String(safeIdx + 1)).replace("{pages}", String(doc.pages.length))}
              </div>
            )}
          </div>
        </div>

        {showSidebar && hasMetadata && (
          <aside className="w-64 border-l border-[var(--border)] bg-[var(--bg-panel)] overflow-y-auto p-3 space-y-4 text-xs">
            {doc.bookmarks.length > 0 && (
              <div className="space-y-1.5">
                <div className="font-semibold text-[var(--text-primary)] flex items-center gap-1.5">
                  <Bookmark className="w-3.5 h-3.5" strokeWidth={1.75} />
                  <span>Bookmarks</span>
                </div>
                <div className="space-y-1">
                  {doc.bookmarks.map((b, bi) => (
                    <button
                      key={bi}
                      type="button"
                      onClick={() => setPageIdx(Math.max(0, Math.min(doc.pages.length - 1, b.pageIndex)))}
                      className="w-full text-left px-2 py-1 rounded hover:bg-[var(--bg-hover)] text-[var(--text-secondary)] truncate"
                      style={{ paddingLeft: `${Math.max(8, b.level * 10)}px` }}
                    >
                      {b.title}
                    </button>
                  ))}
                </div>
              </div>
            )}

            {page.annotations.length > 0 && (
              <div className="space-y-1.5">
                <div className="font-semibold text-[var(--text-primary)] flex items-center gap-1.5">
                  <MessageSquare className="w-3.5 h-3.5" strokeWidth={1.75} />
                  <span>Annotations</span>
                </div>
                <div className="space-y-1.5">
                  {page.annotations.map((ann, ai) => (
                    <div
                      key={ai}
                      className="p-2 rounded border border-[var(--border)] bg-[var(--bg-card)] space-y-0.5"
                    >
                      {ann.author && (
                        <div className="font-medium text-[var(--text-primary)]">{ann.author}</div>
                      )}
                      <div className="text-[var(--text-secondary)]">{ann.text}</div>
                    </div>
                  ))}
                </div>
              </div>
            )}
          </aside>
        )}
      </div>
    </div>
  );
});
