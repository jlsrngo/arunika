import { useState, useEffect, useRef, useCallback } from "react";
import { toast } from "sonner";
import { apiFetch } from "../../../lib/api";
import { useI18n } from "../../../lib/i18n";
import { sendDesktopNotification } from "../../../lib/notifications";
import {
  TaskItem,
  TaskViewMode,
  getTodayString,
  getTomorrowString,
  reconcileTasksRollover,
  buildGoogleCalendarUrl,
  openExternalUrl,
} from "../taskTypes";

export function useTasksBoard() {
  const { t, language } = useI18n();
  const isIndonesian = language === "id";

  const [activeFolder, setActiveFolder] = useState<string>(() => {
    return localStorage.getItem("arunaki_active_folder") || "";
  });

  const [tasks, setTasks] = useState<TaskItem[]>([]);
  const [isLoading, setIsLoading] = useState(false);
  const [searchQuery, setSearchQuery] = useState("");
  const [projectFiles, setProjectFiles] = useState<string[]>([]);
  const [viewMode, setViewMode] = useState<TaskViewMode>("all");

  const [isModalOpen, setIsModalOpen] = useState(false);
  const [isHistoryModalOpen, setIsHistoryModalOpen] = useState(false);
  const [editingTask, setEditingTask] = useState<TaskItem | null>(null);
  const [initialColumn, setInitialColumn] = useState<TaskItem["columnId"]>("today");

  const [isSendingTelegram, setIsSendingTelegram] = useState<string | null>(null);
  const [draggedTaskId, setDraggedTaskId] = useState<string | null>(null);

  const tasksRef = useRef<TaskItem[]>([]);
  tasksRef.current = tasks;

  useEffect(() => {
    const handleFolderChange = (e: any) => {
      const folder = e?.detail?.folder || localStorage.getItem("arunaki_active_folder") || "";
      setActiveFolder(folder);
    };
    window.addEventListener("arunaki-folder-change", handleFolderChange);
    return () => window.removeEventListener("arunaki-folder-change", handleFolderChange);
  }, []);

  const saveTasks = useCallback(async (newTasks: TaskItem[]) => {
    setTasks(newTasks);

    if (activeFolder) {
      localStorage.setItem(`arunaki_tasks_${activeFolder}`, JSON.stringify(newTasks));
    } else {
      localStorage.setItem("arunaki_offline_tasks", JSON.stringify(newTasks));
      return;
    }

    try {
      const res = await apiFetch("/api/tasks", {
        method: "POST",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify({
          directory: activeFolder,
          tasks: newTasks,
        }),
      });
      if (res.ok) {
        const data = await res.json();
        if (Array.isArray(data?.tasks)) {
          setTasks(data.tasks);
        }
      }
    } catch (err) {
      console.error("[TasksBoard] Failed to save tasks via engine::tasks:", err);
    }
  }, [activeFolder]);

  const loadProjectFiles = useCallback(async () => {
    if (!activeFolder) {
      setProjectFiles([]);
      return;
    }
    try {
      const res = await apiFetch("/api/desktop/folder-tree", {
        method: "POST",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify({ folderPath: activeFolder }),
      });
      const data = await res.json();
      if (data?.files && Array.isArray(data.files)) {
        setProjectFiles(data.files);
      } else if (data?.tree?.children) {
        const fileNames: string[] = [];
        const traverse = (node: any) => {
          if (node.type === "file") {
            fileNames.push(node.name);
          }
          if (node.children) {
            node.children.forEach(traverse);
          }
        };
        traverse(data.tree);
        setProjectFiles(fileNames);
      }
    } catch {
      setProjectFiles([]);
    }
  }, [activeFolder]);

  const loadTasks = useCallback(async () => {
    if (!activeFolder) {
      const savedOffline = localStorage.getItem("arunaki_offline_tasks");
      if (savedOffline) {
        try {
          const parsed = JSON.parse(savedOffline);
          if (Array.isArray(parsed)) {
            const { updated, hasChanges } = reconcileTasksRollover(parsed);
            setTasks(updated);
            if (hasChanges) {
              localStorage.setItem("arunaki_offline_tasks", JSON.stringify(updated));
            }
          }
        } catch {
          setTasks([]);
        }
      }
      return;
    }

    setIsLoading(true);
    try {
      const res = await apiFetch(
        `/api/tasks?directory=${encodeURIComponent(activeFolder)}`
      );

      if (res.ok) {
        const data = await res.json();
        if (Array.isArray(data?.tasks) && data.tasks.length > 0) {
          setTasks(data.tasks);
          localStorage.setItem(
            `arunaki_tasks_${activeFolder}`,
            JSON.stringify(data.tasks)
          );
          return;
        }
      }

      const local = localStorage.getItem(`arunaki_tasks_${activeFolder}`);
      if (local) {
        try {
          const parsed = JSON.parse(local);
          if (Array.isArray(parsed)) {
            const { updated } = reconcileTasksRollover(parsed);
            setTasks(updated);
            if (updated.length > 0) {
              void saveTasks(updated);
            }
            return;
          }
        } catch {
          setTasks([]);
        }
      } else {
        setTasks([]);
      }
    } catch (err) {
      console.warn("[TasksBoard] Failed to read tasks from engine::tasks:", err);
      setTasks([]);
    } finally {
      setIsLoading(false);
    }
  }, [activeFolder, saveTasks]);

  const syncToGoogleCalendar = useCallback((task: TaskItem) => {
    try {
      const gcalUrl = task.gcalUrl || buildGoogleCalendarUrl(task);
      openExternalUrl(gcalUrl);
      toast.success(isIndonesian ? `Membuka Google Calendar untuk '${task.title}'` : `Opening Google Calendar for '${task.title}'`);
    } catch (err: any) {
      toast.error(`Gagal menghubungkan ke Google Calendar: ${err.message || err}`);
    }
  }, [isIndonesian]);

  const sendTelegramReminder = useCallback(async (task: TaskItem, isManual = false) => {
    setIsSendingTelegram(task.id);
    const toastId = isManual ? toast.loading(`${isIndonesian ? "Mengirim agenda" : "Dispatching agenda"} '${task.title}'...`) : null;

    try {
      const dateLabel = task.targetDate === getTodayString()
        ? t("taskToday", "Today")
        : task.targetDate === getTomorrowString()
        ? t("taskTomorrow", "Tomorrow")
        : task.targetDate;

      const priorityLabel = task.priority === "high"
        ? t("taskPriorityHigh", "High Urgency")
        : task.priority === "medium"
        ? t("taskPriorityMedium", "Medium Priority")
        : t("taskPriorityNormal", "Normal");

      const subtaskLines = (task.subtasks || [])
        .map((st) => `  ${st.completed ? "✓" : "○"} ${st.title}`)
        .join("\n");

      const messageDetails = [
        `*${isIndonesian ? "Waktu Pelaksanaan" : "Scheduled Time"}:* ${dateLabel}${task.reminderTime ? ` (${task.reminderTime} WIB)` : ""}`,
        `*${isIndonesian ? "Tingkat Prioritas" : "Priority Level"}:* ${priorityLabel}`,
        task.attachedFile ? `*${isIndonesian ? "Dokumen Terkait" : "Attached Document"}:* \`${task.attachedFile}\`` : "",
        task.description ? `*${isIndonesian ? "Instruksi Kerja" : "Work Instructions"}:*\n${task.description}` : "",
        subtaskLines ? `*${isIndonesian ? "Daftar Subtugas" : "Subtasks"}:*\n${subtaskLines}` : "",
      ].filter(Boolean).join("\n\n");

      const alertTitle = isIndonesian
        ? `Agenda Operasional: ${task.title}`
        : `Operational Agenda: ${task.title}`;

      const res = await apiFetch("/api/telegram/dispatch", {
        method: "POST",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify({
          directory: activeFolder,
          workspace_dir: activeFolder,
          type: "alert",
          kind: "alert",
          severity: task.priority === "high" ? "HIGH" : "NORMAL",
          title: alertTitle,
          details: messageDetails,
          content: messageDetails,
          summary_markdown: messageDetails,
        }),
      });

      const resJson = await res.json().catch(() => ({}));
      if (!res.ok) {
        throw new Error(resJson?.error || `HTTP ${res.status}`);
      }

      const delivered = resJson?.delivered_live ?? resJson?.record?.delivered_live ?? true;
      const deliveryStatus = resJson?.delivery_status || resJson?.record?.delivery_status || "";

      if (delivered === false) {
        console.warn("[TasksBoard] Telegram not delivered live:", deliveryStatus);
        if (isManual && toastId) {
          toast.error(
            isIndonesian
              ? `Gagal terkirim ke Telegram: ${deliveryStatus}. Pastikan Anda sudah klik Start di bot Telegram dan mengisi ID numerik di Settings.`
              : `Telegram dispatch notice: ${deliveryStatus}. Ensure you started the bot and entered your numeric ID.`,
            { id: toastId, duration: 6000 }
          );
        }
        return;
      }

      const nowIso = new Date().toISOString();
      const updated = tasksRef.current.map((tItem) =>
        tItem.id === task.id ? { ...tItem, notifiedAt: nowIso } : tItem
      );
      await saveTasks(updated);

      if (isManual && toastId) {
        toast.success(
          isIndonesian
            ? `Pemberitahuan agenda '${task.title}' terkirim ke Telegram HP!`
            : `Agenda reminder '${task.title}' dispatched to Telegram!`,
          { id: toastId }
        );
      }
    } catch (err: any) {
      console.warn("[TasksBoard] Telegram dispatch error:", err);
      if (isManual && toastId) {
        toast.error(`Telegram alert error: ${err?.message || err}. Pastikan Bot Token sudah disetting di Settings.`, { id: toastId });
      }
    } finally {
      setIsSendingTelegram(null);
    }
  }, [activeFolder, isIndonesian, saveTasks, t]);

  useEffect(() => {
    const interval = setInterval(() => {
      const now = new Date();
      const currentTasks = tasksRef.current;

      const { updated, hasChanges } = reconcileTasksRollover(currentTasks);
      if (hasChanges) {
        void saveTasks(updated);
      }

      for (const task of updated) {
        if (!task.telegramReminderEnabled) continue;
        if (task.columnId === "done") continue;
        if (task.notifiedAt) continue;

        if (task.targetDate && task.reminderTime) {
          const [hours, minutes] = task.reminderTime.split(":").map(Number);
          const taskDate = new Date(`${task.targetDate}T${String(hours || 0).padStart(2, "0")}:${String(minutes || 0).padStart(2, "0")}:00`);

          if (!isNaN(taskDate.getTime()) && now >= taskDate) {
            const dateLabel = task.targetDate === getTodayString()
              ? t("taskToday", "Today")
              : task.targetDate === getTomorrowString()
              ? t("taskTomorrow", "Tomorrow")
              : task.targetDate;

            void sendDesktopNotification(
              t("tasksBoardTitle", "Operational Agenda & Task Board"),
              `${task.title} (${dateLabel}${task.reminderTime ? ` — ${task.reminderTime}` : ""})`
            );
            void sendTelegramReminder(task, false);
          }
        }
      }
    }, 20000);

    return () => clearInterval(interval);
  }, [saveTasks, sendTelegramReminder, t]);

  useEffect(() => {
    void loadTasks();
    void loadProjectFiles();
  }, [loadTasks, loadProjectFiles]);

  useEffect(() => {
    const handleReload = () => {
      void loadTasks();
    };
    const handleEngineEvent = (e: any) => {
      if (e?.detail?.type === "tasks.updated") {
        void loadTasks();
      }
    };
    window.addEventListener("arunaki-tasks-updated", handleReload);
    window.addEventListener("arunaki-event", handleEngineEvent);
    return () => {
      window.removeEventListener("arunaki-tasks-updated", handleReload);
      window.removeEventListener("arunaki-event", handleEngineEvent);
    };
  }, [loadTasks]);

  const draggedTaskIdRef = useRef<string | null>(null);
  draggedTaskIdRef.current = draggedTaskId;

  const openNewTaskModal = useCallback((col: TaskItem["columnId"] = "today") => {
    setEditingTask(null);
    setInitialColumn(col);
    setIsModalOpen(true);
  }, []);

  const openEditTaskModal = useCallback((task: TaskItem) => {
    setEditingTask(task);
    setIsModalOpen(true);
  }, []);

  const handleDeleteTask = useCallback(async (id: string) => {
    const updated = tasksRef.current.filter((tItem) => tItem.id !== id);
    await saveTasks(updated);
    toast.success(isIndonesian ? "Agenda dihapus" : "Task deleted");
  }, [isIndonesian, saveTasks]);

  const handleCompleteTask = useCallback(async (id: string) => {
    const updated = tasksRef.current.map((tItem) =>
      tItem.id === id
        ? { ...tItem, columnId: "done" as const, updatedAt: new Date().toISOString() }
        : tItem
    );
    await saveTasks(updated);
    toast.success(
      isIndonesian
        ? "Agenda berhasil ditandai selesai & disimpan ke Riwayat"
        : "Task marked as completed & saved to Archive"
    );
  }, [isIndonesian, saveTasks]);

  const handleRestoreTask = useCallback(async (id: string) => {
    const targetTask = tasksRef.current.find((tItem) => tItem.id === id);
    if (!targetTask) return;
    const curToday = getTodayString();
    const destColumn =
      targetTask.targetDate && targetTask.targetDate > curToday
        ? ("upcoming" as const)
        : ("today" as const);

    const updated = tasksRef.current.map((tItem) =>
      tItem.id === id
        ? {
            ...tItem,
            columnId: destColumn,
            updatedAt: new Date().toISOString(),
          }
        : tItem
    );
    await saveTasks(updated);
    toast.success(
      isIndonesian
        ? `Agenda dipulihkan ke kolom ${destColumn === "upcoming" ? "Akan Datang" : "Hari Ini"}`
        : "Task restored to active board"
    );
  }, [isIndonesian, saveTasks]);

  const handleToggleSubtask = useCallback(async (taskId: string, subtaskId: string) => {
    const updated = tasksRef.current.map((tItem) => {
      if (tItem.id === taskId) {
        const subtasks = (tItem.subtasks || []).map((st) =>
          st.id === subtaskId ? { ...st, completed: !st.completed } : st
        );
        return { ...tItem, subtasks };
      }
      return tItem;
    });
    await saveTasks(updated);
  }, [saveTasks]);

  const handleDragStart = useCallback((taskId: string) => {
    setDraggedTaskId(taskId);
  }, []);

  const handleDragOver = useCallback((e: React.DragEvent) => {
    e.preventDefault();
  }, []);

  const handleDrop = useCallback(async (targetColumn: TaskItem["columnId"]) => {
    const currentDraggedId = draggedTaskIdRef.current;
    if (!currentDraggedId) return;
    const curToday = getTodayString();
    const curTomorrow = getTomorrowString();

    const updated = tasksRef.current.map((tItem) => {
      if (tItem.id === currentDraggedId) {
        let newDate = tItem.targetDate;
        if (targetColumn === "today") {
          newDate = curToday;
        } else if (targetColumn === "upcoming") {
          if (!tItem.targetDate || tItem.targetDate <= curToday) {
            newDate = curTomorrow;
          }
        }
        return {
          ...tItem,
          columnId: targetColumn,
          targetDate: newDate,
          updatedAt: new Date().toISOString(),
        };
      }
      return tItem;
    });
    setDraggedTaskId(null);
    await saveTasks(updated);
  }, [saveTasks]);

  const handleOpenFileInWorkstation = useCallback((fileName: string) => {
    window.dispatchEvent(
      new CustomEvent("arunaki-open-file", {
        detail: { filePath: fileName },
      })
    );
  }, []);

  return {
    activeFolder,
    tasks,
    isLoading,
    searchQuery,
    setSearchQuery,
    viewMode,
    setViewMode,
    projectFiles,
    isModalOpen,
    setIsModalOpen,
    isHistoryModalOpen,
    setIsHistoryModalOpen,
    editingTask,
    initialColumn,
    isSendingTelegram,
    draggedTaskId,
    loadTasks,
    saveTasks,
    syncToGoogleCalendar,
    sendTelegramReminder,
    openNewTaskModal,
    openEditTaskModal,
    handleDeleteTask,
    handleCompleteTask,
    handleRestoreTask,
    handleToggleSubtask,
    handleDragStart,
    handleDragOver,
    handleDrop,
    handleOpenFileInWorkstation,
    isIndonesian,
    t,
  };
}
