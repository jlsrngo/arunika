import { memo, type ReactNode, useCallback } from "react";
import { X, Copy, Check, Download, Save, Maximize2, Minimize2, ClipboardCheck, Scale, Presentation } from "lucide-react";
import { cn } from "../../../lib/utils";
import { getFileIcon } from "../../workspace/tree-utils";
import { CenterTab } from "./types";
import { DiffLine } from "./diffUtils";
import { usePanels, setPanel } from "../../../lib/panels";

function getTabIcon(tab: CenterTab): ReactNode {
  const iconClass = "w-3.5 h-3.5 shrink-0 object-contain rounded-xs";
  if (tab.type === "app") {
    switch (tab.fileType) {
      case "wordcraft-app":
        return <img src="/artcraft/wordcraft/wordcraft.png" alt="WordCraft" className={iconClass} />;
      case "gridcraft-app":
        return <img src="/artcraft/gridcraft/gridcraft.png" alt="GridCraft" className={iconClass} />;
      case "pdfcraft-app":
        return <img src="/artcraft/pdfcraft/pdfcraft.png" alt="PdfCraft" className={iconClass} />;
      case "deckcraft-app":
        return <img src="/artcraft/deckcraft/deckcraft.png" alt="DeckCraft" className={iconClass} />;
      case "playbook":
      case "playbook-new":
        return (
          <span className="w-3.5 h-3.5 rounded-xs bg-[#cf6613] flex items-center justify-center shrink-0">
            <ClipboardCheck className="w-2.5 h-2.5 text-white" />
          </span>
        );
      case "playbook-audit":
        return (
          <span className="w-3.5 h-3.5 rounded-xs bg-[#cf6613] flex items-center justify-center shrink-0">
            <Scale className="w-2.5 h-2.5 text-white" />
          </span>
        );
      case "playbook-exec":
        return (
          <span className="w-3.5 h-3.5 rounded-xs bg-[#cf6613] flex items-center justify-center shrink-0">
            <Presentation className="w-2.5 h-2.5 text-white" />
          </span>
        );
    }
  }
  if (tab.type === "canvas") {
    return <img src="/artcraft/canvascraft/canvascraft.svg" alt="CanvasCraft" className={iconClass} />;
  }
  return getFileIcon(tab.path || tab.title);
}

interface CenterTabHeaderProps {
  tabs: CenterTab[];
  activeTabId: string | null;
  activeTab?: CenterTab;
  unsavedTabs: Record<string, boolean>;
  activeDiff: {
    diffLines: DiffLine[];
    addedCount: number;
    deletedCount: number;
  } | null;
  onClearDiff: () => void;
  onSelectTab: (tabId: string) => void;
  onCloseTab: (tabId: string) => void;
  onSave: () => void;
  onCopyContent: () => void;
  onDownloadTxt: () => void;
  isUnsaved: boolean;
  copied: boolean;
}

export const CenterTabHeader = memo(function CenterTabHeader({
  tabs,
  activeTabId,
  activeTab,
  unsavedTabs,
  activeDiff,
  onClearDiff,
  onSelectTab,
  onCloseTab,
  onSave,
  onCopyContent,
  onDownloadTxt,
  isUnsaved,
  copied,
}: CenterTabHeaderProps) {
  const { explorerOpen, chatOpen } = usePanels();
  const isMaximized = !explorerOpen && !chatOpen;
  const toggleMaximize = useCallback(() => {
    if (isMaximized) {
      setPanel("explorer", true);
      setPanel("chat", true);
    } else {
      setPanel("explorer", false);
      setPanel("chat", false);
    }
  }, [isMaximized]);

  if (tabs.length === 0) return null;

  return (
    <div className="h-[35px] bg-[var(--bg-panel)] border-b border-[var(--border-color)] flex items-center justify-between px-0 gap-0 select-none shrink-0 overflow-hidden transition-colors">
      {/* Left: VSCode Rectangular Flush Tabs */}
      <div className="flex items-center h-full overflow-x-auto no-scrollbar min-w-0">
        {tabs.map((tab) => {
          const isActive = tab.id === activeTabId;
          const hasUnsavedChanges = !!unsavedTabs[tab.id];
          return (
            <div
              key={tab.id}
              onClick={() => onSelectTab(tab.id)}
              onAuxClick={(e) => {
                if (e.button === 1) {
                  e.preventDefault();
                  e.stopPropagation();
                  onCloseTab(tab.id);
                }
              }}
              onMouseDown={(e) => {
                if (e.button === 1) {
                  e.preventDefault();
                }
              }}
              className={cn(
                "group h-full flex items-center gap-2 px-3 text-xs font-sans cursor-pointer transition-colors border-r border-[var(--border-color)] select-none shrink-0 relative",
                isActive
                  ? "bg-[var(--bg-card)] text-[var(--text-primary)] border-t-2 border-t-[var(--text-primary)] font-medium"
                  : "bg-[var(--bg-panel)] text-[var(--text-muted)] hover:bg-[var(--bg-hover)] hover:text-[var(--text-primary)] border-t-2 border-t-transparent"
              )}
            >
              {getTabIcon(tab)}
              <span className="truncate whitespace-nowrap max-w-[180px] text-[12px]" title={tab.title}>{tab.title}</span>
              {hasUnsavedChanges ? (
                <span
                  onClick={(e) => {
                    e.stopPropagation();
                    onCloseTab(tab.id);
                  }}
                  className="w-2 h-2 rounded-full bg-[var(--text-primary)] group-hover:hidden group-focus-within:hidden transition-all"
                  title="Unsaved changes"
                />
              ) : null}
              <button
                type="button"
                onClick={(e) => {
                  e.stopPropagation();
                  onCloseTab(tab.id);
                }}
                className={cn(
                  "p-0.5 rounded hover:bg-[var(--bg-hover)] hover:text-[var(--text-primary)] transition-colors cursor-pointer",
                  hasUnsavedChanges
                    ? "hidden group-hover:block group-focus-within:block"
                    : "opacity-0 group-hover:opacity-100 group-focus-within:opacity-100"
                )}
                title="Close (Middle-click)"
              >
                <X className="w-3 h-3 text-[var(--text-muted)] hover:text-[var(--text-primary)]" strokeWidth={1.5} />
              </button>
            </div>
          );
        })}
      </div>

      {/* Right: VSCode Action Icons */}
      {activeTab && (
        <div className="flex items-center gap-1.5 shrink-0 px-2">
          {activeDiff && (
            <span className="text-[11px] text-[var(--text-primary)] bg-[var(--bg-hover)] px-2 py-0.5 rounded border border-[var(--border-strong)] flex items-center gap-1.5 font-mono">
              <span className="w-1.5 h-1.5 rounded-full bg-[var(--text-primary)] animate-pulse" />
              <span>
                +{activeDiff.addedCount} / -{activeDiff.deletedCount}
              </span>
              <button
                type="button"
                onClick={onClearDiff}
                className="ml-0.5 text-[var(--text-muted)] hover:text-[var(--text-primary)] cursor-pointer"
                title="Dismiss highlight"
              >
                <X className="w-2.5 h-2.5" />
              </button>
            </span>
          )}

          {isUnsaved && (
            <button
              type="button"
              onClick={onSave}
              className="flex items-center gap-1 px-2.5 py-1 rounded bg-[var(--text-primary)] hover:opacity-90 text-[var(--bg-card)] font-medium font-sans text-[11px] transition-all cursor-pointer"
              title="Save Changes (Ctrl+S)"
            >
              <Save className="w-3 h-3" />
              <span>Save</span>
            </button>
          )}

          {activeTab.type !== "app" && (
            <button
              type="button"
              onClick={onCopyContent}
              className="p-1.5 rounded text-[var(--text-muted)] hover:text-[var(--text-primary)] hover:bg-[var(--bg-hover)] transition-colors cursor-pointer"
              title="Copy Content"
            >
              {copied ? <Check className="w-3.5 h-3.5 text-[var(--text-primary)]" /> : <Copy className="w-3.5 h-3.5" />}
            </button>
          )}

          {activeTab.type === "canvas" && (
            <button
              type="button"
              onClick={onDownloadTxt}
              className="p-1.5 rounded text-[var(--text-muted)] hover:text-[var(--text-primary)] hover:bg-[var(--bg-hover)] transition-colors cursor-pointer"
              title="Download File"
            >
              <Download className="w-3.5 h-3.5" />
            </button>
          )}

          <button
            type="button"
            onClick={toggleMaximize}
            className="p-1.5 rounded text-[var(--text-muted)] hover:text-[var(--text-primary)] hover:bg-[var(--bg-hover)] transition-colors cursor-pointer"
            title={isMaximized ? "Restore side panels" : "Maximize center workspace (Full width)"}
          >
            {isMaximized ? (
              <Minimize2 className="w-3.5 h-3.5" strokeWidth={1.5} />
            ) : (
              <Maximize2 className="w-3.5 h-3.5" strokeWidth={1.5} />
            )}
          </button>
        </div>
      )}
    </div>
  );
});
