import { Lock } from "lucide-react";

export function VaultStatusBadge() {
  return (
    <span
      className="inline-flex items-center gap-1 rounded px-1.5 py-0.5 text-[11px]"
      style={{
        backgroundColor: "var(--wc-bg-surface)",
        color: "var(--wc-fg-muted)",
      }}
    >
      <Lock className="h-3 w-3" />
      <span>Vault</span>
    </span>
  );
}
