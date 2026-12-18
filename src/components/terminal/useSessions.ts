import { useCallback, useEffect, useState } from "react";
import {
  isDevBrowserMockEnabled,
  isTauriRuntime,
  safeInvoke,
  safeListen,
} from "../../lib/tauri";
import type { SessionBookmark } from "../sidebar/types";
import type {
  ActiveSessionInfo,
  SessionStatusPayload,
  SessionTab,
} from "./types";

const SESSION_STATUS_EVENT = "session-status-changed";

function extractError(err: unknown): string {
  if (typeof err === "object" && err !== null && "message" in err) {
    const msg = (err as { message: unknown }).message;
    if (typeof msg === "string") return msg;
  }
  if (err instanceof Error) return err.message;
  return "Erro de conexão";
}

export function useSessions() {
  const [tabs, setTabs] = useState<SessionTab[]>([]);
  const [activeTabId, setActiveTabId] = useState<string | null>(null);
  const [connectionError, setConnectionError] = useState<string | null>(null);

  useEffect(() => {
    let active = true;
    let unlisten: (() => void) | undefined;

    void (async () => {
      unlisten = await safeListen<SessionStatusPayload>(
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
    })();

    return () => {
      active = false;
      unlisten?.();
    };
  }, []);

  const openLocalShell = useCallback(async (label = "Shell Local") => {
    setConnectionError(null);
    if (!isTauriRuntime()) {
      if (!isDevBrowserMockEnabled()) {
        setConnectionError(
          "Ponte Tauri indisponível para abrir sessões de terminal.",
        );
        return null;
      }
      const fake: SessionTab = {
        id: crypto.randomUUID(),
        bookmarkId: null,
        label,
        protocol: "shell",
        host: "localhost",
        port: 0,
        status: "connected",
        aiPolicy: "OFF",
      };
      setTabs((prev) => [...prev, fake]);
      setActiveTabId(fake.id);
      return fake;
    }

    try {
      const info = await safeInvoke<ActiveSessionInfo>(
        "session_open_local_shell",
        {
          label,
          cols: 100,
          rows: 30,
        },
      );
      if (info) {
        setTabs((prev) => [...prev, info]);
        setActiveTabId(info.id);
      }
      return info;
    } catch (err) {
      setConnectionError(extractError(err));
      return null;
    }
  }, []);

  const openBookmark = useCallback(async (bookmark: SessionBookmark) => {
    setConnectionError(null);
    if (!isTauriRuntime()) {
      if (!isDevBrowserMockEnabled()) {
        setConnectionError(
          "Ponte Tauri indisponível para abrir sessões remotas.",
        );
        return null;
      }
      const fake: SessionTab = {
        id: crypto.randomUUID(),
        bookmarkId: bookmark.id,
        label: bookmark.name,
        protocol: bookmark.protocol,
        host: bookmark.host,
        port: bookmark.port,
        status: "connected",
        aiPolicy: "OFF",
      };
      setTabs((prev) => [...prev, fake]);
      setActiveTabId(fake.id);
      return fake;
    }

    try {
      const info = await safeInvoke<ActiveSessionInfo>(
        "session_open_bookmark",
        {
          bookmarkId: bookmark.id,
          cols: 100,
          rows: 30,
        },
      );
      if (info) {
        setTabs((prev) => [...prev, info]);
        setActiveTabId(info.id);
      }
      return info;
    } catch (err) {
      setConnectionError(extractError(err));
      return null;
    }
  }, []);

  const closeTab = useCallback(
    async (sessionId: string) => {
      if (isTauriRuntime()) {
        try {
          await safeInvoke<void>("session_close", { sessionId });
        } catch {
          // Session may already be closed
        }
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
  };
}
