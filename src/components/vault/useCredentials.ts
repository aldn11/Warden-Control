import { useCallback, useEffect, useState } from "react";
import {
  isDevBrowserMockEnabled,
  isTauriRuntime,
  safeInvoke,
} from "../../lib/tauri";
import type { CredentialInput, CredentialSummary } from "./types";

export function useCredentials(vaultUnlocked: boolean) {
  const [credentials, setCredentials] = useState<CredentialSummary[]>([]);
  const [error, setError] = useState<string | null>(null);

  const refresh = useCallback(async () => {
    if (!vaultUnlocked) {
      setCredentials([]);
      return;
    }
    if (!isTauriRuntime()) {
      return;
    }
    try {
      const list = await safeInvoke<CredentialSummary[]>("credentials_list");
      if (list) {
        setCredentials(list);
      }
      setError(null);
    } catch (err) {
      setError(err instanceof Error ? err.message : "Erro ao carregar usuários");
    }
  }, [vaultUnlocked]);

  useEffect(() => {
    void refresh();
  }, [refresh]);

  const createCredential = useCallback(async (input: CredentialInput) => {
    setError(null);
    if (!isTauriRuntime()) {
      if (!isDevBrowserMockEnabled()) {
        throw new Error("Ponte Tauri indisponível para salvar credenciais.");
      }
      const now = new Date().toISOString();
      const created: CredentialSummary = {
        id: crypto.randomUUID(),
        label: input.label.trim(),
        username: input.username.trim(),
        authKind: input.authKind,
        keyPath: input.authKind === "local_key_path" ? (input.keyPath ?? null) : null,
        hasSecret: input.authKind !== "local_key_path",
        hasPassphrase: Boolean(input.passphrase),
        createdAt: now,
        updatedAt: now,
      };
      setCredentials((prev) => [...prev, created]);
      return created;
    }
    const created = await safeInvoke<CredentialSummary>("credentials_create", {
      input,
    });
    if (created) {
      await refresh();
    }
    return created;
  }, [refresh]);

  const updateCredential = useCallback(
    async (id: string, input: CredentialInput) => {
      setError(null);
      if (!isTauriRuntime()) {
        if (!isDevBrowserMockEnabled()) {
          throw new Error("Ponte Tauri indisponível para atualizar credenciais.");
        }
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
                  hasSecret: input.authKind !== "local_key_path",
                  hasPassphrase:
                    input.passphrase !== undefined
                      ? Boolean(input.passphrase)
                      : item.hasPassphrase,
                  updatedAt: now,
                }
              : item,
          ),
        );
        return true;
      }
      await safeInvoke<CredentialSummary>("credentials_update", { id, input });
      await refresh();
      return true;
    },
    [refresh],
  );

  const deleteCredential = useCallback(
    async (id: string) => {
      setError(null);
      if (!isTauriRuntime()) {
        if (!isDevBrowserMockEnabled()) {
          throw new Error("Ponte Tauri indisponível para excluir credenciais.");
        }
        setCredentials((prev) => prev.filter((item) => item.id !== id));
        return;
      }
      await safeInvoke<void>("credentials_delete", { id });
      await refresh();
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
