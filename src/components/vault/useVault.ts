import { useCallback, useEffect, useState } from "react";
import { invokeOrDevMock, isDevBrowserMockEnabled } from "../../lib/tauri";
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
  return "Unexpected Vault error";
}

export function useVault() {
  const [status, setStatus] = useState<VaultStatus>(() =>
    isDevBrowserMockEnabled() ? DEV_BROWSER_VAULT : LOCKED_VAULT_STATUS,
  );
  const [loading, setLoading] = useState<boolean>(!isDevBrowserMockEnabled());
  const [error, setError] = useState<string | null>(null);

  const refresh = useCallback(async () => {
    try {
      const next = await invokeOrDevMock<VaultStatus>(
        "vault_status",
        undefined,
        () => DEV_BROWSER_VAULT,
      );
      setStatus(next);
      setError(null);
    } catch (err) {
      setStatus(LOCKED_VAULT_STATUS);
      setError(extractErrorMessage(err));
    } finally {
      setLoading(false);
    }
  }, []);

  useEffect(() => {
    void refresh();
  }, [refresh]);

  const lockVault = useCallback(async () => {
    try {
      const next = await invokeOrDevMock<VaultStatus>(
        "vault_lock",
        undefined,
        () => ({ ...status, unlocked: false }),
      );
      setStatus(next);
    } catch {
      setStatus((prev) => ({ ...prev, unlocked: false }));
    }
  }, [status]);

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

  const createVault = useCallback(
    async (masterPassword: string) => {
      setError(null);
      try {
        const next = await invokeOrDevMock<VaultStatus>(
          "vault_create",
          { masterPassword },
          () => ({ ...status, initialized: true, unlocked: true }),
        );
        setStatus(next);
        return true;
      } catch (err) {
        setError(extractErrorMessage(err));
        return false;
      }
    },
    [status],
  );

  const unlockVault = useCallback(
    async (masterPassword: string) => {
      setError(null);
      try {
        const next = await invokeOrDevMock<VaultStatus>(
          "vault_unlock",
          { masterPassword },
          () => ({ ...status, unlocked: true }),
        );
        setStatus(next);
        return true;
      } catch (err) {
        setError(extractErrorMessage(err));
        return false;
      }
    },
    [status],
  );

  const setAutoLockMinutes = useCallback(
    async (minutes: number | null) => {
      setError(null);
      try {
        const next = await invokeOrDevMock<VaultStatus>(
          "vault_set_auto_lock",
          { minutes },
          () => ({ ...status, autoLockMinutes: minutes }),
        );
        setStatus(next);
        return true;
      } catch (err) {
        setError(extractErrorMessage(err));
        return false;
      }
    },
    [status],
  );

  const exportBackup = useCallback(async (destination: string) => {
    setError(null);
    try {
      await invokeOrDevMock<void>(
        "vault_export_backup",
        { destination },
        () => undefined,
      );
      return true;
    } catch (err) {
      setError(extractErrorMessage(err));
      return false;
    }
  }, []);

  const importBackup = useCallback(
    async (source: string) => {
      setError(null);
      try {
        const next = await invokeOrDevMock<VaultStatus>(
          "vault_import_backup",
          { source },
          () => ({ ...status, initialized: true, unlocked: false }),
        );
        setStatus(next);
        return true;
      } catch (err) {
        setError(extractErrorMessage(err));
        return false;
      }
    },
    [status],
  );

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
