import { memo, useCallback, useEffect, useMemo, useState } from "react";
import {
  ChevronLeft,
  ChevronRight,
  FileDown,
  Presentation,
  RefreshCw,
  StickyNote,
  ZoomIn,
  ZoomOut,
} from "lucide-react";
import { apiFetch } from "../../../lib/api";
import { cn } from "../../../lib/utils";
import { DeckDocumentView, parseDeckFromText, parseDeckMapJson } from "./deckModel";

export interface DeckViewerProps {
  content: string;
  filePath?: string;
  activeFolder?: string;
  title: string;
}

export const DeckViewer = memo(function DeckViewer({
  content,
  filePath,
  activeFolder,
  title,
}: DeckViewerProps) {
  const [zoom, setZoom] = useState(100);
  const [activeSlideIdx, setActiveSlideIdx] = useState(0);
  const [showNotes, setShowNotes] = useState(true);
  const [isLoading, setIsLoading] = useState(false);
  const [isExportingPdf, setIsExportingPdf] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [parsedDoc, setParsedDoc] = useState<DeckDocumentView | null>(null);

  const resolvedFilePath = useMemo(() => {
    if (!filePath) return undefined;
    return activeFolder && !/^[a-zA-Z]:[\\/]/.test(filePath) && !filePath.startsWith("/")
      ? `${activeFolder.replace(/[\\/]+$/, "")}/${filePath}`
      : filePath;
  }, [activeFolder, filePath]);

  const loadFromDisk = useCallback(async () => {
    if (!resolvedFilePath || !resolvedFilePath.toLowerCase().endsWith(".pptx")) return;
    setIsLoading(true);
    setError(null);
    try {
      const res = await apiFetch("/api/desktop/parse-deck", {
        method: "POST",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify({ filePath: resolvedFilePath }),
      });
      const json = await res.json();
      if (!res.ok || json.error) {
        setError(String(json.error || "Failed to parse presentation"));
      } else if (json.data) {
        setParsedDoc(parseDeckMapJson(json.data, title));
        setActiveSlideIdx(0);
      }
    } catch (e) {
      setError(e instanceof Error ? e.message : "Failed to parse presentation");
    } finally {
      setIsLoading(false);
    }
  }, [resolvedFilePath, title]);

  useEffect(() => {
    if (resolvedFilePath && resolvedFilePath.toLowerCase().endsWith(".pptx")) {
      loadFromDisk();
    } else {
      setParsedDoc(null);
    }
  }, [resolvedFilePath, loadFromDisk]);

  const handleExportPdf = useCallback(async () => {
    if (!resolvedFilePath || !resolvedFilePath.toLowerCase().endsWith(".pptx") || isExportingPdf) return;
    setIsExportingPdf(true);
    setError(null);
    try {
      const res = await apiFetch("/api/desktop/export-deck-pdf", {
        method: "POST",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify({ filePath: resolvedFilePath, layout: "slides" }),
      });
      if (!res.ok) {
        const json = await res.json().catch(() => null);
        setError(String(json?.error || "Failed to export presentation to PDF"));
        return;
      }
      const blob = await res.blob();
      const url = URL.createObjectURL(blob);
      const link = document.createElement("a");
      link.href = url;
      const baseName = (title || "presentation").replace(/\.(pptx|ppt|odp)$/i, "");
      link.download = `${baseName}.pdf`;
      document.body.appendChild(link);
      link.click();
      link.remove();
      URL.revokeObjectURL(url);
    } catch (e) {
      setError(e instanceof Error ? e.message : "Failed to export presentation to PDF");
    } finally {
      setIsExportingPdf(false);
    }
  }, [resolvedFilePath, isExportingPdf, title]);

  const doc = useMemo(
    () => parsedDoc || parseDeckFromText(content, title),
    [parsedDoc, content, title]
  );

  const safeIdx = Math.min(activeSlideIdx, Math.max(0, doc.slides.length - 1));
  const slide = doc.slides[safeIdx];
  const slideW = doc.aspect === "standard4x3" ? 720 : 960;
  const slideH = 540;
  const scale = zoom / 100;

  return (
    <div className="flex flex-col h-full w-full bg-[var(--bg-app)] select-text">
      <div className="flex items-center justify-between px-3 h-10 bg-[var(--bg-header)] border-b border-[var(--border)] text-xs">
        <div className="flex items-center gap-2 text-[var(--text-primary)] font-medium min-w-0 truncate">
          <Presentation className="w-4 h-4 shrink-0 text-[var(--text-secondary)]" strokeWidth={1.75} />
          <span className="truncate">{doc.title || title}</span>
          <span className="px-1.5 py-0.5 rounded bg-[var(--bg-panel)] border border-[var(--border)] text-[11px] text-[var(--text-muted)] shrink-0">
            Viewer
          </span>
        </div>
        <div className="flex items-center gap-1 shrink-0">
          <button
            type="button"
            onClick={() => setActiveSlideIdx((i) => Math.max(0, i - 1))}
            disabled={safeIdx === 0}
            className="h-7 w-7 flex items-center justify-center rounded-md hover:bg-[var(--bg-hover)] text-[var(--text-secondary)] disabled:opacity-40"
            title="Previous slide"
          >
            <ChevronLeft className="w-3.5 h-3.5" strokeWidth={1.75} />
          </button>
          <span className="px-1.5 tabular-nums text-[var(--text-secondary)]">
            {doc.slides.length > 0 ? `${safeIdx + 1} / ${doc.slides.length}` : "0 / 0"}
          </span>
          <button
            type="button"
            onClick={() => setActiveSlideIdx((i) => Math.min(doc.slides.length - 1, i + 1))}
            disabled={safeIdx >= doc.slides.length - 1}
            className="h-7 w-7 flex items-center justify-center rounded-md hover:bg-[var(--bg-hover)] text-[var(--text-secondary)] disabled:opacity-40"
            title="Next slide"
          >
            <ChevronRight className="w-3.5 h-3.5" strokeWidth={1.75} />
          </button>
          <button
            type="button"
            onClick={() => setShowNotes((v) => !v)}
            className="h-7 px-2 flex items-center gap-1 rounded-md hover:bg-[var(--bg-hover)] text-[var(--text-secondary)]"
            title="Toggle speaker notes"
          >
            <StickyNote className="w-3.5 h-3.5" strokeWidth={1.75} />
          </button>
          <button
            type="button"
            onClick={() => setZoom((z) => Math.max(50, z - 10))}
            className="h-7 w-7 flex items-center justify-center rounded-md hover:bg-[var(--bg-hover)] text-[var(--text-secondary)]"
            title="Zoom out"
          >
            <ZoomOut className="w-3.5 h-3.5" strokeWidth={1.75} />
          </button>
          <span className="w-10 text-center tabular-nums text-[var(--text-secondary)]">{zoom}%</span>
          <button
            type="button"
            onClick={() => setZoom((z) => Math.min(150, z + 10))}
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
            title="Reload presentation"
          >
            <RefreshCw className={cn("w-3.5 h-3.5", isLoading && "animate-spin")} strokeWidth={1.75} />
          </button>
          {filePath && filePath.toLowerCase().endsWith(".pptx") && (
            <button
              type="button"
              onClick={handleExportPdf}
              disabled={isExportingPdf}
              className="h-7 px-2 flex items-center gap-1 rounded-md hover:bg-[var(--bg-hover)] text-[var(--text-secondary)] disabled:opacity-40"
              title="Export slides to PDF"
            >
              <FileDown className="w-3.5 h-3.5" strokeWidth={1.75} />
              <span>PDF</span>
            </button>
          )}
        </div>
      </div>

      {error && (
        <div className="px-4 py-2 text-xs bg-rose-500/10 text-rose-500 border-b border-[var(--border)]">
          {error}
        </div>
      )}

      <div className="flex flex-1 min-h-0 overflow-hidden">
        <div className="w-44 shrink-0 border-r border-[var(--border)] bg-[var(--bg-panel)] overflow-y-auto p-2 space-y-2">
          {doc.slides.map((s, idx) => (
            <button
              key={idx}
              type="button"
              onClick={() => setActiveSlideIdx(idx)}
              className={cn(
                "w-full text-left p-2 rounded border text-xs transition-colors",
                idx === safeIdx
                  ? "border-[var(--accent)] bg-[var(--bg-active)] text-[var(--text-primary)]"
                  : "border-[var(--border)] bg-[var(--bg-card)] text-[var(--text-secondary)] hover:bg-[var(--bg-hover)]"
              )}
            >
              <div className="flex items-center justify-between text-[10px] text-[var(--text-muted)] mb-1">
                <span className="tabular-nums">Slide {idx + 1}</span>
                {s.hidden && <span>Hidden</span>}
              </div>
              <div className="font-medium truncate">{s.title || "Untitled"}</div>
            </button>
          ))}
        </div>

        <div className="flex-1 flex flex-col min-w-0 overflow-auto p-6 items-center">
          {slide && (
            <div
              className="relative border border-zinc-300 bg-white text-zinc-900 overflow-hidden shrink-0"
              style={{
                width: `${slideW * scale}px`,
                height: `${slideH * scale}px`,
                backgroundColor: slide.backgroundColor || doc.themeBg,
              }}
            >
              <div
                className="origin-top-left relative"
                style={{
                  width: `${slideW}px`,
                  height: `${slideH}px`,
                  transform: `scale(${scale})`,
                }}
              >
                {slide.title && (
                  <div
                    className="absolute font-semibold tracking-tight"
                    style={{ left: 48, top: 28, width: slideW - 96, color: doc.themePrimary }}
                  >
                    <div className="text-[28px] leading-tight">{slide.title}</div>
                    {slide.subtitle && (
                      <div className="text-[16px] font-normal text-zinc-500 mt-1">
                        {slide.subtitle}
                      </div>
                    )}
                  </div>
                )}

                {slide.elements.map((el, ei) => {
                  if (el.kind === "text_box") {
                    return (
                      <div
                        key={ei}
                        className={cn(
                          "absolute overflow-hidden text-sm leading-relaxed",
                          el.align === "center"
                            ? "text-center"
                            : el.align === "right"
                            ? "text-right"
                            : "text-left"
                        )}
                        style={{
                          left: el.xPt,
                          top: el.yPt,
                          width: el.wPt,
                          height: el.hPt,
                          backgroundColor: el.fillColor,
                          color: doc.themeText,
                        }}
                      >
                        {el.paragraphs.map((p, pi) => (
                          <div key={pi} className={cn("mb-1.5", el.bullet && "flex gap-2")}>
                            {el.bullet && <span className="select-none text-zinc-500">•</span>}
                            <div>
                              {p.map((r, ri) => (
                                <span
                                  key={ri}
                                  className={cn(
                                    r.bold && "font-semibold",
                                    r.italic && "italic",
                                    r.underline && "underline"
                                  )}
                                  style={{
                                    color: r.color,
                                    fontSize: r.fontSizePt ? `${r.fontSizePt}pt` : undefined,
                                  }}
                                >
                                  {r.text}
                                </span>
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
                        key={ei}
                        className={cn(
                          "absolute flex items-center justify-center text-sm p-2",
                          el.shape === "ellipse"
                            ? "rounded-full"
                            : el.shape === "round_rect"
                            ? "rounded-lg"
                            : "rounded-none"
                        )}
                        style={{
                          left: el.xPt,
                          top: el.yPt,
                          width: el.wPt,
                          height: el.hPt,
                          backgroundColor: el.fillColor || "#E2E8F0",
                          border: el.lineColor ? `1.5px solid ${el.lineColor}` : "1px solid #CBD5E1",
                        }}
                      >
                        {el.text}
                      </div>
                    );
                  }
                  if (el.kind === "table") {
                    return (
                      <div
                        key={ei}
                        className="absolute overflow-auto"
                        style={{ left: el.xPt, top: el.yPt, width: el.wPt, height: el.hPt }}
                      >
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
                                    className="border border-zinc-300 px-2.5 py-1.5 tabular-nums"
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
                  if (el.kind === "image") {
                    const b64 = doc.mediaBase64[el.mediaId];
                    const ext = el.mediaId.split(".").pop()?.toLowerCase() || "png";
                    const mime =
                      ext === "jpg" || ext === "jpeg"
                        ? "image/jpeg"
                        : ext === "svg"
                        ? "image/svg+xml"
                        : "image/png";
                    return (
                      <div
                        key={ei}
                        className="absolute overflow-hidden"
                        style={{ left: el.xPt, top: el.yPt, width: el.wPt, height: el.hPt }}
                      >
                        {b64 ? (
                          <img
                            src={`data:${mime};base64,${b64}`}
                            alt={el.alt || el.mediaId}
                            className="w-full h-full object-contain"
                          />
                        ) : (
                          <div className="w-full h-full border border-dashed border-zinc-300 flex items-center justify-center text-xs text-zinc-500">
                            {el.alt || el.mediaId}
                          </div>
                        )}
                      </div>
                    );
                  }
                  if (el.kind === "chart") {
                    const palette = ["#2563EB", "#0EA5E9", "#10B981", "#F59E0B", "#EF4444", "#8B5CF6"];
                    const allVals = el.series.flatMap((s) => s.values);
                    const maxVal = Math.max(1, ...allVals);
                    const isPie = el.chartKind === "pie" || el.chartKind === "doughnut" || el.chartKind === "sunburst";
                    const isLine = el.chartKind === "line" || el.chartKind === "line_markers" || el.chartKind === "stacked_line" || el.chartKind === "area" || el.chartKind === "stacked_area";
                    const cats = el.categories && el.categories.length > 0 ? el.categories : (el.series[0]?.values.map((_, i) => String(i + 1)) ?? []);
                    const vw = 320;
                    const vh = 170;
                    return (
                      <div
                        key={ei}
                        className="absolute border border-zinc-300 bg-white p-2.5 text-xs flex flex-col"
                        style={{ left: el.xPt, top: el.yPt, width: el.wPt, height: el.hPt }}
                      >
                        <div className="font-semibold text-zinc-900 mb-1 truncate">
                          {el.chartTitle}
                        </div>
                        <div className="flex-1 min-h-0">
                          <svg viewBox={`0 0 ${vw} ${vh}`} className="w-full h-full">
                            {isPie ? (
                              (() => {
                                const vals = el.series[0]?.values ?? [];
                                const total = Math.max(1e-6, vals.reduce((a, b) => a + Math.max(0, b), 0));
                                let acc = 0;
                                const cx = vw / 2;
                                const cy = vh / 2;
                                const r = 64;
                                return (
                                  <g>
                                    {vals.map((v, vi) => {
                                      const frac = Math.max(0, v) / total;
                                      const a0 = acc * Math.PI * 2 - Math.PI / 2;
                                      acc += frac;
                                      const a1 = acc * Math.PI * 2 - Math.PI / 2;
                                      const large = frac > 0.5 ? 1 : 0;
                                      const x0 = cx + r * Math.cos(a0);
                                      const y0 = cy + r * Math.sin(a0);
                                      const x1 = cx + r * Math.cos(a1);
                                      const y1 = cy + r * Math.sin(a1);
                                      const d = `M ${cx} ${cy} L ${x0} ${y0} A ${r} ${r} 0 ${large} 1 ${x1} ${y1} Z`;
                                      return <path key={vi} d={d} fill={palette[vi % palette.length]} />;
                                    })}
                                    {el.chartKind === "doughnut" && <circle cx={cx} cy={cy} r={30} fill="#FFFFFF" />}
                                  </g>
                                );
                              })()
                            ) : isLine ? (
                              <g>
                                <line x1={28} y1={10} x2={28} y2={140} stroke="#CBD5E1" />
                                <line x1={28} y1={140} x2={308} y2={140} stroke="#CBD5E1" />
                                {el.series.map((sr, si) => {
                                  const pts = sr.values
                                    .map((v, vi) => {
                                      const x = 36 + (vi * 260) / Math.max(1, sr.values.length - 1);
                                      const y = 136 - (v / maxVal) * 116;
                                      return `${x},${y}`;
                                    })
                                    .join(" ");
                                  return (
                                    <polyline
                                      key={si}
                                      fill="none"
                                      stroke={palette[si % palette.length]}
                                      strokeWidth={2}
                                      points={pts}
                                    />
                                  );
                                })}
                              </g>
                            ) : (
                              <g>
                                <line x1={28} y1={10} x2={28} y2={140} stroke="#CBD5E1" />
                                <line x1={28} y1={140} x2={308} y2={140} stroke="#CBD5E1" />
                                {cats.map((cat, ci) => {
                                  const groupW = 270 / Math.max(1, cats.length);
                                  const barW = Math.max(6, (groupW - 8) / Math.max(1, el.series.length));
                                  return (
                                    <g key={ci}>
                                      {el.series.map((sr, si) => {
                                        const v = sr.values[ci] ?? 0;
                                        const bh = Math.max(2, (v / maxVal) * 120);
                                        const bx = 34 + ci * groupW + si * barW;
                                        const by = 140 - bh;
                                        return (
                                          <rect
                                            key={si}
                                            x={bx}
                                            y={by}
                                            width={barW - 1}
                                            height={bh}
                                            fill={palette[si % palette.length]}
                                          />
                                        );
                                      })}
                                      <text
                                        x={34 + ci * groupW + groupW / 2 - 4}
                                        y={156}
                                        fontSize={9}
                                        fill="#64748B"
                                        textAnchor="middle"
                                      >
                                        {cat.slice(0, 8)}
                                      </text>
                                    </g>
                                  );
                                })}
                              </g>
                            )}
                          </svg>
                        </div>
                      </div>
                    );
                  }
                  if (el.kind === "smart_art") {
                    return (
                      <div
                        key={ei}
                        className="absolute border border-blue-200 bg-blue-50/70 p-3 flex items-center gap-2 overflow-hidden"
                        style={{ left: el.xPt, top: el.yPt, width: el.wPt, height: el.hPt }}
                      >
                        {el.items.map((item, ii) => (
                          <div key={ii} className="flex items-center gap-2 flex-1 min-w-0">
                            <div className="flex-1 bg-white border border-blue-300 px-2.5 py-2 text-xs font-medium text-zinc-800 text-center truncate">
                              {item}
                            </div>
                            {ii < el.items.length - 1 && (
                              <span className="text-blue-500 text-xs font-bold select-none">→</span>
                            )}
                          </div>
                        ))}
                      </div>
                    );
                  }
                  if (el.kind === "media") {
                    return (
                      <div
                        key={ei}
                        className="absolute border border-zinc-300 bg-zinc-100 flex items-center justify-center text-xs text-zinc-700 font-medium"
                        style={{ left: el.xPt, top: el.yPt, width: el.wPt, height: el.hPt }}
                      >
                        [{el.mediaKind.toUpperCase()}] {el.label}
                      </div>
                    );
                  }
                  return null;
                })}
              </div>
            </div>
          )}

          {showNotes && slide?.notes && (
            <div className="mt-4 w-full max-w-[960px] p-3 rounded border border-[var(--border)] bg-[var(--bg-panel)] text-xs text-[var(--text-secondary)]">
              <div className="text-[11px] font-medium text-[var(--text-muted)] mb-1">
                Speaker Notes
              </div>
              <div className="whitespace-pre-wrap">{slide.notes}</div>
            </div>
          )}
        </div>
      </div>

      <div className="flex items-center justify-between px-3 h-7 bg-[var(--bg-header)] border-t border-[var(--border)] text-[11px] text-[var(--text-muted)]">
        <span className="tabular-nums">
          {doc.slides.length} slides · {doc.aspect === "standard4x3" ? "4:3" : "16:9"}
        </span>
        <span>Deck Viewer</span>
      </div>
    </div>
  );
});
