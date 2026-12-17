import { useState, useEffect, useCallback } from "react";
import { useNavigate } from "react-router-dom";
import { toast } from "sonner";
import { triggerKnowledgeSync, triggerKnowledgeSyncIfStale } from "../../../lib/knowledgeSync";
import { tauriPickFolder } from "../../../lib/api";

export function useActiveFolderSync() {
  const navigate = useNavigate();

  const [activeFolder, setActiveFolder] = useState<string>(() => {
    return localStorage.getItem("arunika_active_folder") || "";
  });

  useEffect(() => {
    function loadActiveFolder() {
      setActiveFolder(localStorage.getItem("arunika_active_folder") || "");
    }

    window.addEventListener("arunika-folder-change", loadActiveFolder);
    window.addEventListener("storage", loadActiveFolder);
    return () => {
      window.removeEventListener("arunika-folder-change", loadActiveFolder);
      window.removeEventListener("storage", loadActiveFolder);
    };
  }, []);

  useEffect(() => {
    if (!activeFolder) return;
    const timer = setTimeout(() => {
      triggerKnowledgeSync(activeFolder);
    }, 2500);
    return () => clearTimeout(timer);
  }, [activeFolder]);

  useEffect(() => {
    if (!activeFolder) return;

    const interval = setInterval(() => {
      triggerKnowledgeSync(activeFolder);
    }, 30 * 60 * 1000);

    const handleFocus = () => {
      triggerKnowledgeSyncIfStale(15 * 60 * 1000, activeFolder);
    };
    window.addEventListener("focus", handleFocus);

    return () => {
      clearInterval(interval);
      window.removeEventListener("focus", handleFocus);
    };
  }, [activeFolder]);

  const handleOpenFolder = useCallback(async () => {
    try {
      const selectedPath = await tauriPickFolder();
      if (selectedPath) {
        localStorage.setItem("arunika_active_folder", selectedPath);
        setActiveFolder(selectedPath);

        const folderChatId =
          localStorage.getItem(`arunika_active_chat_id_${selectedPath}`) || "";
        if (folderChatId) {
          localStorage.setItem("arunika_active_chat_id", folderChatId);
        } else {
          localStorage.removeItem("arunika_active_chat_id");
        }

        window.dispatchEvent(new Event("arunika-folder-change"));
        window.dispatchEvent(new Event("arunika-session-change"));

        const params = new URLSearchParams();
        params.set("folder", selectedPath);
        if (folderChatId) params.set("chatId", folderChatId);
        navigate(`/?${params.toString()}`);
      }
    } catch (err) {
      console.error("[useActiveFolderSync] Open folder error:", err);
    }
  }, [navigate]);

  const handleCloseFolder = useCallback(() => {
    localStorage.removeItem("arunika_active_folder");
    localStorage.removeItem("arunika_active_chat_id");
    setActiveFolder("");
    window.dispatchEvent(new Event("arunika-folder-change"));
    window.dispatchEvent(new Event("arunika-session-change"));
    navigate("/");
    toast.info("Folder closed. Agent is now in sandbox mode.");
  }, [navigate]);

  return {
    activeFolder,
    setActiveFolder,
    handleOpenFolder,
    handleCloseFolder,
  };
}
