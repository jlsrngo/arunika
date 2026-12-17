import { lazy, Suspense, useEffect } from "react";
import { useLocation } from "react-router-dom";
import { cn } from "../../lib/utils";
import { UnifiedWorkstationPage } from "../../pages/UnifiedWorkstationPage";
import { AppHeader } from "./AppHeader";
import { AppFooter } from "./AppFooter";
import { useAppNetworkStatus } from "./hooks/useAppNetworkStatus";
import { useActiveFolderSync } from "./hooks/useActiveFolderSync";

const KnowledgePage = lazy(() =>
  import("../../pages/KnowledgePage").then((m) => ({ default: m.KnowledgePage }))
);
const HistoryPage = lazy(() =>
  import("../../pages/HistoryPage").then((m) => ({ default: m.HistoryPage }))
);
const SettingsPage = lazy(() =>
  import("../../pages/SettingsPage").then((m) => ({ default: m.SettingsPage }))
);
const TasksBoardPage = lazy(() =>
  import("../../pages/TasksBoardPage").then((m) => ({ default: m.TasksBoardPage }))
);

export function AppLayout() {
  const location = useLocation();
  const { isOnline } = useAppNetworkStatus();
  const {
    activeFolder,
    handleOpenFolder,
    handleCloseFolder,
  } = useActiveFolderSync();

  useEffect(() => {
    const raf1 = requestAnimationFrame(() => {
      requestAnimationFrame(() => {
        console.info("[ARUNAKI_UI_PAINTED]");
      });
    });
    return () => cancelAnimationFrame(raf1);
  }, []);

  const isWorkstationRoute =
    location.pathname === "/" || location.pathname.startsWith("/workspace");

  return (
    <div className="flex flex-col h-screen w-screen overflow-hidden bg-[var(--bg-app)] text-[var(--text-primary)] select-none">
      <AppHeader
        activeFolder={activeFolder}
        onOpenFolder={handleOpenFolder}
        onCloseFolder={handleCloseFolder}
      />

      <main className="flex-1 min-h-0 w-full overflow-hidden flex flex-col relative bg-[var(--bg-app)]">
        <div
          className={cn(
            "w-full h-full flex flex-col flex-1",
            !isWorkstationRoute && "hidden"
          )}
        >
          <UnifiedWorkstationPage />
        </div>

        <Suspense fallback={<div className="w-full h-full flex-1 bg-[var(--bg-app)]" />}>
          {location.pathname === "/tasks" && (
            <div className="w-full h-full flex flex-col flex-1 animate-in fade-in duration-100">
              <TasksBoardPage />
            </div>
          )}
          {location.pathname === "/knowledge" && (
            <div className="w-full h-full flex flex-col flex-1 animate-in fade-in duration-100">
              <KnowledgePage />
            </div>
          )}
          {location.pathname === "/history" && (
            <div className="w-full h-full flex flex-col flex-1 animate-in fade-in duration-100">
              <HistoryPage />
            </div>
          )}
          {location.pathname === "/settings" && (
            <div className="w-full h-full flex flex-col flex-1 animate-in fade-in duration-100">
              <SettingsPage />
            </div>
          )}
        </Suspense>
      </main>

      <AppFooter
        activeFolder={activeFolder}
        isOnline={isOnline}
        onOpenFolder={handleOpenFolder}
      />
    </div>
  );
}
