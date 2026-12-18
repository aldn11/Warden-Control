import { useCallback, useEffect, useState } from "react";
import {
  isDevBrowserMockEnabled,
  isTauriRuntime,
  safeInvoke,
} from "../../lib/tauri";
import type { VaultStatus } from "./types";

const LOCKED_VAULT_STATUS: VaultStatus = {
  initialized: false,
  unlocked: false,
  autoLockMinutes: null,
  vaultPath: "",
};

const DEV_BROWSER_VAULT: VaultStatus = {
  initialized: true,
  unlocked: true,
  autoLockMinutes: null,
  vaultPath: "memory://browser-dev",
};

const TAURI_UNAVAILABLE_ERROR =
  "Ponte Tauri indisponível. Não é possível acessar o Cofre com segurança fora do aplicativo desktop.";

function extractErrorMessage(err: unknown): string {
  if (typeof err === "object" && err !== null && "message" in err) {
    const msg = (err as { message: unknown }).message;
    if (typeof msg === "string") {
      return msg;
    }
  }
  if (err instanceof Error) {
    return err.message;
  }
  return "Erro inesperado no Cofre";
}

export function useVault() {
  const [status, setStatus] = useState<VaultStatus>(() =>
    isDevBrowserMockEnabled() ? DEV_BROWSER_VAULT : LOCKED_VAULT_STATUS,
  );
  const [loading, setLoading] = useState<boolean>(isTauriRuntime());
  const [error, setError] = useState<string | null>(() =>
    !isTauriRuntime() && !isDevBrowserMockEnabled()
      ? TAURI_UNAVAILABLE_ERROR
      : null,
  );

  const refresh = useCallback(async () => {
    if (!isTauriRuntime()) {
      if (!isDevBrowserMockEnabled()) {
        setStatus(LOCKED_VAULT_STATUS);
        setError(TAURI_UNAVAILABLE_ERROR);
      }
      setLoading(false);
      return;
    }
    try {
      const next = await safeInvoke<VaultStatus>("vault_status");
      if (next) {
        setStatus(next);
      }
      setError(null);
    } catch (err) {
      setError(extractErrorMessage(err));
    } finally {
      setLoading(false);
    }
  }, []);

  useEffect(() => {
    void refresh();
  }, [refresh]);

  const lockVault = useCallback(async () => {
    if (!isTauriRuntime()) {
      setStatus((prev) => ({ ...prev, unlocked: false }));
      return;
    }
    const next = await safeInvoke<VaultStatus>("vault_lock");
    if (next) {
      setStatus(next);
    }
  }, []);

  // Optional inactivity auto-lock (disabled by default when autoLockMinutes === null)
  useEffect(() => {
    if (!status.unlocked || status.autoLockMinutes === null) {
      return;
    }
    const timeoutMs = status.autoLockMinutes * 60_000;
    let timer = window.setTimeout(() => {
      void lockVault();
    }, timeoutMs);

    const resetTimer = () => {
      window.clearTimeout(timer);
      timer = window.setTimeout(() => {
        void lockVault();
      }, timeoutMs);
    };

    window.addEventListener("keydown", resetTimer);
    window.addEventListener("pointerdown", resetTimer);
    return () => {
      window.clearTimeout(timer);
      window.removeEventListener("keydown", resetTimer);
      window.removeEventListener("pointerdown", resetTimer);
    };
  }, [status.unlocked, status.autoLockMinutes, lockVault]);

  const createVault = useCallback(async (masterPassword: string) => {
    setError(null);
    if (!isTauriRuntime()) {
      if (isDevBrowserMockEnabled()) {
        setStatus((prev) => ({ ...prev, initialized: true, unlocked: true }));
        return true;
      }
      setError(TAURI_UNAVAILABLE_ERROR);
      return false;
    }
    try {
      const next = await safeInvoke<VaultStatus>("vault_create", {
        masterPassword,
      });
      if (next) {
        setStatus(next);
      }
      return true;
    } catch (err) {
      setError(extractErrorMessage(err));
      return false;
    }
  }, []);

  const unlockVault = useCallback(async (masterPassword: string) => {
    setError(null);
    if (!isTauriRuntime()) {
      if (isDevBrowserMockEnabled()) {
        setStatus((prev) => ({ ...prev, unlocked: true }));
        return true;
      }
      setError(TAURI_UNAVAILABLE_ERROR);
      return false;
    }
    try {
      const next = await safeInvoke<VaultStatus>("vault_unlock", {
        masterPassword,
      });
      if (next) {
        setStatus(next);
      }
      return true;
    } catch (err) {
      setError(extractErrorMessage(err));
      return false;
    }
  }, []);

  const setAutoLockMinutes = useCallback(async (minutes: number | null) => {
    setError(null);
    if (!isTauriRuntime()) {
      if (isDevBrowserMockEnabled()) {
        setStatus((prev) => ({ ...prev, autoLockMinutes: minutes }));
        return true;
      }
      setError(TAURI_UNAVAILABLE_ERROR);
      return false;
    }
    try {
      const next = await safeInvoke<VaultStatus>("vault_set_auto_lock", {
        minutes,
      });
      if (next) {
        setStatus(next);
      }
      return true;
    } catch (err) {
      setError(extractErrorMessage(err));
      return false;
    }
  }, []);

  const exportBackup = useCallback(async (destination: string) => {
    setError(null);
    if (!isTauriRuntime()) {
      if (isDevBrowserMockEnabled()) {
        return true;
      }
      setError(TAURI_UNAVAILABLE_ERROR);
      return false;
    }
    try {
      await safeInvoke<void>("vault_export_backup", { destination });
      return true;
    } catch (err) {
      setError(extractErrorMessage(err));
      return false;
    }
  }, []);

  const importBackup = useCallback(async (source: string) => {
    setError(null);
    if (!isTauriRuntime()) {
      if (isDevBrowserMockEnabled()) {
        setStatus((prev) => ({ ...prev, initialized: true, unlocked: false }));
        return true;
      }
      setError(TAURI_UNAVAILABLE_ERROR);
      return false;
    }
    try {
      const next = await safeInvoke<VaultStatus>("vault_import_backup", {
        source,
      });
      if (next) {
        setStatus(next);
      }
      return true;
    } catch (err) {
      setError(extractErrorMessage(err));
      return false;
    }
  }, []);

  return {
    status,
    loading,
    error,
    createVault,
    unlockVault,
    lockVault,
    setAutoLockMinutes,
    exportBackup,
    importBackup,
    refresh,
  };
}
