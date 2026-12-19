import { ShieldAlert, ShieldCheck, ShieldOff } from "lucide-react";
import type { AiAccessPolicy } from "../terminal/types";

interface AiPolicyBadgeProps {
  policy?: AiAccessPolicy;
  compact?: boolean;
}

const POLICY_META: Record<
  AiAccessPolicy,
  { label: string; shortLabel: string; colorVar: string }
> = {
  OFF: {
    label: "AI: OFF",
    shortLabel: "OFF",
    colorVar: "var(--wc-fg-muted)",
  },
  READ_ONLY: {
    label: "AI: Read-Only",
    shortLabel: "RO",
    colorVar: "var(--wc-accent)",
  },
  READ_WRITE_GATED: {
    label: "AI: Read + Write (Gated)",
    shortLabel: "RW",
    colorVar: "var(--wc-warning)",
  },
};

export function AiPolicyBadge({
  policy = "OFF",
  compact = false,
}: AiPolicyBadgeProps) {
  const meta = POLICY_META[policy];
  const Icon =
    policy === "OFF"
      ? ShieldOff
      : policy === "READ_ONLY"
        ? ShieldCheck
        : ShieldAlert;

  return (
    <span
      className="inline-flex items-center gap-1 rounded px-1.5 py-0.5 text-[10px] font-semibold"
      style={{
        backgroundColor: "var(--wc-bg-surface)",
        color: meta.colorVar,
      }}
      title={meta.label}
    >
      <Icon className="h-3 w-3 shrink-0" />
      <span>{compact ? meta.shortLabel : meta.label}</span>
    </span>
  );
}
