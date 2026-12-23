import { useCallback, useEffect, useState } from "react";
import { invokeOrDevMock, subscribeTauriEvent } from "../../lib/tauri";
import type {
  AuditClearScope,
  AuditLogEntry,
  AuditLogFilter,
} from "./auditTypes";

const AI_AUDIT_RECORDED_EVENT = "ai-audit-recorded";

export function useAuditLog(enabled: boolean) {
  const [entries, setEntries] = useState<AuditLogEntry[]>([]);
  const [loading, setLoading] = useState(false);
  const [error, setError] = useState<string | null>(null);

  const refresh = useCallback(
    async (filter?: AuditLogFilter) => {
      if (!enabled) {
        return;
      }
      setLoading(true);
      setError(null);
      try {
        const list = await invokeOrDevMock<AuditLogEntry[]>(
          "ai_list_audit_logs",
          { filter: filter ?? null },
          () => [],
        );
        setEntries(list);
      } catch (err) {
        setError(
          err instanceof Error ? err.message : "Failed to load AI audit logs",
        );
      } finally {
        setLoading(false);
      }
    },
    [enabled],
  );

  useEffect(() => {
    if (!enabled) {
      setEntries([]);
      return;
    }

    void refresh();

    return subscribeTauriEvent<AuditLogEntry>(
      AI_AUDIT_RECORDED_EVENT,
      (entry) => {
        setEntries((prev) =>
          prev.some((item) => item.id === entry.id)
            ? prev
            : [entry, ...prev].slice(0, 500),
        );
      },
    );
  }, [enabled, refresh]);

  const clearLogs = useCallback(
    async (scope?: AuditClearScope) => {
      setError(null);
      try {
        await invokeOrDevMock<number>(
          "ai_clear_audit_logs",
          {
            sessionId: scope?.sessionId ?? null,
            host: scope?.host ?? null,
          },
          () => 0,
        );
        setEntries((prev) => {
          if (scope?.sessionId) {
            return prev.filter(
              (entry) =>
                entry.sessionId !== scope.sessionId &&
                entry.sessionShortId !== scope.sessionId,
            );
          }
          if (scope?.host) {
            return prev.filter((entry) => entry.host !== scope.host);
          }
          return [];
        });
      } catch (err) {
        setError(
          err instanceof Error ? err.message : "Failed to clear AI audit logs",
        );
      }
    },
    [],
  );

  return {
    entries,
    loading,
    error,
    refresh,
    clearLogs,
  };
}
