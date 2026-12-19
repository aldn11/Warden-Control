import { Cpu } from "lucide-react";
import type { McpServerStatus } from "./useMcpStatus";

interface McpStatusBadgeProps {
  status: McpServerStatus;
}

export function McpStatusBadge({ status }: McpStatusBadgeProps) {
  return (
    <span
      className="inline-flex items-center gap-1 rounded px-1.5 py-0.5 text-[11px] font-medium"
      style={{
        backgroundColor: "var(--wc-bg-surface)",
        color: status.running ? "var(--wc-success)" : "var(--wc-fg-muted)",
      }}
      title={
        status.running
          ? `Internal MCP Server ready (${status.endpoint}). WARDEN_MCP_URL and ephemeral token are injected into this Embedded Local Shell.`
          : "Internal MCP Server starting..."
      }
      data-testid="mcp-status-badge"
    >
      <Cpu className="h-3 w-3 shrink-0" aria-hidden="true" />
      <span>{status.running ? "MCP Ready" : "MCP Starting"}</span>
    </span>
  );
}
