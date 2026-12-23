import {
  FolderLock,
  ShieldAlert,
  ShieldCheck,
  ShieldOff,
  X,
} from "lucide-react";
import type { AiAccessPolicy } from "../terminal/types";

interface AiPolicySelectorProps {
  sessionId: string;
  shortId: string;
  policy: AiAccessPolicy;
  allowedRoot?: string | null;
  currentPath?: string | null;
  disabled?: boolean;
  onChange: (policy: AiAccessPolicy) => void;
  onChangeScope?: (allowedRoot: string | null) => void;
}

const POLICY_OPTIONS: ReadonlyArray<{
  value: AiAccessPolicy;
  label: string;
}> = [
  { value: "OFF", label: "OFF" },
  { value: "READ_ONLY", label: "Read-Only" },
  { value: "READ_WRITE_GATED", label: "Read + Write (Gated)" },
];

export function AiPolicySelector({
  sessionId,
  shortId,
  policy,
  allowedRoot = null,
  currentPath = null,
  disabled = false,
  onChange,
  onChangeScope,
}: AiPolicySelectorProps) {
  const Icon =
    policy === "OFF"
      ? ShieldOff
      : policy === "READ_ONLY"
        ? ShieldCheck
        : ShieldAlert;

  const accentColor =
    policy === "OFF"
      ? "var(--wc-fg-muted)"
      : policy === "READ_ONLY"
        ? "var(--wc-accent)"
        : "var(--wc-warning)";

  return (
    <div
      className="flex items-center gap-1.5 rounded px-1.5 py-0.5 text-[11px]"
      style={{
        backgroundColor: "var(--wc-bg-surface)",
        color: accentColor,
      }}
      data-testid={`ai-policy-control-${sessionId}`}
    >
      <span
        className="font-mono text-[10px]"
        style={{ color: "var(--wc-fg-muted)" }}
        title={`Active Session ID: ${sessionId}`}
      >
        #{shortId}
      </span>
      <Icon className="h-3 w-3 shrink-0" aria-hidden="true" />
      <label className="sr-only" htmlFor={`ai-policy-${sessionId}`}>
        AI Access Policy
      </label>
      <select
        id={`ai-policy-${sessionId}`}
        aria-label="AI Access Policy"
        value={policy}
        disabled={disabled}
        onChange={(event) => onChange(event.target.value as AiAccessPolicy)}
        className="cursor-pointer bg-transparent text-[11px] font-medium focus:outline-none disabled:cursor-not-allowed disabled:opacity-50"
        style={{
          color: accentColor,
          backgroundColor: "var(--wc-bg-surface)",
        }}
      >
        {POLICY_OPTIONS.map((opt) => (
          <option
            key={opt.value}
            value={opt.value}
            style={{
              backgroundColor: "var(--wc-bg-elevated)",
              color: "var(--wc-fg)",
            }}
          >
            AI: {opt.label}
          </option>
        ))}
      </select>
      {policy !== "OFF" && onChangeScope && (
        allowedRoot ? (
          <span
            className="inline-flex items-center gap-1 rounded border px-1.5 py-0.5 font-mono text-[10px]"
            style={{
              backgroundColor: "var(--wc-bg)",
              borderColor: "var(--wc-border)",
              color: "var(--wc-accent)",
            }}
            title={`AI restricted to ${allowedRoot} and its subfolders`}
          >
            <FolderLock className="h-3 w-3 shrink-0" aria-hidden="true" />
            <span className="max-w-32 truncate">{allowedRoot}</span>
            <button
              type="button"
              onClick={() => onChangeScope(null)}
              disabled={disabled}
              aria-label="Remove folder scope restriction"
              title="Remove folder scope restriction"
              className="rounded hover:opacity-80"
              style={{ color: "var(--wc-fg-muted)" }}
            >
              <X className="h-2.5 w-2.5" />
            </button>
          </span>
        ) : (
          <button
            type="button"
            disabled={disabled || !currentPath}
            onClick={() => {
              if (currentPath) {
                onChangeScope(currentPath);
              }
            }}
            title={
              currentPath
                ? `Restrict AI to current folder (${currentPath}) and subfolders`
                : "Restrict AI to current folder (waiting for path)"
            }
            aria-label="Restrict AI to current folder"
            className="inline-flex items-center gap-1 rounded border px-1.5 py-0.5 text-[10px] font-medium hover:opacity-85 disabled:opacity-40"
            style={{
              backgroundColor: "var(--wc-bg)",
              borderColor: "var(--wc-border)",
              color: "var(--wc-fg)",
            }}
          >
            <FolderLock className="h-3 w-3 shrink-0" aria-hidden="true" />
            <span>Scope folder</span>
          </button>
        )
      )}
    </div>
  );
}
