import {
  CheckCircle2,
  RefreshCw,
  ScrollText,
  Search,
  ShieldAlert,
  ShieldCheck,
  Trash2,
  X,
} from "lucide-react";
import { useEffect, useMemo, useRef, useState } from "react";
import { useModalDialog } from "../../lib/useModalDialog";
import type {
  AuditClassification,
  AuditClearScope,
  AuditDecision,
  AuditLogEntry,
  AuditLogFilter,
  AuditTargetFilter,
} from "./auditTypes";

interface AuditLogModalProps {
  open: boolean;
  entries: ReadonlyArray<AuditLogEntry>;
  loading: boolean;
  error: string | null;
  activeSessionId?: string | null;
  onRefresh: (filter?: AuditLogFilter) => void | Promise<void>;
  onClear: (scope?: AuditClearScope) => void | Promise<void>;
  onClose: () => void;
}

const DECISION_LABELS: Record<AuditDecision, string> = {
  AUTO_ALLOWED: "Auto-allowed",
  APPROVED: "Approved",
  EDITED_AND_APPROVED: "Edited & Approved",
  DENIED: "Denied",
  POLICY_BLOCKED: "Policy Blocked",
  CANCELLED: "Cancelled",
  SUDO_CANCELLED: "Sudo Cancelled",
  ERROR: "Error",
};

const DECISION_OPTIONS: ReadonlyArray<{
  value: "ALL" | AuditDecision;
  label: string;
}> = [
  { value: "ALL", label: "All decisions" },
  ...(Object.entries(DECISION_LABELS) as [AuditDecision, string][]).map(
    ([value, label]) => ({ value, label }),
  ),
];

const CLASSIFICATION_OPTIONS: ReadonlyArray<{
  value: "ALL" | AuditClassification;
  label: string;
}> = [
  { value: "ALL", label: "All AST classes" },
  { value: "SAFE_READ", label: "SAFE_READ" },
  { value: "REQUIRES_APPROVAL", label: "REQUIRES_APPROVAL" },
  { value: "PARSE_ERROR", label: "PARSE_ERROR" },
];

function decisionColor(decision: AuditDecision): string {
  switch (decision) {
    case "AUTO_ALLOWED":
    case "APPROVED":
      return "var(--wc-success)";
    case "EDITED_AND_APPROVED":
      return "var(--wc-accent)";
    case "DENIED":
    case "POLICY_BLOCKED":
    case "ERROR":
      return "var(--wc-error)";
    case "CANCELLED":
    case "SUDO_CANCELLED":
      return "var(--wc-warning)";
  }
}

function formatTimestamp(iso: string): string {
  const date = new Date(iso);
  if (Number.isNaN(date.getTime())) {
    return iso;
  }
  return date.toLocaleString(undefined, {
    month: "2-digit",
    day: "2-digit",
    hour: "2-digit",
    minute: "2-digit",
    second: "2-digit",
  });
}

function buildBackendFilter(
  targetFilter: AuditTargetFilter,
  decisionFilter: "ALL" | AuditDecision,
  classificationFilter: "ALL" | AuditClassification,
  search: string,
): AuditLogFilter {
  const filter: AuditLogFilter = { limit: 500 };
  if (targetFilter.kind === "session") {
    filter.sessionId = targetFilter.sessionId;
  } else if (targetFilter.kind === "host") {
    filter.host = targetFilter.host;
  }
  if (decisionFilter !== "ALL") {
    filter.decision = decisionFilter;
  }
  if (classificationFilter !== "ALL") {
    filter.classification = classificationFilter;
  }
  const trimmedSearch = search.trim();
  if (trimmedSearch) {
    filter.search = trimmedSearch;
  }
  return filter;
}

function matchesAuditFilter(
  entry: AuditLogEntry,
  filter: AuditLogFilter,
): boolean {
  if (
    filter.sessionId &&
    entry.sessionId !== filter.sessionId &&
    entry.sessionShortId !== filter.sessionId
  ) {
    return false;
  }
  if (filter.host && entry.host !== filter.host) {
    return false;
  }
  if (filter.decision && entry.decision !== filter.decision) {
    return false;
  }
  if (filter.classification && entry.classification !== filter.classification) {
    return false;
  }
  if (filter.search) {
    const query = filter.search.toLowerCase();
    const haystack = [
      entry.command,
      entry.executedCommand ?? "",
      entry.sessionLabel,
      entry.host,
      entry.cwd ?? "",
      entry.detail ?? "",
    ]
      .join(" ")
      .toLowerCase();
    if (!haystack.includes(query)) {
      return false;
    }
  }
  return true;
}

function toClearScope(targetFilter: AuditTargetFilter): AuditClearScope | undefined {
  switch (targetFilter.kind) {
    case "session":
      return { sessionId: targetFilter.sessionId };
    case "host":
      return { host: targetFilter.host };
    case "all":
      return undefined;
  }
}

function AuditLogEntryCard({ entry }: { entry: AuditLogEntry }) {
  const wasEdited =
    entry.executedCommand !== null && entry.executedCommand !== entry.command;
  const isSafe = entry.classification === "SAFE_READ";

  return (
    <article
      data-testid={`audit-entry-${entry.id}`}
      className="rounded border p-2.5 text-xs"
      style={{
        backgroundColor: "var(--wc-bg)",
        borderColor: "var(--wc-border)",
      }}
    >
      <div className="flex flex-wrap items-center justify-between gap-2">
        <div className="flex flex-wrap items-center gap-2">
          <span
            className="font-mono text-[11px]"
            style={{ color: "var(--wc-fg-muted)" }}
            title={entry.timestamp}
          >
            {formatTimestamp(entry.timestamp)}
          </span>
          <span className="font-semibold">{entry.sessionLabel}</span>
          {entry.host && (
            <span
              className="font-mono text-[11px]"
              style={{ color: "var(--wc-fg-muted)" }}
            >
              {entry.host}:{entry.port}
            </span>
          )}
        </div>

        <div className="flex flex-wrap items-center gap-1.5">
          <span
            className="inline-flex items-center gap-1 rounded px-1.5 py-0.5 font-mono text-[10px] font-medium"
            style={{
              backgroundColor: "var(--wc-bg-surface)",
              color: isSafe ? "var(--wc-success)" : "var(--wc-warning)",
            }}
          >
            {isSafe ? (
              <ShieldCheck className="h-3 w-3" />
            ) : (
              <ShieldAlert className="h-3 w-3" />
            )}
            <span>{entry.classification}</span>
          </span>

          <span
            className="inline-flex items-center gap-1 rounded px-1.5 py-0.5 text-[10px] font-semibold"
            style={{
              backgroundColor: "var(--wc-bg-surface)",
              color: decisionColor(entry.decision),
            }}
          >
            {entry.decision === "AUTO_ALLOWED" ||
            entry.decision === "APPROVED" ? (
              <CheckCircle2 className="h-3 w-3" />
            ) : null}
            <span>{DECISION_LABELS[entry.decision]}</span>
          </span>

          <span
            className="rounded px-1.5 py-0.5 font-mono text-[10px]"
            style={{
              backgroundColor: "var(--wc-bg-surface)",
              color:
                entry.exitCode === 0
                  ? "var(--wc-success)"
                  : entry.exitCode !== null
                    ? "var(--wc-error)"
                    : "var(--wc-fg-muted)",
            }}
          >
            exit: {entry.exitCode !== null ? entry.exitCode : "—"}
          </span>
        </div>
      </div>

      <div
        className="mt-2 overflow-x-auto rounded px-2.5 py-1.5 font-mono text-[11px]"
        style={{
          backgroundColor: "var(--wc-bg-surface)",
          color: "var(--wc-fg)",
        }}
      >
        {entry.cwd && (
          <div
            className="mb-1 text-[10px]"
            style={{ color: "var(--wc-fg-muted)" }}
          >
            cwd: {entry.cwd}
          </div>
        )}
        <div>$ {entry.command}</div>
        {wasEdited && (
          <div
            className="mt-1 border-t pt-1"
            style={{
              borderColor: "var(--wc-border)",
              color: "var(--wc-accent)",
            }}
          >
            edited → $ {entry.executedCommand}
          </div>
        )}
      </div>

      {entry.detail && (
        <div
          className="mt-1.5 text-[11px]"
          style={{ color: "var(--wc-fg-muted)" }}
        >
          {entry.detail}
        </div>
      )}
    </article>
  );
}

export function AuditLogModal({
  open,
  entries,
  loading,
  error,
  activeSessionId,
  onRefresh,
  onClear,
  onClose,
}: AuditLogModalProps) {
  const [search, setSearch] = useState("");
  const [targetFilter, setTargetFilter] = useState<AuditTargetFilter>({
    kind: "all",
  });
  const [decisionFilter, setDecisionFilter] = useState<"ALL" | AuditDecision>(
    "ALL",
  );
  const [classificationFilter, setClassificationFilter] = useState<
    "ALL" | AuditClassification
  >("ALL");
  const [confirmClear, setConfirmClear] = useState(false);
  const [knownServers, setKnownServers] = useState<ReadonlyArray<[string, string]>>(
    [],
  );

  const searchInputRef = useRef<HTMLInputElement>(null);
  const onRefreshRef = useRef(onRefresh);

  useEffect(() => {
    onRefreshRef.current = onRefresh;
  }, [onRefresh]);

  useModalDialog({
    open,
    onEscape: () => {
      setConfirmClear(false);
      onClose();
    },
    initialFocusRef: searchInputRef,
  });

  const activeFilter = useMemo(
    () =>
      buildBackendFilter(
        targetFilter,
        decisionFilter,
        classificationFilter,
        search,
      ),
    [targetFilter, decisionFilter, classificationFilter, search],
  );

  const isUnfiltered =
    targetFilter.kind === "all" &&
    decisionFilter === "ALL" &&
    classificationFilter === "ALL" &&
    search.trim() === "";

  useEffect(() => {
    setKnownServers((prev) => {
      const merged = new Map<string, string>(isUnfiltered ? [] : prev);
      for (const entry of entries) {
        if (entry.host && !merged.has(entry.host)) {
          merged.set(entry.host, `${entry.sessionLabel} (${entry.host})`);
        }
      }
      return Array.from(merged.entries());
    });
  }, [entries, isUnfiltered]);

  useEffect(() => {
    if (!open) {
      return;
    }
    const timer = window.setTimeout(() => {
      void onRefreshRef.current(activeFilter);
    }, 150);
    return () => window.clearTimeout(timer);
  }, [open, activeFilter]);

  const serverOptions = useMemo(() => {
    const merged = new Map<string, string>(knownServers);
    for (const entry of entries) {
      if (entry.host && !merged.has(entry.host)) {
        merged.set(entry.host, `${entry.sessionLabel} (${entry.host})`);
      }
    }
    return Array.from(merged.entries());
  }, [knownServers, entries]);

  const targetSelectValue =
    targetFilter.kind === "all"
      ? "ALL"
      : targetFilter.kind === "session"
        ? `session:${targetFilter.sessionId}`
        : `host:${targetFilter.host}`;

  const handleTargetSelectChange = (value: string) => {
    if (value === "ALL") {
      setTargetFilter({ kind: "all" });
    } else if (value.startsWith("session:")) {
      setTargetFilter({
        kind: "session",
        sessionId: value.slice("session:".length),
      });
    } else if (value.startsWith("host:")) {
      setTargetFilter({ kind: "host", host: value.slice("host:".length) });
    }
  };

  const filteredEntries = useMemo(
    () => entries.filter((entry) => matchesAuditFilter(entry, activeFilter)),
    [entries, activeFilter],
  );

  if (!open) {
    return null;
  }

  return (
    <div
      className="fixed inset-0 z-50 flex items-center justify-center bg-black/60 p-4"
      role="dialog"
      aria-modal="true"
      aria-label="AI Action Audit Log"
      data-testid="audit-log-modal"
    >
      <div
        className="flex max-h-[85vh] w-full max-w-5xl flex-col rounded-lg border shadow-2xl"
        style={{
          backgroundColor: "var(--wc-bg-elevated)",
          borderColor: "var(--wc-border)",
          color: "var(--wc-fg)",
        }}
      >
        {/* Header */}
        <div
          className="flex items-center justify-between border-b px-4 py-3"
          style={{ borderColor: "var(--wc-border)" }}
        >
          <div className="flex items-center gap-2">
            <ScrollText
              className="h-4 w-4 shrink-0"
              style={{ color: "var(--wc-accent)" }}
            />
            <h2 className="text-sm font-semibold">AI Action Audit Log</h2>
            <span
              className="rounded px-1.5 py-0.5 text-[11px]"
              style={{
                backgroundColor: "var(--wc-bg-surface)",
                color: "var(--wc-fg-muted)",
              }}
            >
              {filteredEntries.length} / {entries.length}
            </span>
          </div>
          <div className="flex items-center gap-1.5">
            <button
              type="button"
              onClick={() => void onRefresh(activeFilter)}
              disabled={loading}
              aria-label="Refresh audit log"
              className="flex items-center gap-1 rounded border px-2 py-1 text-xs font-medium hover:opacity-85 disabled:opacity-50"
              style={{
                backgroundColor: "var(--wc-bg-surface)",
                borderColor: "var(--wc-border)",
                color: "var(--wc-fg)",
              }}
            >
              <RefreshCw
                className={`h-3 w-3 ${loading ? "animate-spin" : ""}`}
              />
              <span>Refresh</span>
            </button>
            {confirmClear ? (
              <div className="flex items-center gap-1">
                <button
                  type="button"
                  onClick={() => {
                    const scope = toClearScope(targetFilter);
                    void onClear(scope);
                    if (targetFilter.kind === "host") {
                      const clearedHost = targetFilter.host;
                      setKnownServers((prev) =>
                        prev.filter(([h]) => h !== clearedHost),
                      );
                      setTargetFilter({ kind: "all" });
                    } else if (targetFilter.kind === "all") {
                      setKnownServers([]);
                    }
                    setConfirmClear(false);
                  }}
                  className="rounded px-2 py-1 text-xs font-semibold"
                  style={{
                    backgroundColor: "var(--wc-error)",
                    color: "var(--wc-accent-fg)",
                  }}
                >
                  Confirm Clear
                </button>
                <button
                  type="button"
                  onClick={() => setConfirmClear(false)}
                  className="rounded border px-2 py-1 text-xs"
                  style={{
                    borderColor: "var(--wc-border)",
                    color: "var(--wc-fg-muted)",
                  }}
                >
                  Cancel
                </button>
              </div>
            ) : (
              <button
                type="button"
                onClick={() => setConfirmClear(true)}
                disabled={entries.length === 0}
                aria-label="Clear audit log"
                className="flex items-center gap-1 rounded border px-2 py-1 text-xs hover:opacity-85 disabled:opacity-40"
                style={{
                  borderColor: "var(--wc-border)",
                  color: "var(--wc-error)",
                }}
              >
                <Trash2 className="h-3 w-3" />
                <span>Clear</span>
              </button>
            )}
            <button
              type="button"
              onClick={() => {
                setConfirmClear(false);
                onClose();
              }}
              aria-label="Close audit log"
              className="rounded p-1 hover:opacity-80"
              style={{ color: "var(--wc-fg-muted)" }}
            >
              <X className="h-4 w-4" />
            </button>
          </div>
        </div>

        {/* Filter bar */}
        <div
          className="flex flex-wrap items-center gap-2 border-b px-4 py-2.5 text-xs"
          style={{
            backgroundColor: "var(--wc-bg-surface)",
            borderColor: "var(--wc-border)",
          }}
        >
          <div className="relative min-w-52 flex-1">
            <Search
              className="pointer-events-none absolute left-2.5 top-1/2 h-3.5 w-3.5 -translate-y-1/2"
              style={{ color: "var(--wc-fg-muted)" }}
            />
            <input
              ref={searchInputRef}
              type="text"
              value={search}
              onChange={(e) => setSearch(e.target.value)}
              placeholder="Search command, host, or reason..."
              aria-label="Search audit log"
              className="w-full rounded border py-1 pl-8 pr-2 text-xs outline-none"
              style={{
                backgroundColor: "var(--wc-bg)",
                borderColor: "var(--wc-border)",
                color: "var(--wc-fg)",
              }}
            />
          </div>

          <select
            aria-label="Filter by server or session"
            value={targetSelectValue}
            onChange={(e) => handleTargetSelectChange(e.target.value)}
            className="wc-select rounded border px-2 py-1 text-xs font-medium outline-none"
            style={{
              backgroundColor: "var(--wc-bg)",
              borderColor: "var(--wc-border)",
              color: "var(--wc-fg)",
            }}
          >
            <option value="ALL">All servers</option>
            {activeSessionId && (
              <option value={`session:${activeSessionId}`}>
                Current active tab
              </option>
            )}
            {serverOptions.map(([host, label]) => (
              <option key={host} value={`host:${host}`}>
                {label}
              </option>
            ))}
          </select>

          <select
            aria-label="Filter by decision"
            value={decisionFilter}
            onChange={(e) =>
              setDecisionFilter(e.target.value as "ALL" | AuditDecision)
            }
            className="wc-select rounded border px-2 py-1 text-xs font-medium outline-none"
            style={{
              backgroundColor: "var(--wc-bg)",
              borderColor: "var(--wc-border)",
              color: "var(--wc-fg)",
            }}
          >
            {DECISION_OPTIONS.map((opt) => (
              <option key={opt.value} value={opt.value}>
                {opt.label}
              </option>
            ))}
          </select>

          <select
            aria-label="Filter by AST classification"
            value={classificationFilter}
            onChange={(e) =>
              setClassificationFilter(
                e.target.value as "ALL" | AuditClassification,
              )
            }
            className="wc-select rounded border px-2 py-1 text-xs font-medium outline-none"
            style={{
              backgroundColor: "var(--wc-bg)",
              borderColor: "var(--wc-border)",
              color: "var(--wc-fg)",
            }}
          >
            {CLASSIFICATION_OPTIONS.map((opt) => (
              <option key={opt.value} value={opt.value}>
                {opt.label}
              </option>
            ))}
          </select>
        </div>

        {error && (
          <div
            role="alert"
            className="border-b px-4 py-2 text-xs"
            style={{
              borderColor: "var(--wc-border)",
              color: "var(--wc-error)",
            }}
          >
            {error}
          </div>
        )}

        {/* Entries list */}
        <div className="min-h-0 flex-1 overflow-y-auto p-3">
          {filteredEntries.length === 0 ? (
            <div
              className="flex flex-col items-center justify-center gap-2 py-12 text-center text-xs"
              style={{ color: "var(--wc-fg-muted)" }}
            >
              <ScrollText className="h-8 w-8 opacity-40" />
              <p>
                {entries.length === 0
                  ? "No AI actions recorded yet."
                  : "No audit entries match the current filters."}
              </p>
            </div>
          ) : (
            <div className="space-y-2">
              {filteredEntries.map((entry) => (
                <AuditLogEntryCard key={entry.id} entry={entry} />
              ))}
            </div>
          )}
        </div>
      </div>
    </div>
  );
}
