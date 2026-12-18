import { memo, useCallback, useEffect, useMemo, useState } from "react";
import { FileText, RefreshCw, ZoomIn, ZoomOut, MessageSquare } from "lucide-react";
import { apiFetch } from "../../../lib/api";
import { cn } from "../../../lib/utils";
import {
  WordDocumentView,
  WordRunView,
  parseWordFromText,
  parseWordMapJson,
} from "./wordModel";

export interface WordViewerProps {
  content: string;
  filePath?: string;
  activeFolder?: string;
  title: string;
}

function renderRuns(runs: WordRunView[] | undefined, fallbackText: string) {
  if (!runs || runs.length === 0) {
    return fallbackText;
  }
  return runs.map((r, idx) => {
    const style: React.CSSProperties = {};
    if (r.color) style.color = r.color.startsWith("#") ? r.color : `#${r.color}`;
    if (r.highlight) style.backgroundColor = r.highlight;
    const cls = cn(
      r.bold && "font-semibold",
      r.italic && "italic",
      r.underline && "underline",
      r.strike && "line-through",
      r.hyperlink && "text-blue-600 underline",
      r.revisionKind === "insert" && "bg-emerald-100 text-emerald-900 underline",
      r.revisionKind === "delete" && "bg-rose-100 text-rose-800 line-through"
    );
    if (r.hyperlink) {
      return (
        <a
          key={idx}
          href={r.hyperlink}
          target="_blank"
          rel="noreferrer"
          className={cls}
          style={style}
        >
          {r.text}
        </a>
      );
    }
    return (
      <span key={idx} className={cls} style={style}>
        {r.text}
      </span>
    );
  });
}

export const WordViewer = memo(function WordViewer({
  content,
  filePath,
  activeFolder,
  title,
}: WordViewerProps) {
  const [zoom, setZoom] = useState(100);
  const [isLoading, setIsLoading] = useState(false);
  const [showNotes, setShowNotes] = useState(false);
  const [diskDoc, setDiskDoc] = useState<WordDocumentView | null>(null);

  const resolvedFilePath = useMemo(() => {
    if (filePath) {
      if (filePath.includes(":") || filePath.startsWith("/") || filePath.startsWith("\\")) {
        return filePath;
      }
      return activeFolder
        ? `${activeFolder.replace(/[\\/]+$/, "")}\\${filePath.replace(/^[\\/]+/, "")}`
        : filePath;
    }
    return activeFolder && title
      ? `${activeFolder.replace(/[\\/]+$/, "")}\\${title}`
      : undefined;
  }, [filePath, activeFolder, title]);

  const loadFromDisk = useCallback(async () => {
    if (!resolvedFilePath || !/\.(docx|doc)$/i.test(resolvedFilePath)) {
      setDiskDoc(null);
      return;
    }
    setIsLoading(true);
    try {
      const res = await apiFetch("/api/desktop/parse-word", {
        method: "POST",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify({ filePath: resolvedFilePath }),
      });
      if (res.ok) {
        const payload = await res.json();
        if (payload?.success && payload?.data) {
          setDiskDoc(parseWordMapJson(payload.data, title));
        }
      }
    } catch {
      void 0;
    } finally {
      setIsLoading(false);
    }
  }, [resolvedFilePath, title]);

  useEffect(() => {
    loadFromDisk();
  }, [loadFromDisk]);

  const doc = useMemo(() => {
    if (diskDoc) return diskDoc;
    return parseWordFromText(content || "", title || "Document");
  }, [diskDoc, content, title]);

  const scale = zoom / 100;

  return (
    <div className="flex flex-col h-full w-full bg-[var(--bg-app)] select-text">
      <div className="flex items-center justify-between px-3 h-10 bg-[var(--bg-header)] border-b border-[var(--border)] text-xs">
        <div className="flex items-center gap-2 text-[var(--text-primary)] font-medium min-w-0 truncate">
          <FileText className="w-4 h-4 shrink-0 text-[var(--text-secondary)]" strokeWidth={1.75} />
          <span className="truncate">{doc.title || title}</span>
          <span className="px-1.5 py-0.5 rounded bg-[var(--bg-panel)] border border-[var(--border)] text-[11px] text-[var(--text-muted)] shrink-0">
            Viewer
          </span>
        </div>
        <div className="flex items-center gap-1 shrink-0">
          {(doc.comments.length > 0 || doc.footnotes.length > 0) && (
            <button
              type="button"
              onClick={() => setShowNotes((v) => !v)}
              className="flex items-center gap-1 h-7 px-2 rounded-md hover:bg-[var(--bg-hover)] text-[var(--text-secondary)] focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-[var(--accent)]/60"
            >
              <MessageSquare className="w-3.5 h-3.5" strokeWidth={1.75} />
              <span className="tabular-nums">{doc.comments.length + doc.footnotes.length}</span>
            </button>
          )}
          <button
            type="button"
            onClick={() => setZoom((z) => Math.max(60, z - 10))}
            className="h-7 w-7 flex items-center justify-center rounded-md hover:bg-[var(--bg-hover)] text-[var(--text-secondary)] focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-[var(--accent)]/60"
            title="Zoom out"
          >
            <ZoomOut className="w-3.5 h-3.5" strokeWidth={1.75} />
          </button>
          <span className="w-10 text-center tabular-nums text-[var(--text-secondary)]">
            {zoom}%
          </span>
          <button
            type="button"
            onClick={() => setZoom((z) => Math.min(160, z + 10))}
            className="h-7 w-7 flex items-center justify-center rounded-md hover:bg-[var(--bg-hover)] text-[var(--text-secondary)] focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-[var(--accent)]/60"
            title="Zoom in"
          >
            <ZoomIn className="w-3.5 h-3.5" strokeWidth={1.75} />
          </button>
          <button
            type="button"
            onClick={loadFromDisk}
            disabled={isLoading}
            className="h-7 w-7 flex items-center justify-center rounded-md hover:bg-[var(--bg-hover)] text-[var(--text-secondary)] focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-[var(--accent)]/60"
            title="Reload document"
          >
            <RefreshCw className={cn("w-3.5 h-3.5", isLoading && "animate-spin")} strokeWidth={1.75} />
          </button>
        </div>
      </div>

      <div className="flex-1 overflow-auto p-6 flex justify-center">
        <div
          className="relative bg-white text-zinc-900 border border-zinc-200 rounded-sm w-full max-w-[794px] min-h-[1040px] px-14 py-12 origin-top"
          style={{ transform: `scale(${scale})` }}
        >
          {doc.watermark && (
            <div className="pointer-events-none select-none absolute inset-0 flex items-center justify-center opacity-15">
              <span className="text-6xl font-bold tracking-widest text-zinc-500 -rotate-45">
                {doc.watermark}
              </span>
            </div>
          )}
          {doc.headerText && (
            <div className="text-right text-xs text-zinc-400 border-b border-zinc-100 pb-2 mb-6">
              {doc.headerText}
            </div>
          )}

          {doc.blocks.length === 0 ? (
            <div className="text-sm text-zinc-400 italic py-12 text-center">
              Empty document. Use word_ir to author or edit this .docx file.
            </div>
          ) : (
            <div className="space-y-3">
              {doc.blocks.map((block, idx) => {
                if (block.kind === "page_break") {
                  return (
                    <div
                      key={idx}
                      className="my-6 border-t-2 border-dashed border-zinc-300 text-center text-[10px] text-zinc-400 pt-1"
                    >
                      Page Break
                    </div>
                  );
                }
                if (block.kind === "toc") {
                  const headings = doc.blocks.filter(
                    (b): b is Extract<WordDocumentView["blocks"][number], { kind: "heading" }> =>
                      b.kind === "heading"
                  );
                  return (
                    <div
                      key={idx}
                      className="my-3 border border-zinc-200 bg-zinc-50 rounded px-3 py-2 text-xs text-zinc-700"
                    >
                      <div className="font-semibold text-zinc-900 mb-1">{block.title}</div>
                      {headings.length === 0 ? (
                        <div className="text-zinc-400">No headings found</div>
                      ) : (
                        <ul className="space-y-0.5">
                          {headings.map((h, hi) => (
                            <li
                              key={hi}
                              style={{ paddingLeft: `${(h.level - 1) * 12}px` }}
                              className="text-zinc-600"
                            >
                              {h.text}
                            </li>
                          ))}
                        </ul>
                      )}
                    </div>
                  );
                }
                if (block.kind === "image") {
                  const b64 = doc.mediaBase64?.[block.mediaId];
                  const mime = block.mediaId.toLowerCase().endsWith(".jpg") ? "image/jpeg" : "image/png";
                  return (
                    <div key={idx} className="my-3">
                      {b64 ? (
                        <img
                          src={`data:${mime};base64,${b64}`}
                          alt={block.alt || block.mediaId}
                          style={{ width: `${block.widthPt}pt`, height: `${block.heightPt}pt` }}
                          className="object-contain border border-zinc-200 rounded-sm"
                        />
                      ) : (
                        <div className="text-xs text-zinc-400 border border-zinc-200 rounded px-2 py-1 inline-block">
                          [Image: {block.alt || block.mediaId}]
                        </div>
                      )}
                    </div>
                  );
                }
                if (block.kind === "heading") {
                  const sizeCls =
                    block.level <= 1
                      ? "text-2xl font-bold text-zinc-950 mt-4 mb-2"
                      : block.level === 2
                      ? "text-xl font-semibold text-zinc-900 mt-3 mb-1.5"
                      : "text-base font-semibold text-zinc-800 mt-2 mb-1";
                  return (
                    <div key={idx} className={sizeCls}>
                      {renderRuns(block.runs, block.text)}
                    </div>
                  );
                }
                if (block.kind === "table") {
                  return (
                    <div key={idx} className="overflow-x-auto my-3">
                      <table className="w-full border-collapse border border-zinc-300 text-sm">
                        <tbody>
                          {block.rows.map((row, ri) => (
                            <tr
                              key={ri}
                              className={cn(
                                block.hasHeader && ri === 0
                                  ? "bg-zinc-100 font-semibold"
                                  : ri % 2 === 1
                                  ? "bg-zinc-50/60"
                                  : "bg-white"
                              )}
                            >
                              {row.map((cell, ci) => {
                                const meta = block.cellGrid?.[ri]?.[ci];
                                if (meta?.vMerge === "continue") return null;
                                let rowSpan = 1;
                                if (meta?.vMerge === "restart" && block.cellGrid) {
                                  for (let rj = ri + 1; rj < block.cellGrid.length; rj++) {
                                    if (block.cellGrid[rj]?.[ci]?.vMerge === "continue") {
                                      rowSpan += 1;
                                    } else {
                                      break;
                                    }
                                  }
                                }
                                const cellStyle: React.CSSProperties = {};
                                if (meta?.shading) {
                                  cellStyle.backgroundColor = meta.shading.startsWith("#")
                                    ? meta.shading
                                    : `#${meta.shading}`;
                                }
                                return (
                                  <td
                                    key={ci}
                                    colSpan={meta?.span}
                                    rowSpan={rowSpan > 1 ? rowSpan : undefined}
                                    style={cellStyle}
                                    className="border border-zinc-300 px-3 py-1.5 align-top tabular-nums"
                                  >
                                    {cell}
                                  </td>
                                );
                              })}
                            </tr>
                          ))}
                        </tbody>
                      </table>
                    </div>
                  );
                }
                const alignCls =
                  block.align === "center"
                    ? "text-center"
                    : block.align === "right"
                    ? "text-right"
                    : block.align === "justify"
                    ? "text-justify"
                    : "text-left";
                const paraStyle: React.CSSProperties = {};
                if (block.shading) {
                  paraStyle.backgroundColor = block.shading.startsWith("#")
                    ? block.shading
                    : `#${block.shading}`;
                  paraStyle.padding = "4px 8px";
                }
                if (block.indentLeftPt) paraStyle.marginLeft = `${block.indentLeftPt}pt`;
                if (block.indentFirstPt) paraStyle.textIndent = `${block.indentFirstPt}pt`;
                if (block.spaceBeforePt) paraStyle.marginTop = `${block.spaceBeforePt}pt`;
                if (block.spaceAfterPt) paraStyle.marginBottom = `${block.spaceAfterPt}pt`;
                if (block.lineSpacing) paraStyle.lineHeight = block.lineSpacing;
                if (block.listKind) {
                  return (
                    <div
                      key={idx}
                      className={cn("text-sm leading-relaxed flex gap-2", alignCls, block.borderBottom && "border-b border-zinc-300 pb-1")}
                      style={{ ...paraStyle, paddingLeft: `${(block.listLevel || 0) * 16 + 12}px` }}
                    >
                      <span className="text-zinc-500 select-none">
                        {block.listKind === "bullet" ? "•" : "▪"}
                      </span>
                      <span>{renderRuns(block.runs, block.text)}</span>
                    </div>
                  );
                }
                return (
                  <p
                    key={idx}
                    style={paraStyle}
                    className={cn("text-sm leading-relaxed text-zinc-800", alignCls, block.borderBottom && "border-b border-zinc-300 pb-1")}
                  >
                    {renderRuns(block.runs, block.text)}
                  </p>
                );
              })}
            </div>
          )}

          {(doc.footerText || doc.pageNumbers) && (
            <div className="text-center text-xs text-zinc-400 border-t border-zinc-100 pt-3 mt-10">
              {doc.footerText}
              {doc.footerText && doc.pageNumbers ? "  |  " : ""}
              {doc.pageNumbers ? "Page 1" : ""}
            </div>
          )}

          {showNotes && (doc.comments.length > 0 || doc.footnotes.length > 0) && (
            <div className="mt-8 pt-4 border-t border-zinc-200 space-y-2 text-xs text-zinc-600">
              {doc.comments.map((c) => (
                <div key={`c-${c.id}`} className="bg-amber-50 border border-amber-200 rounded px-2.5 py-1.5">
                  <span className="font-semibold">{c.author}:</span> {c.text}
                </div>
              ))}
              {doc.footnotes.map((f) => (
                <div key={`f-${f.id}`} className="text-zinc-500">
                  <span className="font-semibold">[{f.id}]</span> {f.text}
                </div>
              ))}
            </div>
          )}
        </div>
      </div>

      <div className="flex items-center justify-between px-3 h-7 bg-[var(--bg-header)] border-t border-[var(--border)] text-[11px] text-[var(--text-muted)]">
        <span className="tabular-nums">
          {doc.blocks.length} blocks · {doc.wordCount} words · {doc.charCount} chars
        </span>
        <span>A4 Viewer</span>
      </div>
    </div>
  );
});
