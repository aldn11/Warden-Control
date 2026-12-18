import { useCallback, useEffect, useState } from "react";
import { invokeOrDevMock, safeInvoke } from "../../lib/tauri";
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
      let createdViaMock = false;
      const created = await invokeOrDevMock<SessionBookmark>(
        "bookmarks_create",
        { input },
        () => {
          createdViaMock = true;
          const now = new Date().toISOString();
          const mockBookmark: SessionBookmark = {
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
          setBookmarks((prev) => [...prev, mockBookmark]);
          return mockBookmark;
        },
      );
      if (!createdViaMock) {
        await refresh();
      }
      return created;
    },
    [refresh],
  );

  const updateBookmark = useCallback(
    async (id: string, input: BookmarkInput) => {
      let updatedViaMock = false;
      await invokeOrDevMock<SessionBookmark | void>(
        "bookmarks_update",
        { id, input },
        () => {
          updatedViaMock = true;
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
        },
      );
      if (!updatedViaMock) {
        await refresh();
      }
    },
    [refresh],
  );

  const deleteBookmark = useCallback(
    async (id: string) => {
      let deletedViaMock = false;
      await invokeOrDevMock<void>("bookmarks_delete", { id }, () => {
        deletedViaMock = true;
        setBookmarks((prev) => prev.filter((bm) => bm.id !== id));
      });
      if (!deletedViaMock) {
        await refresh();
      }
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
