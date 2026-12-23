import { useCallback, useEffect, useState } from "react";
import { invokeOrDevMock, safeInvoke, safeListen } from "../../lib/tauri";
import type { SessionBookmark } from "../sidebar/types";
import type {
  ActiveSessionInfo,
  AiAccessPolicy,
  SessionPolicyPayload,
  SessionStatusPayload,
  SessionTab,
} from "./types";

const SESSION_STATUS_EVENT = "session-status-changed";
const SESSION_POLICY_EVENT = "session-policy-changed";

function shortIdFromUuid(id: string): string {
  return id.replace(/-/g, "").slice(0, 8);
}

function extractError(err: unknown): string {
  if (typeof err === "object" && err !== null && "message" in err) {
    const msg = (err as { message: unknown }).message;
    if (typeof msg === "string") return msg;
  }
  if (err instanceof Error) return err.message;
  return "Connection error";
}

export function useSessions() {
  const [tabs, setTabs] = useState<SessionTab[]>([]);
  const [activeTabId, setActiveTabId] = useState<string | null>(null);
  const [connectionError, setConnectionError] = useState<string | null>(null);

  useEffect(() => {
    let active = true;
    let unlistenStatus: (() => void) | undefined;
    let unlistenPolicy: (() => void) | undefined;

    void (async () => {
      const stopStatus = await safeListen<SessionStatusPayload>(
        SESSION_STATUS_EVENT,
        (payload) => {
          if (!active) return;
          setTabs((prev) =>
            prev.map((tab) =>
              tab.id === payload.sessionId
                ? {
                    ...tab,
                    status: payload.status,
                    disconnectReason: payload.reason ?? undefined,
                  }
                : tab,
            ),
          );
        },
      );
      if (!active) {
        stopStatus();
        return;
      }
      unlistenStatus = stopStatus;

      const stopPolicy = await safeListen<SessionPolicyPayload>(
        SESSION_POLICY_EVENT,
        (payload) => {
          if (!active) return;
          setTabs((prev) =>
            prev.map((tab) =>
              tab.id === payload.sessionId
                ? {
                    ...tab,
                    aiPolicy: payload.aiPolicy,
                    aiAllowedRoot: payload.aiAllowedRoot ?? null,
                  }
                : tab,
            ),
          );
        },
      );
      if (!active) {
        stopPolicy();
        return;
      }
      unlistenPolicy = stopPolicy;
    })();

    return () => {
      active = false;
      unlistenStatus?.();
      unlistenPolicy?.();
    };
  }, []);

  const openLocalShell = useCallback(
    async (label = "Local Shell", cwd?: string) => {
      setConnectionError(null);
      try {
        const info = await invokeOrDevMock<ActiveSessionInfo>(
          "session_open_local_shell",
          {
            label,
            cwd: cwd ?? null,
            cols: 100,
            rows: 30,
          },
          () => {
            const id = crypto.randomUUID();
            return {
              id,
              shortId: shortIdFromUuid(id),
              bookmarkId: null,
              label,
              protocol: "shell",
              host: "localhost",
              port: 0,
              status: "connected",
              aiPolicy: "OFF",
            };
          },
        );
        setTabs((prev) => [...prev, info]);
        setActiveTabId(info.id);
        return info;
      } catch (err) {
        setConnectionError(extractError(err));
        return null;
      }
    },
    [],
  );

  const openBookmark = useCallback(async (bookmark: SessionBookmark) => {
    setConnectionError(null);
    try {
      const info = await invokeOrDevMock<ActiveSessionInfo>(
        "session_open_bookmark",
        {
          bookmarkId: bookmark.id,
          cols: 100,
          rows: 30,
        },
        () => {
          const id = crypto.randomUUID();
          return {
            id,
            shortId: shortIdFromUuid(id),
            bookmarkId: bookmark.id,
            label: bookmark.name,
            protocol: bookmark.protocol,
            host: bookmark.host,
            port: bookmark.port,
            status: "connected",
            aiPolicy: "OFF",
          };
        },
      );
      setTabs((prev) => [...prev, info]);
      setActiveTabId(info.id);
      return info;
    } catch (err) {
      setConnectionError(extractError(err));
      return null;
    }
  }, []);

  const closeTab = useCallback(
    async (sessionId: string) => {
      try {
        await safeInvoke<void>("session_close", { sessionId });
      } catch {
        // Session may already be closed
      }
      setTabs((prev) => {
        const next = prev.filter((t) => t.id !== sessionId);
        if (activeTabId === sessionId) {
          setActiveTabId(next[next.length - 1]?.id ?? null);
        }
        return next;
      });
    },
    [activeTabId],
  );

  const reconnectTab = useCallback(
    async (tab: SessionTab, bookmarks: ReadonlyArray<SessionBookmark>) => {
      await closeTab(tab.id);
      if (tab.bookmarkId) {
        const bm = bookmarks.find((b) => b.id === tab.bookmarkId);
        if (bm) {
          await openBookmark(bm);
          return;
        }
      }
      await openLocalShell(tab.label);
    },
    [closeTab, openBookmark, openLocalShell],
  );

  const setAiPolicy = useCallback(
    async (sessionId: string, policy: AiAccessPolicy) => {
      setConnectionError(null);
      try {
        const current = tabs.find((t) => t.id === sessionId);
        const updated = await invokeOrDevMock<ActiveSessionInfo>(
          "session_set_ai_policy",
          {
            sessionId,
            policy,
          },
          () => ({
            ...(current ?? {
              id: sessionId,
              shortId: shortIdFromUuid(sessionId),
              bookmarkId: null,
              label: "SSH",
              protocol: "ssh" as const,
              host: "localhost",
              port: 22,
              status: "connected" as const,
            }),
            aiPolicy: policy,
          }),
        );
        setTabs((prev) =>
          prev.map((tab) =>
            tab.id === sessionId
              ? {
                  ...tab,
                  aiPolicy: updated.aiPolicy,
                  aiAllowedRoot: updated.aiAllowedRoot ?? tab.aiAllowedRoot ?? null,
                }
              : tab,
          ),
        );
      } catch (err) {
        setConnectionError(extractError(err));
      }
    },
    [tabs],
  );

  const setAiScope = useCallback(
    async (sessionId: string, allowedRoot: string | null) => {
      setConnectionError(null);
      try {
        const current = tabs.find((t) => t.id === sessionId);
        const updated = await invokeOrDevMock<ActiveSessionInfo>(
          "session_set_ai_scope",
          {
            sessionId,
            allowedRoot,
          },
          () => ({
            ...(current ?? {
              id: sessionId,
              shortId: shortIdFromUuid(sessionId),
              bookmarkId: null,
              label: "SSH",
              protocol: "ssh" as const,
              host: "localhost",
              port: 22,
              status: "connected" as const,
              aiPolicy: "OFF" as const,
            }),
            aiAllowedRoot: allowedRoot,
          }),
        );
        setTabs((prev) =>
          prev.map((tab) =>
            tab.id === sessionId
              ? { ...tab, aiAllowedRoot: updated.aiAllowedRoot ?? null }
              : tab,
          ),
        );
      } catch (err) {
        setConnectionError(extractError(err));
      }
    },
    [tabs],
  );

  const sendInput = useCallback(async (sessionId: string, data: string) => {
    try {
      await invokeOrDevMock<void>(
        "session_write_input",
        { sessionId, data },
        () => undefined,
      );
    } catch (err) {
      setConnectionError(extractError(err));
    }
  }, []);

  return {
    tabs,
    activeTabId,
    connectionError,
    clearConnectionError: () => setConnectionError(null),
    selectTab: setActiveTabId,
    openLocalShell,
    openBookmark,
    closeTab,
    reconnectTab,
    setAiPolicy,
    setAiScope,
    sendInput,
  };
}
