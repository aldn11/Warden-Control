import { useCallback, useEffect, useState } from "react";
import { invokeOrDevMock, safeInvoke } from "../../lib/tauri";
import type { CredentialInput, CredentialSummary } from "./types";

export function useCredentials(vaultUnlocked: boolean) {
  const [credentials, setCredentials] = useState<CredentialSummary[]>([]);
  const [error, setError] = useState<string | null>(null);

  const refresh = useCallback(async () => {
    if (!vaultUnlocked) {
      setCredentials([]);
      return;
    }
    try {
      const list = await safeInvoke<CredentialSummary[]>("credentials_list");
      if (list) {
        setCredentials(list);
      }
      setError(null);
    } catch (err) {
      setError(
        err instanceof Error ? err.message : "Failed to load credentials",
      );
    }
  }, [vaultUnlocked]);

  useEffect(() => {
    void refresh();
  }, [refresh]);

  const createCredential = useCallback(
    async (input: CredentialInput) => {
      setError(null);
      let createdViaMock = false;
      const created = await invokeOrDevMock<CredentialSummary>(
        "credentials_create",
        { input },
        () => {
          createdViaMock = true;
          const now = new Date().toISOString();
          const mockItem: CredentialSummary = {
            id: crypto.randomUUID(),
            label: input.label.trim(),
            username: input.username.trim(),
            authKind: input.authKind,
            keyPath:
              input.authKind === "local_key_path"
                ? (input.keyPath ?? null)
                : null,
            hasSecret:
              input.authKind === "password" ||
              input.authKind === "imported_key",
            hasPassphrase: Boolean(input.passphrase),
            createdAt: now,
            updatedAt: now,
          };
          setCredentials((prev) => [...prev, mockItem]);
          return mockItem;
        },
      );
      if (!createdViaMock) {
        await refresh();
      }
      return created;
    },
    [refresh],
  );

  const updateCredential = useCallback(
    async (id: string, input: CredentialInput) => {
      setError(null);
      let updatedViaMock = false;
      await invokeOrDevMock<CredentialSummary | void>(
        "credentials_update",
        { id, input },
        () => {
          updatedViaMock = true;
          const now = new Date().toISOString();
          setCredentials((prev) =>
            prev.map((item) =>
              item.id === id
                ? {
                    ...item,
                    label: input.label.trim(),
                    username: input.username.trim(),
                    authKind: input.authKind,
                    keyPath:
                      input.authKind === "local_key_path"
                        ? (input.keyPath ?? null)
                        : null,
                    hasSecret:
                      input.authKind === "password" ||
                      input.authKind === "imported_key",
                    hasPassphrase:
                      input.passphrase !== undefined
                        ? Boolean(input.passphrase)
                        : item.hasPassphrase,
                    updatedAt: now,
                  }
                : item,
            ),
          );
        },
      );
      if (!updatedViaMock) {
        await refresh();
      }
      return true;
    },
    [refresh],
  );

  const deleteCredential = useCallback(
    async (id: string) => {
      setError(null);
      let deletedViaMock = false;
      await invokeOrDevMock<void>("credentials_delete", { id }, () => {
        deletedViaMock = true;
        setCredentials((prev) => prev.filter((item) => item.id !== id));
      });
      if (!deletedViaMock) {
        await refresh();
      }
    },
    [refresh],
  );

  return {
    credentials,
    error,
    refresh,
    createCredential,
    updateCredential,
    deleteCredential,
  };
}
