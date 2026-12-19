import { AlertTriangle, Check, Edit3, Server, ShieldAlert, X } from "lucide-react";
import { useCallback, useEffect, useRef, useState } from "react";
import { useModalDialog } from "../../lib/useModalDialog";
import type { ApprovalRequest } from "./useApprovals";

interface ApprovalGateModalProps {
  requests: ReadonlyArray<ApprovalRequest>;
  onApprove: (requestId: string) => Promise<void> | void;
  onEditAndApprove: (
    requestId: string,
    editedCommand: string,
  ) => Promise<void> | void;
  onDeny: (requestId: string, reason?: string) => Promise<void> | void;
}

export function ApprovalGateModal({
  requests,
  onApprove,
  onEditAndApprove,
  onDeny,
}: ApprovalGateModalProps) {
  const current = requests[0] ?? null;
  const [editing, setEditing] = useState(false);
  const [editedCommand, setEditedCommand] = useState("");
  const [submitting, setSubmitting] = useState(false);
  const [error, setError] = useState<string | null>(null);

  const denyButtonRef = useRef<HTMLButtonElement | null>(null);
  const editTextareaRef = useRef<HTMLTextAreaElement | null>(null);

  const handleDeny = useCallback(async () => {
    if (!current) {
      return;
    }
    setSubmitting(true);
    setError(null);
    try {
      await onDeny(current.requestId);
    } catch (err) {
      setError(err instanceof Error ? err.message : "Failed to deny command");
      setSubmitting(false);
    }
  }, [current, onDeny]);

  useModalDialog({
    open: Boolean(current),
    onEscape: () => {
      void handleDeny();
    },
    escapeEnabled: !submitting,
    initialFocusRef: denyButtonRef,
  });

  useEffect(() => {
    if (!current) {
      return;
    }

    setEditing(false);
    setEditedCommand(current.command);
    setSubmitting(false);
    setError(null);
    denyButtonRef.current?.focus();
  }, [current]);

  useEffect(() => {
    if (editing) {
      editTextareaRef.current?.focus();
    }
  }, [editing]);

  if (!current) {
    return null;
  }

  const handleApprove = async () => {
    setSubmitting(true);
    setError(null);
    try {
      await onApprove(current.requestId);
    } catch (err) {
      setError(err instanceof Error ? err.message : "Failed to approve command");
      setSubmitting(false);
    }
  };

  const handleEditConfirm = async () => {
    if (!editedCommand.trim()) {
      setError("Command cannot be empty");
      return;
    }
    setSubmitting(true);
    setError(null);
    try {
      await onEditAndApprove(current.requestId, editedCommand);
    } catch (err) {
      setError(
        err instanceof Error ? err.message : "Failed to execute edited command",
      );
      setSubmitting(false);
    }
  };

  return (
    <div
      role="dialog"
      aria-modal="true"
      aria-labelledby="approval-gate-title"
      className="fixed inset-0 z-50 flex items-center justify-center p-4"
      style={{ backgroundColor: "rgba(0, 0, 0, 0.65)" }}
    >
      <div
        className="w-full max-w-2xl rounded-lg border shadow-2xl"
        style={{
          backgroundColor: "var(--wc-bg-elevated)",
          borderColor: "var(--wc-warning)",
          color: "var(--wc-fg)",
        }}
      >
        <div
          className="flex items-center justify-between border-b px-4 py-3"
          style={{ borderColor: "var(--wc-border)" }}
        >
          <div className="flex items-center gap-2">
            <ShieldAlert
              className="h-4 w-4 shrink-0"
              style={{ color: "var(--wc-warning)" }}
            />
            <h2 id="approval-gate-title" className="text-sm font-semibold">
              AI Command Approval Gate
            </h2>
            {requests.length > 1 && (
              <span
                className="rounded px-1.5 py-0.5 text-[10px] font-semibold"
                style={{
                  backgroundColor: "var(--wc-bg-surface)",
                  color: "var(--wc-warning)",
                }}
              >
                1 of {requests.length}
              </span>
            )}
          </div>
          <div
            className="flex items-center gap-1.5 text-xs"
            style={{ color: "var(--wc-fg-muted)" }}
          >
            <Server className="h-3.5 w-3.5" />
            <span className="font-medium" style={{ color: "var(--wc-fg)" }}>
              {current.sessionLabel}
            </span>
            <span className="font-mono text-[11px]">
              #{current.sessionShortId}
            </span>
            <span className="font-mono text-[11px]">
              ({current.host}:{current.port})
            </span>
          </div>
        </div>

        <div className="space-y-3 p-4">
          {current.cwd && (
            <div
              className="text-xs"
              style={{ color: "var(--wc-fg-muted)" }}
            >
              Working directory:{" "}
              <code
                className="rounded px-1 py-0.5 font-mono"
                style={{
                  backgroundColor: "var(--wc-bg-surface)",
                  color: "var(--wc-fg)",
                }}
              >
                {current.cwd}
              </code>
            </div>
          )}

          {current.requiresSudo && (
            <div
              className="flex items-center gap-2 rounded border px-3 py-1.5 text-xs"
              style={{
                backgroundColor: "var(--wc-bg-surface)",
                borderColor: "var(--wc-warning)",
                color: "var(--wc-warning)",
              }}
            >
              <AlertTriangle className="h-3.5 w-3.5 shrink-0" />
              <span>
                This command requires elevated privileges (sudo). You will be
                prompted securely for your password after approval.
              </span>
            </div>
          )}

          <div className="space-y-1">
            <div
              className="text-[11px] font-semibold uppercase tracking-wide"
              style={{ color: "var(--wc-fg-muted)" }}
            >
              {editing ? "Edit Command Before Execution" : "Requested Command"}
            </div>
            {editing ? (
              <textarea
                ref={editTextareaRef}
                aria-label="Edited command"
                value={editedCommand}
                onChange={(e) => setEditedCommand(e.target.value)}
                rows={4}
                className="w-full rounded border p-2.5 font-mono text-xs focus:outline-none"
                style={{
                  backgroundColor: "var(--wc-bg)",
                  borderColor: "var(--wc-accent)",
                  color: "var(--wc-fg)",
                }}
              />
            ) : (
              <pre
                data-testid="approval-command-preview"
                className="max-h-48 overflow-auto whitespace-pre-wrap break-all rounded border p-3 font-mono text-xs"
                style={{
                  backgroundColor: "var(--wc-bg)",
                  borderColor: "var(--wc-border)",
                  color: "var(--wc-warning)",
                }}
              >
                $ {current.command}
              </pre>
            )}
          </div>

          {current.reasons.length > 0 && (
            <div className="space-y-1">
              <div
                className="text-[11px] font-semibold uppercase tracking-wide"
                style={{ color: "var(--wc-fg-muted)" }}
              >
                AST Security Reasons
              </div>
              <ul
                className="list-disc space-y-0.5 pl-4 text-xs"
                style={{ color: "var(--wc-fg-muted)" }}
              >
                {current.reasons.map((reason) => (
                  <li key={reason}>{reason}</li>
                ))}
              </ul>
            </div>
          )}

          {error && (
            <div
              role="alert"
              className="rounded px-2.5 py-1.5 text-xs"
              style={{
                backgroundColor: "var(--wc-bg-surface)",
                color: "var(--wc-error)",
              }}
            >
              {error}
            </div>
          )}
        </div>

        <div
          className="flex items-center justify-end gap-2 border-t px-4 py-3"
          style={{ borderColor: "var(--wc-border)" }}
        >
          <button
            ref={denyButtonRef}
            type="button"
            disabled={submitting}
            onClick={() => void handleDeny()}
            className="flex items-center gap-1.5 rounded border px-3 py-1.5 text-xs font-semibold disabled:opacity-50"
            style={{
              backgroundColor: "var(--wc-bg-surface)",
              borderColor: "var(--wc-error)",
              color: "var(--wc-error)",
            }}
          >
            <X className="h-3.5 w-3.5" />
            <span>Deny</span>
          </button>

          {editing ? (
            <button
              type="button"
              disabled={submitting}
              onClick={() => void handleEditConfirm()}
              className="flex items-center gap-1.5 rounded px-3 py-1.5 text-xs font-semibold disabled:opacity-50"
              style={{
                backgroundColor: "var(--wc-accent)",
                color: "var(--wc-accent-fg)",
              }}
            >
              <Check className="h-3.5 w-3.5" />
              <span>Run Edited Command</span>
            </button>
          ) : (
            <>
              <button
                type="button"
                disabled={submitting}
                onClick={() => setEditing(true)}
                className="flex items-center gap-1.5 rounded border px-3 py-1.5 text-xs font-semibold disabled:opacity-50"
                style={{
                  backgroundColor: "var(--wc-bg-surface)",
                  borderColor: "var(--wc-border)",
                  color: "var(--wc-fg)",
                }}
              >
                <Edit3 className="h-3.5 w-3.5" />
                <span>Edit &amp; Approve</span>
              </button>
              <button
                type="button"
                disabled={submitting}
                onClick={() => void handleApprove()}
                className="flex items-center gap-1.5 rounded px-3 py-1.5 text-xs font-semibold disabled:opacity-50"
                style={{
                  backgroundColor: "var(--wc-accent)",
                  color: "var(--wc-accent-fg)",
                }}
              >
                <Check className="h-3.5 w-3.5" />
                <span>Approve</span>
              </button>
            </>
          )}
        </div>
      </div>
    </div>
  );
}
