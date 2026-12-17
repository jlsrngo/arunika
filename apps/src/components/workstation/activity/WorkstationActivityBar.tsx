import { memo } from "react";
import { Files, GitBranch, Search, ClipboardCheck } from "lucide-react";
import { cn } from "../../../lib/utils";
import { useI18n } from "../../../lib/i18n";

export type SidebarView = "explorer" | "source-control" | "search" | "sop";

interface WorkstationActivityBarProps {
  activeView: SidebarView;
  isCollapsed: boolean;
  onSelectView: (view: SidebarView) => void;
  changesCount?: number;
}

export const WorkstationActivityBar = memo(function WorkstationActivityBar({
  activeView,
  isCollapsed,
  onSelectView,
  changesCount = 0,
}: WorkstationActivityBarProps) {
  const { t } = useI18n();
  const isTabActive = (view: SidebarView) => !isCollapsed && activeView === view;

  return (
    <aside
      className="w-12 h-full bg-[var(--bg-app)] border-r border-[var(--border-color)] flex flex-col justify-between shrink-0 select-none z-10"
      aria-label="Activity Bar"
    >
      <div className="flex flex-col items-center py-2 gap-1.5 w-full">
        <button
          type="button"
          onClick={() => onSelectView("explorer")}
          className={cn(
            "w-9 h-9 rounded-lg flex items-center justify-center transition-all cursor-pointer relative group",
            isTabActive("explorer")
              ? "text-[var(--text-primary)] bg-[var(--bg-hover)]"
              : "text-[var(--text-muted)] hover:text-[var(--text-primary)] hover:bg-[var(--bg-hover)]/60"
          )}
          title="Explorer"
          aria-label="Explorer"
        >
          {isTabActive("explorer") && (
            <span className="absolute left-0 top-2 bottom-2 w-0.5 bg-[var(--text-primary)] rounded-r" />
          )}
          <Files className="w-4 h-4 stroke-[1.8]" />
        </button>

        <button
          type="button"
          onClick={() => onSelectView("source-control")}
          className={cn(
            "w-9 h-9 rounded-lg flex items-center justify-center transition-all cursor-pointer relative group",
            isTabActive("source-control")
              ? "text-[var(--text-primary)] bg-[var(--bg-hover)]"
              : "text-[var(--text-muted)] hover:text-[var(--text-primary)] hover:bg-[var(--bg-hover)]/60"
          )}
          title={t("documentChanges", "Document Changes")}
          aria-label={t("documentChanges", "Document Changes")}
        >
          {isTabActive("source-control") && (
            <span className="absolute left-0 top-2 bottom-2 w-0.5 bg-[var(--text-primary)] rounded-r" />
          )}
          <GitBranch className="w-4 h-4 stroke-[1.8]" />
          {changesCount > 0 && (
            <span className="absolute -top-1 -right-1 min-w-[17px] h-[17px] px-0.5 rounded-full text-[10px] font-bold leading-none flex items-center justify-center text-center pointer-events-none select-none bg-[#0078d4] text-white">
              <span className="inline-block transform -translate-y-[0.5px]">
                {changesCount > 99 ? "99+" : changesCount}
              </span>
            </span>
          )}
        </button>

        <button
          type="button"
          onClick={() => onSelectView("search")}
          className={cn(
            "w-9 h-9 rounded-lg flex items-center justify-center transition-all cursor-pointer relative group",
            isTabActive("search")
              ? "text-[var(--text-primary)] bg-[var(--bg-hover)]"
              : "text-[var(--text-muted)] hover:text-[var(--text-primary)] hover:bg-[var(--bg-hover)]/60"
          )}
          title="Search"
          aria-label="Search"
        >
          {isTabActive("search") && (
            <span className="absolute left-0 top-2 bottom-2 w-0.5 bg-[var(--text-primary)] rounded-r" />
          )}
          <Search className="w-4 h-4 stroke-[1.8]" />
        </button>

        <button
          type="button"
          onClick={() => onSelectView("sop")}
          className={cn(
            "w-9 h-9 rounded-lg flex items-center justify-center transition-all cursor-pointer relative group",
            isTabActive("sop")
              ? "text-[var(--text-primary)] bg-[var(--bg-hover)]"
              : "text-[var(--text-muted)] hover:text-[var(--text-primary)] hover:bg-[var(--bg-hover)]/60"
          )}
          title={t("sopPlaybooks", "SOP Playbooks")}
          aria-label={t("sopPlaybooks", "SOP Playbooks")}
        >
          {isTabActive("sop") && (
            <span className="absolute left-0 top-2 bottom-2 w-0.5 bg-[var(--text-primary)] rounded-r" />
          )}
          <ClipboardCheck className="w-4 h-4 stroke-[1.8]" />
        </button>
      </div>
    </aside>
  );
});
