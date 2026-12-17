import { memo, useCallback } from "react";
import { useNavigate, useLocation } from "react-router-dom";
import {
  MessageSquare,
  Kanban,
  BookOpen,
  History,
  Settings,
  Folder,
  Wifi,
  WifiOff,
} from "lucide-react";
import { cn } from "../../lib/utils";
import { useI18n } from "../../lib/i18n";

interface AppFooterProps {
  activeFolder: string;
  isOnline: boolean;
  onOpenFolder?: () => void;
}

export const AppFooter = memo(function AppFooter({
  activeFolder,
  isOnline,
  onOpenFolder,
}: AppFooterProps) {
  const navigate = useNavigate();
  const location = useLocation();
  const { t } = useI18n();

  const navItems = [
    { label: t("navWorkstation", "Workstation"), path: "/", icon: MessageSquare },
    { label: t("navTasks", "Tasks"), path: "/tasks", icon: Kanban },
    { label: t("navKnowledge", "Knowledge"), path: "/knowledge", icon: BookOpen },
    { label: t("navHistory", "History"), path: "/history", icon: History },
    { label: t("navSettings", "Settings"), path: "/settings", icon: Settings },
  ];

  const handleNavigateWorkstation = useCallback(() => {
    const savedFolder = localStorage.getItem("arunika_active_folder") || "";
    const savedChatId = savedFolder
      ? localStorage.getItem(`arunika_active_chat_id_${savedFolder}`) || ""
      : localStorage.getItem("arunika_active_chat_id") || "";
    const params = new URLSearchParams();
    if (savedFolder) params.set("folder", savedFolder);
    if (savedChatId) params.set("chatId", savedChatId);
    const query = params.toString();
    navigate(query ? `/?${query}` : "/");
  }, [navigate]);

  return (
    <footer className="h-12 bg-[var(--bg-header)] px-4 flex items-center justify-between shrink-0 border-t border-[var(--border-color)] transition-colors duration-150 text-xs">
      <div className="flex items-center gap-2 min-w-0 max-w-[280px] sm:max-w-[380px]">
        <button
          type="button"
          onClick={onOpenFolder}
          title={
            activeFolder
              ? `Active Folder: ${activeFolder} (Click to switch)`
              : `${t("noFolderOpened", "No folder opened")} (${t("openFolder", "Open Folder...")})`
          }
          className="flex items-center gap-2 px-2.5 py-1 rounded-xl truncate max-w-full transition-all cursor-pointer bg-[var(--bg-card)] border border-[var(--border-color)] text-[var(--text-muted)] hover:border-[var(--border-strong)] hover:text-[var(--text-primary)]"
        >
          <Folder className="w-3.5 h-3.5 shrink-0 text-[var(--text-muted)]" />
          <span className="text-[11px] truncate text-[var(--text-primary)]">
            {activeFolder
              ? activeFolder.split(/[\\/]/).filter(Boolean).pop() || activeFolder
              : t("noFolderOpened", "No folder opened")}
          </span>
        </button>
      </div>

      <div className="flex items-center gap-1.5 p-1 rounded-full bg-[var(--bg-card)] border border-[var(--border-strong)]">
        {navItems.map((item) => {
          const Icon = item.icon;
          const isActive =
            item.path === "/"
              ? location.pathname === "/" || location.pathname.startsWith("/workspace")
              : location.pathname === item.path;
          return (
            <button
              key={item.path}
              type="button"
              onClick={() => {
                if (item.path === "/") {
                  handleNavigateWorkstation();
                } else {
                  navigate(item.path);
                }
              }}
              title={item.label}
              className={cn(
                "flex items-center gap-2 px-3.5 py-1.5 rounded-full text-xs transition-all cursor-pointer",
                isActive
                  ? "bg-[var(--bg-hover)] text-[var(--text-primary)] border border-[var(--border-strong)] font-medium"
                  : "text-[var(--text-muted)] hover:text-[var(--text-primary)] hover:bg-[var(--bg-hover)] font-medium"
              )}
            >
              <Icon className="w-3.5 h-3.5" strokeWidth={1.75} />
              <span className="leading-none">{item.label}</span>
            </button>
          );
        })}
      </div>

      <div className="flex items-center gap-2 min-w-0 max-w-[280px] sm:max-w-[340px] justify-end">
        <div
          className={cn(
            "flex items-center gap-1.5 px-2.5 py-1 rounded-xl text-[11px] transition-all select-none",
            isOnline
              ? "bg-[var(--bg-card)] border border-[var(--border-strong)] text-[var(--text-primary)]"
              : "bg-rose-600 border border-rose-600 text-white font-medium"
          )}
          title={
            isOnline
              ? t("networkConnected", "Computer is connected to the network")
              : t("networkOffline", "Computer is offline")
          }
        >
          {isOnline ? (
            <Wifi className="w-3.5 h-3.5 shrink-0 text-[var(--text-primary)]" />
          ) : (
            <WifiOff className="w-3.5 h-3.5 text-white shrink-0" />
          )}
          <span
            className={cn(
              "text-[11px]",
              isOnline ? "text-[var(--text-primary)]" : "text-white"
            )}
          >
            {isOnline ? t("online", "Online") : t("offline", "Offline")}
          </span>
        </div>
      </div>
    </footer>
  );
});
