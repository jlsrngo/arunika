import { resolveActiveSingleModel, getProviderDefaultModels } from "./chatModelResolver";
import { useState, useEffect, useRef, useCallback } from "react";
import { useQuery, useQueryClient } from "@tanstack/react-query";
import { toast } from "sonner";
import { Message, MessagePart, QuestionData } from "./types";
import { mapEngineMessages } from "./mapper";
import { LiveStatusData, StepItem, formatToolStepLabel } from "../LiveExecutionBadge";
import { extractCanvasContent } from "../canvas/canvas";
import { CanvasItem } from "../canvas/types";
import { isDocumentPath } from "../tabs/utils";
import {
  createSession,
  sendPrompt,
  subscribeEvents,
  mapEngineEvent,
  getMessages,
  getSession,
  getSessionCanvases,
  switchSessionModel,
  replySessionQuestion,
  replySessionPermission,
  isSessionActive,
  interruptSession,
} from "../../../lib/engine";
import { useChatCompaction } from "./useChatCompaction";
import { useChatModels } from "./useChatModels";
import { useExternalChatEvents } from "./useExternalChatEvents";
import {
  dispatchCompletionNotification,
  getActiveProviderDiagnostic,
} from "./chatDiagnostics";


export { resolveActiveSingleModel, getProviderDefaultModels };

interface UseWorkstationChatOptions {
  activeFolder: string;
  activeChatId: string;
  setActiveChatId: (id: string) => void;
  refetchFiles: () => void;
  reloadOpenTabsContent: () => void;
  onOpenFileTab: (filePath: string, fileName: string, content?: string, silent?: boolean) => Promise<void>;
  upsertCanvasTab: (canvasText: string, isStreamingDone?: boolean) => void;
  setRecentCanvases?: React.Dispatch<React.SetStateAction<CanvasItem[]>>;
}

const EDIT_FILE_TOOLS = new Set([
  "write_file",
  "edit_file",
  "write_excel",
  "edit_excel",
  "edit_document",
  "create_file",
]);

export function useWorkstationChat({
  activeFolder,
  activeChatId,
  setActiveChatId,
  refetchFiles,
  reloadOpenTabsContent,
  onOpenFileTab,
  upsertCanvasTab,
  setRecentCanvases,
}: UseWorkstationChatOptions) {
  const queryClient = useQueryClient();

  const {
    reasoningEffort,
    setReasoningEffort,
    activeModel,
    setActiveModel,
    activeTiers,
    tiersFor,
    providerModels,
    markModelRetired,
  } = useChatModels();

  const [isStreaming, setIsStreaming] = useState(false);
  const isStreamingRef = useRef(false);
  const setStreamingState = useCallback((val: boolean) => {
    isStreamingRef.current = val;
    setIsStreaming(val);
  }, []);
  const [optimisticMessages, setOptimisticMessages] = useState<Message[]>([]);
  const [pendingQuestion, setPendingQuestion] = useState<QuestionData | null>(null);
  const pendingQuestionRef = useRef<QuestionData | null>(null);
  const updatePendingQuestion = useCallback((q: QuestionData | null) => {
    pendingQuestionRef.current = q;
    setPendingQuestion(q);
  }, []);
  const [liveStatus, setLiveStatus] = useState<LiveStatusData | null>(null);
  const [queuedPrompts, setQueuedPrompts] = useState<string[]>([]);
  const queuedPromptsRef = useRef<string[]>([]);

  const messagesEndRef = useRef<HTMLDivElement>(null);
  const abortControllerRef = useRef<AbortController | null>(null);
  const producedFilesRef = useRef<string[]>([]);
  const watchdogRef = useRef<ReturnType<typeof setTimeout> | null>(null);
  const resetWatchdogRef = useRef<((timeoutMs?: number) => void) | null>(null);
  const currentTurnIdRef = useRef<string>("");
  const isLocalSendingRef = useRef(false);

  const clearWatchdog = useCallback(() => {
    if (watchdogRef.current) {
      clearTimeout(watchdogRef.current);
      watchdogRef.current = null;
    }
  }, []);

  useEffect(() => {
    return () => {
      clearWatchdog();
      if (abortControllerRef.current) {
        try {
          abortControllerRef.current.abort();
        } catch {}
        abortControllerRef.current = null;
      }
    };
  }, [clearWatchdog]);

  const { data: chatMessages = [] } = useQuery<Message[]>({
    queryKey: ["chat-messages", activeChatId],
    queryFn: async () => {
      if (!activeChatId) return [];
      try {
        const raw = await getMessages(activeChatId);
        return mapEngineMessages(raw || []);
      } catch {
        return [];
      }
    },
    enabled: !!activeChatId,
    refetchOnWindowFocus: true,
    refetchInterval: () => (isStreaming ? false : 2000),
  });

  const {
    isCompacting,
    isCompacted,
    handleCompactSession,
    isCompactingRef,
  } = useChatCompaction({
    activeChatId,
    chatMessages,
    isStreaming,
    activeModel,
    activeFolder,
  });

  const prevMsgCountRef = useRef(0);
  useEffect(() => {
    if (chatMessages.length > prevMsgCountRef.current) {
      if (prevMsgCountRef.current > 0) {
        refetchFiles();
        reloadOpenTabsContent();
      }
      prevMsgCountRef.current = chatMessages.length;
    } else if (chatMessages.length < prevMsgCountRef.current) {
      prevMsgCountRef.current = chatMessages.length;
    }
  }, [chatMessages.length, refetchFiles, reloadOpenTabsContent]);

  const prevChatIdRef = useRef(activeChatId);
  const prevFolderRef = useRef(activeFolder);
  useEffect(() => {
    const chatChanged = prevChatIdRef.current !== activeChatId;
    const folderChanged = prevFolderRef.current !== activeFolder;
    prevChatIdRef.current = activeChatId;
    prevFolderRef.current = activeFolder;

    if (chatChanged || folderChanged) {
      if (abortControllerRef.current) {
        try {
          abortControllerRef.current.abort();
        } catch {}
        abortControllerRef.current = null;
      }
      currentTurnIdRef.current = "";
      isLocalSendingRef.current = false;
      setStreamingState(false);
      clearWatchdog();
      setLiveStatus(null);
      setOptimisticMessages([]);
      updatePendingQuestion(null);
    }
  }, [activeFolder, activeChatId, clearWatchdog, setStreamingState, updatePendingQuestion]);

  const isAutoScrollScheduledRef = useRef(false);
  useEffect(() => {
    if (isAutoScrollScheduledRef.current) return;
    isAutoScrollScheduledRef.current = true;

    requestAnimationFrame(() => {
      isAutoScrollScheduledRef.current = false;
      const el = messagesEndRef.current;
      if (!el) return;

      const container = el.parentElement;
      if (!container) {
        el.scrollIntoView({ behavior: "auto" });
        return;
      }

      const distanceFromBottom = container.scrollHeight - container.scrollTop - container.clientHeight;
      if (distanceFromBottom < 160 || !isStreaming) {
        el.scrollIntoView({ behavior: "auto" });
      }
    });
  }, [chatMessages, optimisticMessages, isStreaming]);

  useEffect(() => {
    const handleOffline = () => {
      if (isStreaming) {
        clearWatchdog();
        setLiveStatus({
          type: "thinking",
          preview: "Network disconnected - Waiting for internet connection...",
        });
        toast.warning("Network connection lost", {
          description: "Execution paused. Arunika will resume automatically when reconnected.",
          duration: 5000,
        });
      }
    };

    const handleOnline = () => {
      if (isStreaming && activeChatId) {
        toast.success("Network connection restored", {
          description: "Resuming session stream...",
          duration: 3000,
        });
        setLiveStatus({
          type: "thinking",
          preview: "Reconnecting to AI stream...",
        });
        queryClient.invalidateQueries({ queryKey: ["chat-messages", activeChatId] }).then(async () => {
          try {
            const raw = await getMessages(activeChatId);
            const messages = mapEngineMessages(raw || []);
            const lastMsg = messages[messages.length - 1];
            if (lastMsg && lastMsg.role === "assistant" && lastMsg.content) {
              setIsStreaming(false);
              setLiveStatus(null);
              setOptimisticMessages([]);
              return;
            }
          } catch {}
          resetWatchdogRef.current?.(90000);
        });
      }
    };

    window.addEventListener("offline", handleOffline);
    window.addEventListener("online", handleOnline);
    return () => {
      window.removeEventListener("offline", handleOffline);
      window.removeEventListener("online", handleOnline);
    };
  }, [isStreaming, activeChatId, queryClient, clearWatchdog]);

  const hasRestoredCanvasRef = useRef<string | null>(null);
  useEffect(() => {
    if (!activeChatId || isStreaming || chatMessages.length === 0) return;
    if (hasRestoredCanvasRef.current === activeChatId) return;
    hasRestoredCanvasRef.current = activeChatId;

    let cancelled = false;
    getSessionCanvases(activeChatId).then(({ latestCanvasText, recentCanvases }) => {
      if (cancelled) return;
      if (recentCanvases.length > 0 && setRecentCanvases) {
        const top5 = recentCanvases.slice(0, 5).map((c) => ({
          ...c,
          timeStr: c.timeStr || new Date(c.createdAt || Date.now()).toLocaleTimeString([], { hour: "2-digit", minute: "2-digit" }),
        }));
        setRecentCanvases(top5);
        try {
          localStorage.setItem(`arunika_recent_canvases_${activeChatId}`, JSON.stringify(top5));
        } catch {}
      }

      if (latestCanvasText) {
        upsertCanvasTab(latestCanvasText, false);
      }
    });

    return () => {
      cancelled = true;
    };
  }, [activeChatId, chatMessages.length, isStreaming, upsertCanvasTab, setRecentCanvases]);

  useExternalChatEvents({
    activeChatId,
    activeFolder,
    isStreaming,
    isLocalSendingRef,
    isCompactingRef,
    isStreamingRef,
    setStreamingState,
    setLiveStatus,
    setOptimisticMessages,
    refetchFiles,
    reloadOpenTabsContent,
    chatMessages,
  });

  const handleRemoveQueuedPrompt = useCallback((index: number) => {
    queuedPromptsRef.current = queuedPromptsRef.current.filter((_, i) => i !== index);
    setQueuedPrompts([...queuedPromptsRef.current]);
  }, []);

  const handleCancelStream = useCallback(() => {
    clearWatchdog();
    updatePendingQuestion(null);
    if (abortControllerRef.current) {
      abortControllerRef.current.abort();
      abortControllerRef.current = null;
    }
    if (activeChatId) {
      interruptSession(activeChatId).catch(() => {});
    }
    currentTurnIdRef.current = "";
    isLocalSendingRef.current = false;
    setStreamingState(false);
    setLiveStatus(null);
    toast.info("Generation stopped");
  }, [clearWatchdog, setStreamingState, updatePendingQuestion, activeChatId]);

  const handleNewChat = useCallback(async () => {
    clearWatchdog();
    updatePendingQuestion(null);
    if (abortControllerRef.current) {
      abortControllerRef.current.abort();
      abortControllerRef.current = null;
    }
    isLocalSendingRef.current = false;
    setStreamingState(false);
    setLiveStatus(null);
    setOptimisticMessages([]);
    hasRestoredCanvasRef.current = null;
    setRecentCanvases?.([]);

    setActiveChatId("");
    queryClient.setQueryData(["chat-messages", ""], []);
    localStorage.removeItem("arunika_active_chat_id");
    if (activeFolder) {
      localStorage.removeItem(`arunika_active_chat_id_${activeFolder}`);
    }

    const activeModel = resolveActiveSingleModel();
    const effectiveVariant = (() => {
      const tiers = tiersFor(activeModel.providerID, activeModel.id);
      if (!tiers.length) return undefined;
      return tiers.includes(reasoningEffort) ? reasoningEffort : tiers[0];
    })();

    try {
      const session = await createSession({
        directory: activeFolder || undefined,
        model: { ...activeModel, variant: effectiveVariant },
      });
      if (session && session.id) {
        setActiveChatId(session.id);
        localStorage.setItem("arunika_active_chat_id", session.id);
        if (activeFolder) {
          localStorage.setItem(`arunika_active_chat_id_${activeFolder}`, session.id);
        }
        queryClient.setQueryData(["chat-messages", session.id], []);
        queryClient.invalidateQueries({ queryKey: ["sessions"] });
      }
    } catch {
      setActiveChatId("");
    }
    toast.info("New conversation session ready");
  }, [activeFolder, setActiveChatId, queryClient]);

  const handleAnswerQuestion = useCallback(
    async (requestId: string, selectedAnswer: string) => {
      updatePendingQuestion(null);

      const targetChatId = activeChatId;
      if (!targetChatId) return;

      setOptimisticMessages((prev) =>
        prev.map((m) => {
          const hasQPart = m.parts?.some(
            (p) => p.type === "question" && (p.data.id === requestId || !p.data.answered)
          );
          const hasQDirect = m.question && (m.question.id === requestId || !m.question.answered);
          if (!hasQPart && !hasQDirect) return m;

          const updatedParts = m.parts?.map((p) => {
            if (p.type === "question" && (p.data.id === requestId || !p.data.answered)) {
              return {
                ...p,
                data: {
                  ...p.data,
                  answered: true,
                  selectedAnswer,
                },
              };
            }
            return p;
          });

          return {
            ...m,
            parts: updatedParts,
            question: hasQDirect
              ? { ...m.question!, answered: true, selectedAnswer }
              : m.question,
          };
        })
      );

      const continuationAssistantId = `asst-cont-${Date.now()}`;
      currentTurnIdRef.current = continuationAssistantId;

      setOptimisticMessages((prev) => [
        ...prev,
        {
          id: continuationAssistantId,
          role: "assistant",
          content: "",
          createdAt: new Date().toISOString(),
        },
      ]);

      clearWatchdog();
      if (abortControllerRef.current) {
        try {
          abortControllerRef.current.abort();
        } catch {}
      }
      const abortCtrl = new AbortController();
      abortControllerRef.current = abortCtrl;

      isLocalSendingRef.current = true;
      setStreamingState(true);
      resetWatchdogRef.current?.(120000);
      setLiveStatus({
        type: "thinking",
        preview: "Thinking...",
      });

      let accumulatedResponseText = "";
      let accumulatedReasoningText = "";
      let isFinalized = false;
      let answerRafId: number | null = null;

      const flushAnswerUi = () => {
        if (answerRafId !== null) {
          cancelAnimationFrame(answerRafId);
          answerRafId = null;
        }
        setLiveStatus({
          type: accumulatedReasoningText && !accumulatedResponseText ? "thinking" : "text_delta",
          preview: accumulatedReasoningText && !accumulatedResponseText ? "Thinking..." : "Generating response",
        });
        setOptimisticMessages((prev) =>
          prev.map((m) =>
            m.id === continuationAssistantId
              ? {
                  ...m,
                  content: accumulatedResponseText,
                  reasoning: accumulatedReasoningText || m.reasoning,
                }
              : m
          )
        );
      };

      const scheduleAnswerUi = () => {
        if (answerRafId === null) {
          answerRafId = requestAnimationFrame(() => {
            answerRafId = null;
            flushAnswerUi();
          });
        }
      };

      const finalizeContinuation = async () => {
        if (isFinalized) return;
        isFinalized = true;
        if (answerRafId !== null) {
          cancelAnimationFrame(answerRafId);
          answerRafId = null;
        }
        flushAnswerUi();
        clearWatchdog();
        isLocalSendingRef.current = false;
        setStreamingState(false);
        setLiveStatus(null);
        try {
          abortCtrl.abort();
        } catch {}
        try {
          const raw = await getMessages(targetChatId);
          if (raw && raw.length > 0) {
            const mapped = mapEngineMessages(raw);
            queryClient.setQueryData(["chat-messages", targetChatId], mapped);
          }
        } catch {}
        setOptimisticMessages([]);
        queryClient.invalidateQueries({ queryKey: ["chat-messages", targetChatId] });
        refetchFiles();
        reloadOpenTabsContent();
      };

      try {
        subscribeEvents(
          (rawEvent) => {
            if (currentTurnIdRef.current !== continuationAssistantId) return;
            const event = mapEngineEvent(rawEvent, targetChatId);
            if (!event) return;

            if (event.type === "reasoning_delta" && event.data) {
              resetWatchdogRef.current?.(120000);
              accumulatedReasoningText += event.data;
              scheduleAnswerUi();
            } else if (event.type === "thinking") {
              flushAnswerUi();
              resetWatchdogRef.current?.(120000);
              setLiveStatus({ type: "thinking", preview: event.data || "Thinking..." });
            } else if (
              event.type === "tool_start" ||
              event.type === "tool_preparing" ||
              event.type === "tool_live_status"
            ) {
              flushAnswerUi();
              resetWatchdogRef.current?.(120000);
              const toolName = event.data?.toolName || "action";
              const label = formatToolStepLabel(
                toolName,
                event.data?.args || event.data?.input,
                event.data?.status === "completed"
              );
              setLiveStatus({
                type: "tool_start",
                toolName,
                preview: label,
              });
              refetchFiles();
              reloadOpenTabsContent();
            } else if (event.type === "text_delta" && event.data) {
              resetWatchdogRef.current?.(120000);
              accumulatedResponseText += event.data;
              scheduleAnswerUi();
            } else if ((event.type === "question_asked" || event.type === "permission_asked") && event.data) {
              flushAnswerUi();
              const qData: QuestionData = {
                id: event.data?.id || `que_${Date.now()}`,
                sessionID: targetChatId,
                questions: event.data?.questions || [],
                answered: false,
              };
              updatePendingQuestion(qData);
              setLiveStatus({
                type: "thinking",
                preview:
                  event.type === "permission_asked"
                    ? "Waiting for permission approval..."
                    : "Waiting for your choice or input...",
              });
            } else if (event.type === "done") {
              finalizeContinuation();
            } else if (event.type === "error") {
              finalizeContinuation();
            }
          },
          abortCtrl.signal,
          activeFolder
        );

        const isPermission = requestId.startsWith("perm_");
        let ok = false;
        if (isPermission) {
          const normalized = selectedAnswer.trim().toLowerCase();
          const permReply: "once" | "always" | "reject" = normalized.includes("always")
            ? "always"
            : normalized.includes("reject")
            ? "reject"
            : "once";
          ok = await replySessionPermission(targetChatId, requestId, permReply);
        } else {
          ok = await replySessionQuestion(targetChatId, requestId, [[selectedAnswer]]);
        }
        if (!ok) {
          console.warn("[handleAnswerQuestion] replySessionQuestion could not deliver reply:", targetChatId, requestId);
        }

        let pollCount = 0;
        let hasSeenRunning = false;
        const pollInterval = setInterval(async () => {
          if (isFinalized) {
            clearInterval(pollInterval);
            return;
          }
          pollCount++;
          try {
            const active = await isSessionActive(targetChatId);
            if (active) {
              hasSeenRunning = true;
            }

            if (hasSeenRunning && !active) {
              clearInterval(pollInterval);
              finalizeContinuation();
              return;
            }

            if (pollCount % 2 === 0) {
              const raw = await getMessages(targetChatId);
              if (raw && raw.length > 0) {
                const mapped = mapEngineMessages(raw);
                queryClient.setQueryData(["chat-messages", targetChatId], mapped);
              }
            }

            if (pollCount >= 180) {
              clearInterval(pollInterval);
              finalizeContinuation();
            }
          } catch {
            if (pollCount >= 180) {
              clearInterval(pollInterval);
              finalizeContinuation();
            }
          }
        }, 1000);
      } catch (err: any) {
        console.error("[useWorkstationChat] replySessionQuestion error:", err);
        toast.error(`Failed to submit answer: ${err?.message || err}`);
        finalizeContinuation();
      }
    },
    [
      activeChatId,
      activeFolder,
      clearWatchdog,
      setStreamingState,
      updatePendingQuestion,
      queryClient,
      refetchFiles,
      reloadOpenTabsContent,
    ]
  );

  const handleSendMessage = async (
    textToSend?: string,
    filesToSend?: Array<{ name: string; uri: string; mime?: string }>
  ) => {
    const userText = (textToSend !== undefined ? textToSend : "").trim();
    if ((!userText && (!filesToSend || filesToSend.length === 0)) || isStreamingRef.current) {
      if (textToSend) {
        queuedPromptsRef.current.push(userText);
        setQueuedPrompts([...queuedPromptsRef.current]);
        toast.info("Message queued and will be processed automatically");
      }
      return;
    }

    if (pendingQuestionRef.current) {
      const activeQ = pendingQuestionRef.current;
      updatePendingQuestion(null);
      await handleAnswerQuestion(activeQ.id, userText);
      return;
    }

    if (typeof navigator !== "undefined" && !navigator.onLine) {
      toast.error("Computer is offline", {
        description: "Please reconnect to the internet before sending instructions.",
        duration: 5000,
      });
      return;
    }

    clearWatchdog();
    if (abortControllerRef.current) {
      try {
        abortControllerRef.current.abort();
      } catch {}
      abortControllerRef.current = null;
    }

    const userMessageId = `user-${Date.now()}-${Math.random()}`;
    const assistantMessageId = `asst-${Date.now()}-${Math.random()}`;
    currentTurnIdRef.current = assistantMessageId;

    const newUserMsg: Message = {
      id: userMessageId,
      role: "user",
      content: userText,
      files: filesToSend && filesToSend.length > 0 ? filesToSend : undefined,
      createdAt: new Date().toISOString(),
    };

    let accumulatedResponseText = "";
    let accumulatedReasoningText = "";
    let currentStepReasoningStart = Date.now();
    let isCurrentStepNewThought = true;
    let needsReasoningSeparator = false;
    let needsTextSeparator = false;
    const streamStartTime = Date.now();
    const accumulatedSteps: StepItem[] = [];
    const accumulatedParts: MessagePart[] = [];

    const newAssistantMsg: Message = {
      id: assistantMessageId,
      role: "assistant",
      content: "",
      parts: [...accumulatedParts],
      createdAt: new Date().toISOString(),
    };

    setOptimisticMessages([newUserMsg, newAssistantMsg]);
    isLocalSendingRef.current = true;
    setStreamingState(true);
    producedFilesRef.current = [];
    setLiveStatus({ type: "thinking", preview: "Analyzing request & context" });

    const activeModel = resolveActiveSingleModel();

    let chatIdToUse = activeChatId;
    const effectiveVariant = (() => {
      const tiers = tiersFor(activeModel.providerID, activeModel.id);
      if (!tiers.length) return undefined;
      return tiers.includes(reasoningEffort) ? reasoningEffort : tiers[0];
    })();

    if (chatIdToUse && activeFolder) {
      try {
        const sess = await getSession(chatIdToUse);
        const sessDir = (sess?.directory || (sess as any)?.location?.directory || "").toLowerCase().replace(/\\/g, "/");
        const curDir = activeFolder.toLowerCase().replace(/\\/g, "/");
        if (sessDir && curDir && sessDir !== curDir) {
          console.warn(`[useWorkstationChat] Session ${chatIdToUse} (${sessDir}) does not match active folder (${curDir}). Creating fresh session for folder.`);
          chatIdToUse = "";
        }
      } catch {
        chatIdToUse = "";
      }
    }

    if (!chatIdToUse || !chatIdToUse.startsWith("ses_")) {
      try {
        const session = await createSession({
          directory: activeFolder || undefined,
          model: { ...activeModel, variant: effectiveVariant },
        });
        chatIdToUse = session.id;
        setActiveChatId(chatIdToUse);
        localStorage.setItem("arunika_active_chat_id", chatIdToUse);
        if (activeFolder) {
          localStorage.setItem("arunika_active_folder", activeFolder);
          localStorage.setItem(`arunika_active_chat_id_${activeFolder}`, chatIdToUse);
        }
      } catch (err) {
        console.error("[useWorkstationChat] Failed to create session:", err);
        isLocalSendingRef.current = false;
        setStreamingState(false);
        setLiveStatus(null);
        setOptimisticMessages([]);
        toast.error("Failed to create a new conversation. Please try again.");
        return;
      }
    } else {
      const warnModelNotApplied = () =>
        toast.error("Could not switch model", {
          description: `This reply may come from ${activeModel.providerID}/${activeModel.id}.`,
        });
      switchSessionModel(chatIdToUse, { ...activeModel, variant: effectiveVariant }).then(
        (ok) => {
          if (!ok) warnModelNotApplied();
        },
        warnModelNotApplied,
      );
    }

    let hasDispatchedNotification = false;
    const notifyOnce = (toolsCount = 0) => {
      if (hasDispatchedNotification) return;
      hasDispatchedNotification = true;
      dispatchCompletionNotification({
        toolsCount,
        steps: accumulatedSteps,
        responseText: accumulatedResponseText,
      });
    };

    const abortCtrl = new AbortController();
    abortControllerRef.current = abortCtrl;

    const processNext = () => {
      if (queuedPromptsRef.current.length > 0) {
        const nextPrompt = queuedPromptsRef.current.shift()!;
        setQueuedPrompts([...queuedPromptsRef.current]);
        setTimeout(() => {
          handleSendMessage(nextPrompt);
        }, 300);
      }
    };

    const resetWatchdog = (timeoutMs = 90000) => {
      clearWatchdog();
      watchdogRef.current = setTimeout(async () => {
        if (currentTurnIdRef.current !== assistantMessageId) return;
        if (typeof navigator !== "undefined" && !navigator.onLine) {
          setLiveStatus({
            type: "thinking",
            preview: "Network disconnected - Waiting for internet connection...",
          });
          return;
        }

        abortCtrl.abort();
        isLocalSendingRef.current = false;
        setStreamingState(false);
        setLiveStatus(null);

        const hasReceivedData =
          accumulatedResponseText.trim().length > 0 ||
          accumulatedReasoningText.trim().length > 0 ||
          accumulatedSteps.length > 0 ||
          accumulatedParts.length > 0;

        if (hasReceivedData) {
          notifyOnce(accumulatedSteps.filter((s) => s.iconType === "tool").length);
          queryClient.invalidateQueries({ queryKey: ["chat-messages", chatIdToUse] });
          setOptimisticMessages([]);
          processNext();
          return;
        }

        const diagnostic = await getActiveProviderDiagnostic();

        if (!diagnostic.hasConfiguredProvider) {
          toast.error("No AI Provider Configured", {
            description: "Please configure an active AI provider in File -> Preferences -> Settings.",
            duration: 8000,
          });
          setOptimisticMessages((prev) =>
            prev.map((m) =>
              m.id === assistantMessageId
                ? {
                    ...m,
                    content: `**No Model Provider Configured:**\n\nNo active AI model provider is configured on this workstation.\n\n**Quick Fix:**\n1. Open **File -> Preferences -> Settings**.\n2. Add and connect your provider (e.g., **Kenari** or **OpenAI**) with a valid API key.\n3. Verify connection with **Test Ping** and ensure it is set to **Primary Active**.\n4. Return here to send your instruction.`,
                  }
                : m
            )
          );
        } else {
          const pName = diagnostic.activeProviderName || "AI Provider";
          toast.error(`Upstream Provider Timeout (${pName})`, {
            description: `The provider did not return a response within 90 seconds (server latency ~5000ms or queue delay).`,
            duration: 7000,
          });
          setOptimisticMessages((prev) =>
            prev.map((m) =>
              m.id === assistantMessageId
                ? {
                    ...m,
                    content: `**Upstream Provider Timeout (${pName}):**\n\nNo response received from **${pName}** within 90 seconds.\n\n**Diagnostics:**\n- Upstream server latency is high (~5000ms ping) or server queue is currently experiencing heavy load.\n${diagnostic.modelName ? `- Active Model: \`${diagnostic.modelName}\`\n` : ""}\n**Recommendations:**\n1. **Try sending again:** Free model queues often clear within 1-2 minutes.\n2. **Switch model:** In **File -> Preferences -> Settings**, select another fast model from the model pool.\n3. Verify provider status with **Test Ping** in Settings.`,
                  }
                : m
            )
          );
        }

        processNext();
      }, timeoutMs);
    };

    resetWatchdogRef.current = resetWatchdog;
    resetWatchdog(90000);

    let textEndFinalizeTimeout: any = null;
    let rafUpdateId: number | null = null;

    const flushThrottledUpdate = () => {
      if (rafUpdateId !== null) {
        cancelAnimationFrame(rafUpdateId);
        rafUpdateId = null;
      }

      let displayReasoning = accumulatedReasoningText;
      let displayText = accumulatedResponseText;

      if (displayText.includes("<think>")) {
        const thinkRegex = /<think>([\s\S]*?)<\/think>/g;
        let extractedReasoning = "";
        let cleanedText = displayText;
        let match;
        while ((match = thinkRegex.exec(displayText)) !== null) {
          extractedReasoning += (extractedReasoning ? "\n\n" : "") + match[1].trim();
        }
        cleanedText = displayText.replace(thinkRegex, "").trim();

        const lastOpenThink = cleanedText.lastIndexOf("<think>");
        if (lastOpenThink >= 0) {
          const beforeThink = cleanedText.substring(0, lastOpenThink).trim();
          const afterThink = cleanedText.substring(lastOpenThink + 7).trim();
          extractedReasoning += (extractedReasoning ? "\n\n" : "") + afterThink;
          cleanedText = beforeThink;
        }

        if (extractedReasoning) {
          accumulatedReasoningText = extractedReasoning;
          displayReasoning = extractedReasoning;
          displayText = cleanedText;
          const thoughtPart = accumulatedParts.find((p) => p.type === "thought");
          if (thoughtPart && thoughtPart.type === "thought") {
            thoughtPart.text = extractedReasoning;
          } else {
            accumulatedParts.unshift({ type: "thought", text: extractedReasoning });
          }
          const lastTextPart = accumulatedParts[accumulatedParts.length - 1];
          if (lastTextPart && lastTextPart.type === "text") {
            lastTextPart.text = displayText;
          }
        }
      }

      setLiveStatus({
        type: displayReasoning && !displayText ? "thinking" : "text_delta",
        preview: displayReasoning && !displayText ? "Thinking..." : "Generating response",
      });

      setOptimisticMessages((prev) => {
        const exists = prev.some((m) => m.id === assistantMessageId);
        if (!exists) {
          return [
            ...prev,
            {
              id: assistantMessageId,
              role: "assistant",
              content: displayText,
              reasoning: displayReasoning || undefined,
              createdAt: new Date().toISOString(),
              executionSteps: accumulatedSteps.length > 0 ? [...accumulatedSteps] : undefined,
              parts: [...accumulatedParts],
            },
          ];
        }
        return prev.map((m) =>
          m.id === assistantMessageId
            ? {
                ...m,
                content: displayText,
                reasoning: displayReasoning || m.reasoning,
                executionSteps: accumulatedSteps.length > 0 ? [...accumulatedSteps] : m.executionSteps,
                parts: [...accumulatedParts],
              }
            : m
        );
      });
    };

    const scheduleThrottledUpdate = () => {
      if (rafUpdateId === null) {
        rafUpdateId = requestAnimationFrame(() => {
          rafUpdateId = null;
          flushThrottledUpdate();
        });
      }
    };

    const finalizeDone = (doneData?: any) => {
      if (currentTurnIdRef.current !== assistantMessageId) return;
      if (!isStreamingRef.current) return;
      if (rafUpdateId !== null) {
        cancelAnimationFrame(rafUpdateId);
        rafUpdateId = null;
      }
      flushThrottledUpdate();
      clearWatchdog();
      if (textEndFinalizeTimeout) {
        clearTimeout(textEndFinalizeTimeout);
        textEndFinalizeTimeout = null;
      }
      isLocalSendingRef.current = false;
      setStreamingState(false);
      setLiveStatus(null);
      const elapsedSec = Math.max(1, Math.round((Date.now() - streamStartTime) / 1000));
      if (!accumulatedReasoningText && accumulatedResponseText.includes("<think>")) {
        const thinkRegex = /<think>([\s\S]*?)<\/think>/gi;
        let match;
        while ((match = thinkRegex.exec(accumulatedResponseText)) !== null) {
          accumulatedReasoningText += (accumulatedReasoningText ? "\n\n" : "") + match[1].trim();
        }
        accumulatedResponseText = accumulatedResponseText.replace(thinkRegex, "").trim();
      }
      if (accumulatedReasoningText.trim()) {
        const hasExistingThoughts = accumulatedParts.some((p) => p.type === "thought");
        if (!hasExistingThoughts) {
          accumulatedParts.unshift({
            type: "thought",
            text: accumulatedReasoningText.trim(),
            durationSec: elapsedSec,
          });
        }
      } else {
        const thoughtIdx = accumulatedParts.findIndex((p) => p.type === "thought");
        if (thoughtIdx >= 0) {
          accumulatedParts.splice(thoughtIdx, 1);
        }
      }

      setOptimisticMessages((prev) =>
        prev.map((m) =>
          m.id === assistantMessageId
            ? {
                ...m,
                content: accumulatedResponseText || m.content,
                reasoning: accumulatedReasoningText || m.reasoning,
                executionSteps: accumulatedSteps.length > 0 ? [...accumulatedSteps] : undefined,
                thoughtSec: elapsedSec,
                parts: [...accumulatedParts],
              }
            : m
        )
      );

      const completedToolsCount = doneData?.toolOutputs?.length || accumulatedSteps.filter((s) => s.iconType === "tool").length;
      notifyOnce(completedToolsCount);

      const autoOpenOffice =
        localStorage.getItem("arunika_pref_auto_open_office") === "true" ||
        localStorage.getItem("arunika_pref_auto_open_excel") === "true";
      const autoBackup = localStorage.getItem("arunika_pref_auto_backup") !== "false";
      const desktop = typeof window !== "undefined" && (window as any).arunikaDesktop;
      const toolsCount = doneData?.toolOutputs?.length || 0;
      const produced = producedFilesRef.current.filter(isDocumentPath);

      if (autoBackup && toolsCount > 0) {
        if (desktop?.backupFolder) {
          desktop.backupFolder().then((r: any) => {
            if (r?.success) toast.success("Workspace backed up automatically");
            else if (r?.error) toast.error(`Auto-backup failed: ${r.error}`);
          }).catch(() => {});
        }
      }

      if (autoOpenOffice && produced.length > 0 && desktop?.openPath) {
        for (const doc of produced) {
          try {
            if ((/\.(xlsx|xls|xlsm|csv)$/i).test(doc) && desktop.openExcelNative) {
              desktop.openExcelNative(doc);
            } else if ((/\.(docx|doc|rtf)$/i).test(doc) && desktop.openWordNative) {
              desktop.openWordNative(doc);
            } else {
              desktop.openPath(doc);
            }
          } catch {}
        }
      }

      const canvasText = extractCanvasContent(accumulatedResponseText || doneData?.content || "");
      if (canvasText) {
        upsertCanvasTab(canvasText, true);
      }

      queryClient.invalidateQueries({ queryKey: ["chat-messages", chatIdToUse] }).then(() => {
        setOptimisticMessages([]);
      });
      refetchFiles();
      reloadOpenTabsContent();

      if (chatIdToUse) {
        queryClient.invalidateQueries({ queryKey: ["sessions"] });
        getSession(chatIdToUse).then((sess) => {
          if (sess?.title && sess.title !== "New Session" && sess.title !== "Chat") {
            localStorage.setItem(`arunika_chat_name_${chatIdToUse}`, sess.title);
            window.dispatchEvent(
              new CustomEvent("arunika:session-updated", {
                detail: { sessionId: chatIdToUse, title: sess.title },
              })
            );
          }
        }).catch(() => {});
      }

      setTimeout(() => {
        try {
          abortCtrl.abort();
        } catch {}
      }, 300);
      processNext();
    };

    try {
      subscribeEvents((rawEvent) => {
        if (currentTurnIdRef.current !== assistantMessageId) {
          try {
            abortCtrl.abort();
          } catch {}
          return;
        }
        const event = mapEngineEvent(rawEvent, chatIdToUse);
        if (!event) return;

        if (event.type === "reasoning_delta" && event.data) {
          resetWatchdog(90000);
          if (textEndFinalizeTimeout) {
            clearTimeout(textEndFinalizeTimeout);
            textEndFinalizeTimeout = null;
          }
          if (needsReasoningSeparator && accumulatedReasoningText.trim().length > 0) {
            accumulatedReasoningText += "\n\n";
            needsReasoningSeparator = false;
          }
          accumulatedReasoningText += event.data;

          const lastPart = accumulatedParts[accumulatedParts.length - 1];
          if (!isCurrentStepNewThought && lastPart && lastPart.type === "thought") {
            lastPart.text += event.data;
          } else {
            isCurrentStepNewThought = false;
            accumulatedParts.push({
              type: "thought",
              text: event.data,
              durationSec: 1,
            });
          }

          scheduleThrottledUpdate();
        } else if (event.type === "reasoning_end") {
          flushThrottledUpdate();
          resetWatchdog(90000);
          if (event.data && typeof event.data === "string") {
            if (needsReasoningSeparator && accumulatedReasoningText.trim().length > 0) {
              accumulatedReasoningText += "\n\n" + event.data;
              needsReasoningSeparator = false;
            } else if (!accumulatedReasoningText) {
              accumulatedReasoningText = event.data;
            }
          }
          const stepElapsedMs = Date.now() - currentStepReasoningStart;
          const stepElapsedSec = Math.max(1, Math.round(stepElapsedMs / 1000));
          const lastThought = [...accumulatedParts].reverse().find((p) => p.type === "thought");
          if (lastThought && lastThought.type === "thought") {
            lastThought.durationSec = stepElapsedSec;
            lastThought.durationMs = stepElapsedMs;
          }
          setLiveStatus({ type: "text_delta", preview: "Generating response" });
          setOptimisticMessages((prev) =>
            prev.map((m) =>
              m.id === assistantMessageId
                ? {
                    ...m,
                    reasoning: accumulatedReasoningText || m.reasoning,
                    thoughtSec: stepElapsedSec,
                    thoughtMs: stepElapsedMs,
                    parts: [...accumulatedParts],
                  }
                : m
            )
          );
        } else if (event.type === "step_continuation") {
          flushThrottledUpdate();
          resetWatchdog(120000);
          needsReasoningSeparator = true;
          needsTextSeparator = true;
          isCurrentStepNewThought = true;
          currentStepReasoningStart = Date.now();
          if (textEndFinalizeTimeout) {
            clearTimeout(textEndFinalizeTimeout);
            textEndFinalizeTimeout = null;
          }
          setLiveStatus({
            type: "thinking",
            preview: "Thinking...",
          });
        } else if (event.type === "thinking") {
          flushThrottledUpdate();
          resetWatchdog(90000);
          const label = event.data || "Analyzing request & context";
          setLiveStatus({ type: "thinking", preview: label });
          if (!accumulatedSteps.some((s) => s.label === label)) {
            accumulatedSteps.push({
              id: `${Date.now()}-${Math.random()}`,
              label,
              status: "completed",
              iconType: "thinking",
            });
          }
        } else if (event.type === "tool_preparing") {
          flushThrottledUpdate();
          if (textEndFinalizeTimeout) {
            clearTimeout(textEndFinalizeTimeout);
            textEndFinalizeTimeout = null;
          }
          resetWatchdog(120000);
          const toolName = event.data?.toolName || "action";
          if (toolName.toLowerCase() === "question") {
            return;
          }
          const callId = event.data?.callID;
          const label = formatToolStepLabel(toolName, event.data?.args || event.data?.input, false);
          setLiveStatus({ type: "tool_preparing", toolName, preview: label });

          const existingStep = accumulatedSteps.find(
            (s) => s.iconType === "tool" && (callId ? s.id === callId : s.status === "running" || s.toolName === toolName)
          );
          if (existingStep) {
            existingStep.label = label;
            existingStep.status = "running";
            existingStep.toolName = toolName;
          } else {
            const toolStepId = callId || `${Date.now()}-${Math.random()}`;
            accumulatedSteps.push({
              id: toolStepId,
              label,
              status: "running",
              iconType: "tool",
              toolName,
            });
          }

          const existingToolPart = accumulatedParts.find(
            (p) => p.type === "tool" && (callId ? p.step.id === callId : p.step.status === "running" || p.step.toolName === toolName)
          );
          if (existingToolPart && existingToolPart.type === "tool") {
            existingToolPart.step.label = label;
            existingToolPart.step.status = "running";
            existingToolPart.step.toolName = toolName;
          } else {
            accumulatedParts.push({
              type: "tool",
              step: {
                id: callId || `${Date.now()}-${Math.random()}`,
                label,
                status: "running",
                iconType: "tool",
                toolName,
              },
            });
          }

          setOptimisticMessages((prev) =>
            prev.map((m) =>
              m.id === assistantMessageId
                ? {
                    ...m,
                    executionSteps: [...accumulatedSteps],
                    parts: [...accumulatedParts],
                  }
                : m
            )
          );
        } else if (event.type === "tool_live_status" || event.type === "tool_start" || event.type === "tool_progress") {
          flushThrottledUpdate();
          if (textEndFinalizeTimeout) {
            clearTimeout(textEndFinalizeTimeout);
            textEndFinalizeTimeout = null;
          }
          resetWatchdog(120000);
          const toolName = event.data?.toolName || "action";
          if (toolName.toLowerCase() === "question") {
            return;
          }
          const callId = event.data?.callID;
          const isFinished = event.data?.status === "completed" || event.data?.status === "failed";
          const rawArgs = event.data?.args || event.data?.input;
          const label = rawArgs
            ? formatToolStepLabel(toolName, rawArgs, isFinished)
            : undefined;
          setLiveStatus({
            type: event.type === "tool_live_status" ? "tool_live_status" : "tool_start",
            ...event.data,
            toolName,
            preview: label || event.data?.preview || `${isFinished ? "Completed" : "Running"} ${toolName}`,
          });

          const finalStatus: "completed" | "running" = isFinished ? "completed" : "running";
          const existingStep = accumulatedSteps.find(
            (s) => s.iconType === "tool" && (callId ? s.id === callId : s.status === "running" || s.toolName === toolName)
          );
          if (existingStep) {
            if (label) {
              existingStep.label = label;
            } else if (isFinished && existingStep.label) {
              existingStep.label = existingStep.label
                .replace(/^Reading\b/i, "Explored")
                .replace(/^Editing\b/i, "Edited")
                .replace(/^Writing\b/i, "Created")
                .replace(/^Running\b/i, "Executed");
            }
            existingStep.status = finalStatus;
            existingStep.toolName = toolName;
          } else {
            accumulatedSteps.push({
              id: callId || `${Date.now()}-${Math.random()}`,
              label: label || formatToolStepLabel(toolName, undefined, isFinished),
              status: finalStatus,
              iconType: "tool",
              toolName,
            });
          }

          const existingToolPart = accumulatedParts.find(
            (p) => p.type === "tool" && (callId ? p.step.id === callId : p.step.status === "running" || p.step.toolName === toolName)
          );
          if (existingToolPart && existingToolPart.type === "tool") {
            if (label) {
              existingToolPart.step.label = label;
            } else if (isFinished && existingToolPart.step.label) {
              existingToolPart.step.label = existingToolPart.step.label
                .replace(/^Reading\b/i, "Explored")
                .replace(/^Editing\b/i, "Edited")
                .replace(/^Writing\b/i, "Created")
                .replace(/^Running\b/i, "Executed");
            }
            existingToolPart.step.status = finalStatus;
            existingToolPart.step.toolName = toolName;
          } else {
            accumulatedParts.push({
              type: "tool",
              step: {
                id: callId || `${Date.now()}-${Math.random()}`,
                label: label || formatToolStepLabel(toolName, undefined, isFinished),
                status: finalStatus,
                iconType: "tool",
                toolName,
              },
            });
          }

          setOptimisticMessages((prev) =>
            prev.map((m) =>
              m.id === assistantMessageId
                ? {
                    ...m,
                    executionSteps: [...accumulatedSteps],
                    parts: [...accumulatedParts],
                  }
                : m
            )
          );
          refetchFiles();
          reloadOpenTabsContent();

          const isEditingTool = EDIT_FILE_TOOLS.has(toolName.toLowerCase());
          const toolData = event.data || {};
          const targetPath =
            toolData.args?.TargetFile ||
            toolData.args?.path ||
            toolData.args?.targetFile ||
            toolData.targetFile ||
            toolData.path;

          if (isEditingTool && targetPath && typeof targetPath === "string") {
            const fileName = targetPath.split(/[/\\]/).pop();
            if (fileName && fileName.includes(".") && fileName !== "." && fileName !== ".." && fileName !== activeFolder) {
              onOpenFileTab(targetPath, fileName, undefined, true);
              if (isDocumentPath(targetPath) && !producedFilesRef.current.includes(targetPath)) {
                producedFilesRef.current.push(targetPath);
              }
            }
          }

          const lowerTool = toolName.toLowerCase();
          if (lowerTool === "open_document_app" || lowerTool === "open_app") {
            const app = toolData.args?.app || toolData.args?.name || toolData.app;
            const title = toolData.args?.title || toolData.title;
            const path =
              toolData.args?.path ||
              toolData.args?.filePath ||
              toolData.args?.file ||
              toolData.path;
            const content = toolData.args?.content || toolData.content;
            if (app) {
              window.dispatchEvent(
                new CustomEvent("arunika:open-app", {
                  detail: { app, title, path, content },
                })
              );
            }
          }
        } else if (event.type === "open_document_app" && event.data) {
          const app = event.data?.app;
          const title = event.data?.title;
          const path = event.data?.path || event.data?.filePath || event.data?.file;
          const content = event.data?.content;
          if (app) {
            window.dispatchEvent(
              new CustomEvent("arunika:open-app", {
                detail: { app, title, path, content },
              })
            );
          }
        } else if (event.type === "session_updated" || event.type === "session.updated") {
          const sTitle = event.data?.title;
          const sId = event.data?.sessionID || event.data?.sessionId || chatIdToUse;
          if (sTitle && sId) {
            localStorage.setItem(`arunika_chat_name_${sId}`, sTitle);
            window.dispatchEvent(
              new CustomEvent("arunika:session-updated", {
                detail: { sessionId: sId, title: sTitle },
              })
            );
          }
        } else if ((event.type === "question_asked" || event.type === "permission_asked") && event.data) {
          flushThrottledUpdate();
          if (textEndFinalizeTimeout) {
            clearTimeout(textEndFinalizeTimeout);
            textEndFinalizeTimeout = null;
          }
          resetWatchdog(120000);
          const qData: QuestionData = {
            id: event.data?.id || `que_${Date.now()}`,
            sessionID: chatIdToUse,
            questions: event.data?.questions || [],
            answered: false,
          };
          updatePendingQuestion(qData);

          const existingQIdx = accumulatedParts.findIndex((p) => p.type === "question");
          if (existingQIdx >= 0) {
            const prevQ = accumulatedParts[existingQIdx] as { type: "question"; data: QuestionData };
            const finalId =
              qData.id.startsWith("que_")
                ? qData.id
                : prevQ.data?.id?.startsWith("que_")
                ? prevQ.data.id
                : qData.id;
            accumulatedParts[existingQIdx] = { type: "question", data: { ...qData, id: finalId } };
          } else {
            accumulatedParts.push({ type: "question", data: qData });
          }

          setLiveStatus({
            type: "thinking",
            preview: "Waiting for your choice or input...",
          });

          setOptimisticMessages((prev) => {
            const exists = prev.some((m) => m.id === assistantMessageId);
            if (!exists) {
              return [
                ...prev,
                {
                  id: assistantMessageId,
                  role: "assistant",
                  content: accumulatedResponseText,
                  reasoning: accumulatedReasoningText || undefined,
                  createdAt: new Date().toISOString(),
                  executionSteps: accumulatedSteps.length > 0 ? [...accumulatedSteps] : undefined,
                  parts: [...accumulatedParts],
                  question: qData,
                },
              ];
            }
            return prev.map((m) =>
              m.id === assistantMessageId
                ? {
                    ...m,
                    parts: [...accumulatedParts],
                    question: qData,
                  }
                : m
            );
          });
        } else if (event.type === "question_settled") {
          flushThrottledUpdate();
          resetWatchdog(90000);
          updatePendingQuestion(null);
          const reqId = event.data?.id;
          const answer = event.data?.answers?.[0]?.[0];
          for (const p of accumulatedParts) {
            if (p.type === "question" && (!reqId || p.data.id === reqId)) {
              p.data.answered = true;
              if (answer) p.data.selectedAnswer = answer;
            }
          }
          setOptimisticMessages((prev) =>
            prev.map((m) =>
              m.id === assistantMessageId
                ? {
                    ...m,
                    parts: [...accumulatedParts],
                    question: m.question
                      ? {
                          ...m.question,
                          answered: true,
                          selectedAnswer: answer || m.question.selectedAnswer,
                        }
                      : undefined,
                  }
                : m
            )
          );
        } else if (event.type === "text_delta" && event.data) {
          resetWatchdog(90000);
          if (textEndFinalizeTimeout) {
            clearTimeout(textEndFinalizeTimeout);
            textEndFinalizeTimeout = null;
          }
          if (needsTextSeparator && accumulatedResponseText.trim().length > 0) {
            accumulatedResponseText += "\n\n";
            needsTextSeparator = false;
          }
          accumulatedResponseText += event.data;

          let lastTextPart = accumulatedParts[accumulatedParts.length - 1];
          if (!lastTextPart || lastTextPart.type !== "text") {
            lastTextPart = { type: "text", text: "" };
            accumulatedParts.push(lastTextPart);
          }
          lastTextPart.text += event.data;

          const canvasText = extractCanvasContent(accumulatedResponseText);
          if (canvasText) {
            upsertCanvasTab(canvasText, false);
          }

          scheduleThrottledUpdate();
        } else if (event.type === "text_end") {
          flushThrottledUpdate();
          if (event.data && typeof event.data === "string") {
            if (needsTextSeparator && accumulatedResponseText.trim().length > 0) {
              accumulatedResponseText += "\n\n" + event.data;
              needsTextSeparator = false;
            } else if (!accumulatedResponseText) {
              accumulatedResponseText = event.data;
            }
            flushThrottledUpdate();
          }
          const hasToolSteps = accumulatedSteps.some((s) => s.iconType === "tool");
          const hasRunningTool = accumulatedSteps.some((s) => s.status === "running");
          const hasQuestionPart = accumulatedParts.some((p) => p.type === "question");
          if (!hasToolSteps && !hasRunningTool && !hasQuestionPart) {
            if (textEndFinalizeTimeout) clearTimeout(textEndFinalizeTimeout);
            textEndFinalizeTimeout = setTimeout(() => {
              finalizeDone();
            }, 800);
          } else {
            needsTextSeparator = true;
            needsReasoningSeparator = true;
            if (!hasQuestionPart) {
              setLiveStatus({
                type: "thinking",
                preview: "Analyzing data & preparing next response...",
              });
            }
          }
        } else if (event.type === "done") {
          for (const s of accumulatedSteps) {
            if (s.status === "running") {
              s.status = "completed";
              s.label = formatToolStepLabel(s.toolName || "action", undefined, true);
            }
          }
          for (const p of accumulatedParts) {
            if (p.type === "tool" && p.step.status === "running") {
              p.step.status = "completed";
              p.step.label = formatToolStepLabel(p.step.toolName || "action", undefined, true);
            }
          }
          finalizeDone(event.data);
        } else if (event.type === "error") {
          if (currentTurnIdRef.current !== assistantMessageId) return;
          if (textEndFinalizeTimeout) clearTimeout(textEndFinalizeTimeout);
          clearWatchdog();
          isLocalSendingRef.current = false;
          setStreamingState(false);
          setLiveStatus(null);
          try {
            abortCtrl.abort();
          } catch {}
          const errorMsg = event.data?.message || "An error occurred.";
          if (errorMsg.includes("This model is no longer served by the provider.")) {
            markModelRetired(activeModel.id);
          }
          toast.error(errorMsg);
          setOptimisticMessages((prev) =>
            prev.map((m) =>
              m.id === assistantMessageId
                ? { ...m, content: `**Error:** ${errorMsg}` }
                : m
            )
          );
          queryClient.invalidateQueries({ queryKey: ["chat-messages", chatIdToUse] }).then(() => {
            setOptimisticMessages([]);
          });
          processNext();
        }
      }, abortCtrl.signal, activeFolder);

      await sendPrompt(chatIdToUse, userText, {
        files: filesToSend,
        variant: reasoningEffort || "low",
        signal: abortCtrl.signal,
        directory: activeFolder || undefined,
      });
    } catch (err: any) {
      if (rafUpdateId !== null) {
        cancelAnimationFrame(rafUpdateId);
        rafUpdateId = null;
      }
      if (currentTurnIdRef.current !== assistantMessageId) return;
      clearWatchdog();
      console.error("[useWorkstationChat] sendPrompt error:", err);
      toast.error(`Error sending message: ${err?.message || err}`);
      isLocalSendingRef.current = false;
      setStreamingState(false);
      setLiveStatus(null);
      setOptimisticMessages([]);
      try {
        abortCtrl.abort();
      } catch {}
      processNext();
    }
  };

  return {
    chatMessages,
    optimisticMessages,
    liveStatus,
    isStreaming,
    reasoningEffort,
    setReasoningEffort,
    effortOptions: activeTiers,
    activeModel,
    providerModels,
    setActiveModel,
    queuedPrompts,
    messagesEndRef,
    pendingQuestion,
    handleSendMessage,
    handleAnswerQuestion,
    handleCancelStream,
    handleNewChat,
    handleRemoveQueuedPrompt,
    handleCompactSession,
    isCompacting,
    isCompacted,
  };
}




