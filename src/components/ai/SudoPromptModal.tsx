import { KeyRound, Lock, Server } from "lucide-react";
import { useEffect, useRef, useState } from "react";
import type { SudoPromptRequest } from "./useSudoPrompts";

interface SudoPromptModalProps {
  requests: ReadonlyArray<SudoPromptRequest>;
  onSubmit: (requestId: string, password: string) => Promise<void> | void;
  onCancel: (requestId: string) => Promise<void> | void;
}

export function SudoPromptModal({
  requests,
  onSubmit,
  onCancel,
}: SudoPromptModalProps) {
  const current = requests[0] ?? null;
  const [password, setPassword] = useState("");
  const [submitting, setSubmitting] = useState(false);
  const [error, setError] = useState<string | null>(null);

  const inputRef = useRef<HTMLInputElement | null>(null);
  const previousFocusRef = useRef<HTMLElement | null>(null);

  useEffect(() => {
    if (!current) {
      setPassword("");
      if (previousFocusRef.current) {
        previousFocusRef.current.focus();
        previousFocusRef.current = null;
      }
      return;
    }

    if (
      !previousFocusRef.current &&
      document.activeElement instanceof HTMLElement
    ) {
      previousFocusRef.current = document.activeElement;
    }

    setPassword("");
    setSubmitting(false);
    setError(null);
    inputRef.current?.focus();

    return () => {
      setPassword("");
    };
  }, [current]);

  useEffect(() => {
    if (!current || submitting) {
      return;
    }
    const onWindowKeyDown = (event: KeyboardEvent) => {
      if (event.key === "Escape") {
        event.preventDefault();
        setPassword("");
        setSubmitting(true);
        setError(null);
        void Promise.resolve(onCancel(current.requestId)).catch((err) => {
          setError(
            err instanceof Error ? err.message : "Failed to cancel sudo prompt",
          );
          setSubmitting(false);
        });
      }
    };
    window.addEventListener("keydown", onWindowKeyDown);
    return () => window.removeEventListener("keydown", onWindowKeyDown);
  }, [current, submitting, onCancel]);

  if (!current) {
    return null;
  }

  const handleCancel = async () => {
    setPassword("");
    setSubmitting(true);
    setError(null);
    try {
      await onCancel(current.requestId);
    } catch (err) {
      setError(
        err instanceof Error ? err.message : "Failed to cancel sudo prompt",
      );
      setSubmitting(false);
    }
  };

  const handleSubmit = async (event: React.FormEvent) => {
    event.preventDefault();
    if (!password) {
      setError("Enter your sudo password to continue");
      return;
    }
    const secret = password;
    setPassword("");
    setSubmitting(true);
    setError(null);
    try {
      await onSubmit(current.requestId, secret);
    } catch (err) {
      setError(
        err instanceof Error ? err.message : "Failed to submit sudo password",
      );
      setSubmitting(false);
    }
  };

  return (
    <div
      role="dialog"
      aria-modal="true"
      aria-labelledby="sudo-prompt-title"
      className="fixed inset-0 z-50 flex items-center justify-center p-4"
      style={{ backgroundColor: "rgba(0, 0, 0, 0.72)" }}
    >
      <form
        onSubmit={(event) => void handleSubmit(event)}
        className="w-full max-w-md rounded-lg border p-5 shadow-2xl"
        style={{
          backgroundColor: "var(--wc-bg-elevated)",
          borderColor: "var(--wc-accent)",
          color: "var(--wc-fg)",
        }}
      >
        <div className="mb-3 flex items-center justify-between">
          <div className="flex items-center gap-2">
            <KeyRound
              className="h-4 w-4 shrink-0"
              style={{ color: "var(--wc-accent)" }}
            />
            <h2 id="sudo-prompt-title" className="text-sm font-semibold">
              Elevation Required (sudo)
            </h2>
          </div>
          <div
            className="flex items-center gap-1 text-[11px]"
            style={{ color: "var(--wc-fg-muted)" }}
          >
            <Server className="h-3 w-3" />
            <span>{current.sessionLabel}</span>
            <span className="font-mono">({current.host})</span>
          </div>
        </div>

        <pre
          data-testid="sudo-command-preview"
          className="mb-3 max-h-24 overflow-auto whitespace-pre-wrap break-all rounded border px-2.5 py-2 font-mono text-[11px]"
          style={{
            backgroundColor: "var(--wc-bg)",
            borderColor: "var(--wc-border)",
            color: "var(--wc-fg-muted)",
          }}
        >
          $ {current.command}
        </pre>

        <div className="space-y-1.5">
          <label
            htmlFor="omarchy-sudo-password"
            className="flex items-center gap-1 text-xs font-medium"
            style={{ color: "var(--wc-fg-muted)" }}
          >
            <Lock className="h-3 w-3" />
            <span>Remote sudo password (never sent to AI or terminal)</span>
          </label>
          <input
            ref={inputRef}
            id="omarchy-sudo-password"
            type="password"
            autoComplete="off"
            spellCheck={false}
            disabled={submitting}
            value={password}
            onChange={(e) => setPassword(e.target.value)}
            placeholder="Password..."
            className="w-full rounded border px-3 py-2 font-mono text-xs focus:outline-none"
            style={{
              backgroundColor: "var(--wc-bg)",
              borderColor: "var(--wc-accent)",
              color: "var(--wc-fg)",
            }}
          />
        </div>

        {error && (
          <div
            role="alert"
            className="mt-2 rounded px-2.5 py-1 text-xs"
            style={{
              backgroundColor: "var(--wc-bg-surface)",
              color: "var(--wc-error)",
            }}
          >
            {error}
          </div>
        )}

        <div className="mt-4 flex items-center justify-between">
          <span
            className="text-[11px]"
            style={{ color: "var(--wc-fg-muted)" }}
          >
            Enter to authenticate · Esc to cancel
          </span>
          <div className="flex items-center gap-2">
            <button
              type="button"
              disabled={submitting}
              onClick={() => void handleCancel()}
              className="rounded border px-3 py-1.5 text-xs font-medium disabled:opacity-50"
              style={{
                backgroundColor: "var(--wc-bg-surface)",
                borderColor: "var(--wc-border)",
                color: "var(--wc-fg-muted)",
              }}
            >
              Cancel
            </button>
            <button
              type="submit"
              disabled={submitting}
              className="rounded px-3 py-1.5 text-xs font-semibold disabled:opacity-50"
              style={{
                backgroundColor: "var(--wc-accent)",
                color: "var(--wc-accent-fg)",
              }}
            >
              Authenticate
            </button>
          </div>
        </div>
      </form>
    </div>
  );
}
