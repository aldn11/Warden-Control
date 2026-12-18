import { useCallback, useEffect, useState } from "react";
import {
  isDevBrowserMockEnabled,
  isTauriRuntime,
  safeInvoke,
} from "../../lib/tauri";
import {
  DEFAULT_PROTOCOL_CATALOG,
  type BookmarkInput,
  type ProtocolMetadata,
  type SessionBookmark,
} from "./types";

export function useBookmarks(vaultUnlocked: boolean) {
  const [protocols, setProtocols] = useState<ReadonlyArray<ProtocolMetadata>>(
    DEFAULT_PROTOCOL_CATALOG,
  );
  const [bookmarks, setBookmarks] = useState<SessionBookmark[]>([]);

  useEffect(() => {
    void (async () => {
      const list = await safeInvoke<ProtocolMetadata[]>("protocols_list");
      if (list && list.length > 0) {
        setProtocols(list);
      }
    })();
  }, []);

  const refresh = useCallback(async () => {
    if (!vaultUnlocked) {
      setBookmarks([]);
      return;
    }
    if (!isTauriRuntime()) {
      return;
    }
    const list = await safeInvoke<SessionBookmark[]>("bookmarks_list");
    if (list) {
      setBookmarks(list);
    }
  }, [vaultUnlocked]);

  useEffect(() => {
    void refresh();
  }, [refresh]);

  const createBookmark = useCallback(
    async (input: BookmarkInput) => {
      if (!isTauriRuntime()) {
        if (!isDevBrowserMockEnabled()) {
          throw new Error("Ponte Tauri indisponível para salvar bookmarks.");
        }
        const now = new Date().toISOString();
        const created: SessionBookmark = {
          id: crypto.randomUUID(),
          name: input.name.trim(),
          folder: input.folder?.trim() || null,
          protocol: input.protocol,
          host: input.host.trim(),
          port: input.port,
          credentialId: input.credentialId || null,
          createdAt: now,
          updatedAt: now,
        };
        setBookmarks((prev) => [...prev, created]);
        return created;
      }
      const created = await safeInvoke<SessionBookmark>("bookmarks_create", {
        input,
      });
      await refresh();
      return created;
    },
    [refresh],
  );

  const updateBookmark = useCallback(
    async (id: string, input: BookmarkInput) => {
      if (!isTauriRuntime()) {
        if (!isDevBrowserMockEnabled()) {
          throw new Error("Ponte Tauri indisponível para atualizar bookmarks.");
        }
        const now = new Date().toISOString();
        setBookmarks((prev) =>
          prev.map((bm) =>
            bm.id === id
              ? {
                  ...bm,
                  name: input.name.trim(),
                  folder: input.folder?.trim() || null,
                  protocol: input.protocol,
                  host: input.host.trim(),
                  port: input.port,
                  credentialId: input.credentialId || null,
                  updatedAt: now,
                }
              : bm,
          ),
        );
        return;
      }
      await safeInvoke<SessionBookmark>("bookmarks_update", { id, input });
      await refresh();
    },
    [refresh],
  );

  const deleteBookmark = useCallback(
    async (id: string) => {
      if (!isTauriRuntime()) {
        if (!isDevBrowserMockEnabled()) {
          throw new Error("Ponte Tauri indisponível para excluir bookmarks.");
        }
        setBookmarks((prev) => prev.filter((bm) => bm.id !== id));
        return;
      }
      await safeInvoke<void>("bookmarks_delete", { id });
      await refresh();
    },
    [refresh],
  );

  return {
    protocols,
    bookmarks,
    refresh,
    createBookmark,
    updateBookmark,
    deleteBookmark,
  };
}
