import { useState, useEffect, useRef, useCallback, useMemo } from "react";
import { useSearchParams } from "react-router-dom";
import { toast } from "sonner";
import { engineFetch, getSession, listSessions } from "../../../lib/engine";

export interface WorkspaceFolder {
  id: string;
  name: string;
  rootPath: string;
  status: string;
}

interface UseWorkstationSessionOptions {
  isWorkstationRoute: boolean;
}

export function useWorkstationSession({ isWorkstationRoute }: UseWorkstationSessionOptions) {
  const [searchParams, setSearchParams] = useSearchParams();
  const urlChatId = searchParams.get("chatId") || "";

  const [activeFolder, setActiveFolder] = useState<string>(() => {
    return (
      searchParams.get("folder") ||
      localStorage.getItem("arunika_active_folder") ||
      ""
    );
  });

  const activeFolderName = useMemo(() => {
    if (!activeFolder) return "";
    return activeFolder.split(/[\\/]/).filter(Boolean).pop() || activeFolder;
  }, [activeFolder]);

  const activeWorkspace = useMemo<WorkspaceFolder | null>(
    () =>
      activeFolder
        ? { id: "active-folder", name: activeFolderName, rootPath: activeFolder, status: "ready" }
        : null,
    [activeFolder, activeFolderName]
  );

  const [activeChatId, setActiveChatId] = useState<string>(() => {
    if (urlChatId && urlChatId.startsWith("ses_")) return urlChatId;
    const initialFolder =
      searchParams.get("folder") || localStorage.getItem("arunika_active_folder") || "";
    if (initialFolder) {
      const folderChat = localStorage.getItem(`arunika_active_chat_id_${initialFolder}`) || "";
      if (folderChat.startsWith("ses_")) return folderChat;
      return "";
    }
    const globalChat = localStorage.getItem("arunika_active_chat_id") || "";
    return globalChat.startsWith("ses_") ? globalChat : "";
  });

  useEffect(() => {
    if (!activeFolder || activeChatId) return;
    let isCancelled = false;
    listSessions({ directory: activeFolder, limit: 1 })
      .then((sessions) => {
        if (isCancelled || !sessions || sessions.length === 0) return;
        const latest = sessions[0];
        if (latest && latest.id && latest.id.startsWith("ses_")) {
          setActiveChatId(latest.id);
          localStorage.setItem("arunika_active_chat_id", latest.id);
          localStorage.setItem(`arunika_active_chat_id_${activeFolder}`, latest.id);
        }
      })
      .catch(() => { });
    return () => {
      isCancelled = true;
    };
  }, [activeFolder, activeChatId]);

  useEffect(() => {
    if (!activeChatId || !activeFolder) return;
    let isCancelled = false;
    getSession(activeChatId)
      .then((sess) => {
        if (isCancelled) return;
        const sessDir = (
          sess?.directory ||
          (sess as any)?.location?.directory ||
          ""
        )
          .toLowerCase()
          .replace(/\\/g, "/")
          .replace(/\/+/g, "/");
        const curDir = activeFolder.toLowerCase().replace(/\\/g, "/").replace(/\/+/g, "/");
        if (sessDir && curDir && sessDir !== curDir) {
          console.warn(
            `[useWorkstationSession] Isolation mismatch: Session ${activeChatId} (${sessDir}) does not belong to active folder (${curDir}). Resetting.`
          );
          setActiveChatId("");
          localStorage.removeItem("arunika_active_chat_id");
        }
      })
      .catch(() => { });
    return () => {
      isCancelled = true;
    };
  }, [activeChatId, activeFolder]);

  const activeFolderRef = useRef(activeFolder);
  activeFolderRef.current = activeFolder;
  const activeChatIdRef = useRef(activeChatId);
  activeChatIdRef.current = activeChatId;

  const isUpdatingUrlFromStateRef = useRef(false);

  const openFolder = useCallback(
    (folderPath: string, preferredChatId?: string) => {
      const cleanPath = (folderPath || "").trim();
      if (!cleanPath) return;

      activeFolderRef.current = cleanPath;
      setActiveFolder(cleanPath);
      localStorage.setItem("arunika_active_folder", cleanPath);

      const savedFolderSession =
        localStorage.getItem(`arunika_active_chat_id_${cleanPath}`) || "";
      const nextChatId =
        preferredChatId && preferredChatId.startsWith("ses_")
          ? preferredChatId
          : savedFolderSession.startsWith("ses_")
            ? savedFolderSession
            : "";

      activeChatIdRef.current = nextChatId;
      setActiveChatId(nextChatId);
      if (nextChatId) {
        localStorage.setItem("arunika_active_chat_id", nextChatId);
        localStorage.setItem(`arunika_active_chat_id_${cleanPath}`, nextChatId);
      } else {
        localStorage.removeItem("arunika_active_chat_id");
      }

      isUpdatingUrlFromStateRef.current = true;
      setSearchParams(
        (prev) => {
          const next = new URLSearchParams(prev);
          next.set("folder", cleanPath);
          if (nextChatId) {
            next.set("chatId", nextChatId);
          } else {
            next.delete("chatId");
          }
          if (next.has("openFolder")) {
            next.delete("openFolder");
          }
          return next;
        },
        { replace: true }
      );

      window.dispatchEvent(new Event("arunika-folder-change"));
      window.dispatchEvent(new Event("arunika-session-change"));
    },
    [setSearchParams]
  );

  useEffect(() => {
    if (!isWorkstationRoute) return;

    if (activeFolder) {
      localStorage.setItem("arunika_active_folder", activeFolder);
    }

    if (activeChatId && activeChatId.startsWith("ses_")) {
      localStorage.setItem("arunika_active_chat_id", activeChatId);
      if (activeFolder) {
        localStorage.setItem(`arunika_active_chat_id_${activeFolder}`, activeChatId);
        engineFetch("/api/messaging/active-session", {
          method: "POST",
          headers: { "Content-Type": "application/json" },
          body: JSON.stringify({ sessionID: activeChatId, directory: activeFolder }),
        }).catch(() => { });
      }
    } else {
      localStorage.removeItem("arunika_active_chat_id");
      if (activeFolder) {
        localStorage.removeItem(`arunika_active_chat_id_${activeFolder}`);
      }
    }

    const currentUrlFolder = searchParams.get("folder") || searchParams.get("openFolder") || "";
    const currentUrlChatId = searchParams.get("chatId") || "";

    if (currentUrlFolder && currentUrlFolder !== activeFolder) {
      return;
    }

    const targetFolder = activeFolder || "";
    const targetChatId = activeChatId && activeChatId.startsWith("ses_") ? activeChatId : "";

    if (currentUrlFolder === targetFolder && currentUrlChatId === targetChatId) {
      return;
    }

    isUpdatingUrlFromStateRef.current = true;
    setSearchParams(
      (prev) => {
        const next = new URLSearchParams(prev);
        if (targetFolder) next.set("folder", targetFolder);
        else next.delete("folder");

        if (targetChatId) next.set("chatId", targetChatId);
        else next.delete("chatId");

        if (next.has("openFolder")) next.delete("openFolder");

        if (next.toString() === prev.toString()) return prev;
        return next;
      },
      { replace: true }
    );
  }, [isWorkstationRoute, activeFolder, activeChatId, searchParams, setSearchParams]);

  useEffect(() => {
    if (!isWorkstationRoute) return;
    if (isUpdatingUrlFromStateRef.current) {
      isUpdatingUrlFromStateRef.current = false;
      return;
    }

    const targetFolder = searchParams.get("folder") || searchParams.get("openFolder") || "";
    const targetChatId = searchParams.get("chatId") || "";

    if (targetFolder && targetFolder !== activeFolderRef.current) {
      openFolder(targetFolder, targetChatId);
    } else if (targetChatId !== activeChatIdRef.current) {
      if (!targetChatId || targetChatId.startsWith("ses_")) {
        activeChatIdRef.current = targetChatId;
        setActiveChatId(targetChatId);
      }
    }
  }, [isWorkstationRoute, searchParams, openFolder]);

  useEffect(() => {
    function handleFolderChange() {
      const saved = localStorage.getItem("arunika_active_folder") || "";
      if (saved && saved !== activeFolderRef.current) {
        const savedSession = localStorage.getItem("arunika_active_chat_id") || "";
        openFolder(saved, savedSession);
      }
    }
    function handleSessionChange() {
      const saved = localStorage.getItem("arunika_active_chat_id") || "";
      if (saved !== activeChatIdRef.current && (!saved || saved.startsWith("ses_"))) {
        activeChatIdRef.current = saved;
        setActiveChatId(saved);
      }
    }
    window.addEventListener("arunika-folder-change", handleFolderChange);
    window.addEventListener("arunika-session-change", handleSessionChange);
    return () => {
      window.removeEventListener("arunika-folder-change", handleFolderChange);
      window.removeEventListener("arunika-session-change", handleSessionChange);
    };
  }, [openFolder]);

  const handleCloseFolderAction = useCallback(() => {
    localStorage.removeItem("arunika_active_folder");
    localStorage.removeItem("arunika_active_chat_id");
    activeFolderRef.current = "";
    activeChatIdRef.current = "";
    setActiveFolder("");
    setActiveChatId("");
    isUpdatingUrlFromStateRef.current = true;
    setSearchParams(
      (prev) => {
        const next = new URLSearchParams(prev);
        next.delete("folder");
        next.delete("chatId");
        next.delete("openFolder");
        return next;
      },
      { replace: true }
    );
    window.dispatchEvent(new Event("arunika-folder-change"));
    window.dispatchEvent(new Event("arunika-session-change"));
    toast.info("Folder closed. Agent is now in sandbox mode.");
  }, [setSearchParams]);

  const handleSelectSessionAction = useCallback((chatId: string) => {
    setActiveChatId(chatId);
  }, []);

  return {
    activeFolder,
    setActiveFolder,
    activeFolderName,
    activeWorkspace,
    activeChatId,
    setActiveChatId,
    openFolder,
    handleCloseFolderAction,
    handleSelectSessionAction,
  };
}
