import { ShieldOff } from "lucide-react";

export type AiAccessPolicy = "OFF" | "READ_ONLY" | "READ_WRITE_GATED";

interface AiPolicyBadgeProps {
  policy?: AiAccessPolicy;
}

export function AiPolicyBadge({ policy = "OFF" }: AiPolicyBadgeProps) {
  return (
    <span
      className="inline-flex items-center gap-1 rounded px-1.5 py-0.5 text-[11px] font-medium"
      style={{
        backgroundColor: "var(--wc-bg-surface)",
        color: "var(--wc-fg-muted)",
      }}
    >
      <ShieldOff className="h-3 w-3" />
      <span>IA: {policy}</span>
    </span>
  );
}
