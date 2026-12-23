import { Check, Copy, Cpu, Terminal } from "lucide-react";
import { useEffect, useRef, useState } from "react";
import { useModalDialog } from "../../lib/useModalDialog";
import type { McpServerStatus } from "./useMcpStatus";

interface McpStatusBadgeProps {
  status: McpServerStatus;
  onRunContextCommand?: () => void;
}

const AI_CONTEXT_PROMPT = [
  "You are running inside a Warden Control Embedded Local Shell.",
  "Run `warden-ai context` to discover all AI-enabled active SSH sessions, their access policies (READ_ONLY or READ_WRITE_GATED), any folder scope restrictions (aiAllowedRoot), and available MCP tools.",
  "Use `warden-ai call <tool> '<json_args>'` (or the configured Warden MCP server at $WARDEN_MCP_URL with Bearer $WARDEN_MCP_TOKEN) to invoke `list_active_sessions`, `read_file`, `list_directory`, and `run_command`.",
  "Do not run raw `ssh` directly; always operate on remote sessions through Warden so commands are audited, mirrored, and policy-enforced.",
].join(" ");

export function McpStatusBadge({
  status,
  onRunContextCommand,
}: McpStatusBadgeProps) {
  const [open, setOpen] = useState(false);
  const [copied, setCopied] = useState(false);
  const containerRef = useRef<HTMLDivElement | null>(null);
  const firstActionRef = useRef<HTMLButtonElement | null>(null);

  useModalDialog({
    open,
    onEscape: () => setOpen(false),
    initialFocusRef: firstActionRef,
  });

  useEffect(() => {
    if (!open) return;
    const handleOutside = (event: MouseEvent) => {
      if (
        containerRef.current &&
        !containerRef.current.contains(event.target as Node)
      ) {
        setOpen(false);
      }
    };
    document.addEventListener("mousedown", handleOutside);
    return () => document.removeEventListener("mousedown", handleOutside);
  }, [open]);

  const handleCopyPrompt = () => {
    if (navigator.clipboard?.writeText) {
      void navigator.clipboard.writeText(AI_CONTEXT_PROMPT);
      setCopied(true);
      window.setTimeout(() => setCopied(false), 1800);
    }
  };

  return (
    <div ref={containerRef} className="relative">
      <button
        type="button"
        onClick={() => setOpen((prev) => !prev)}
        aria-expanded={open}
        aria-haspopup="dialog"
        className="inline-flex items-center gap-1 rounded px-1.5 py-0.5 text-[11px] font-medium hover:opacity-85"
        style={{
          backgroundColor: "var(--wc-bg-surface)",
          color: status.running ? "var(--wc-success)" : "var(--wc-fg-muted)",
        }}
        title={
          status.running
            ? `Internal MCP Server ready (${status.endpoint}). Click for AI CLI setup & warden-ai helper.`
            : "Internal MCP Server starting..."
        }
        data-testid="mcp-status-badge"
      >
        <Cpu className="h-3 w-3 shrink-0" aria-hidden="true" />
        <span>{status.running ? "MCP Ready" : "MCP Starting"}</span>
      </button>

      {open && (
        <div
          role="dialog"
          aria-label="Warden AI Helper"
          className="absolute right-0 top-full z-40 mt-1 w-80 space-y-2 rounded-md border p-3 text-xs shadow-xl"
          style={{
            backgroundColor: "var(--wc-bg-elevated)",
            borderColor: "var(--wc-border)",
            color: "var(--wc-fg)",
          }}
        >
          <div className="font-semibold">Warden AI Local Shell Helper</div>
          <p className="text-[11px]" style={{ color: "var(--wc-fg-muted)" }}>
            This terminal has <code className="font-mono">warden-ai</code> in{" "}
            <code className="font-mono">PATH</code> plus{" "}
            <code className="font-mono">WARDEN_MCP_URL</code> and an ephemeral{" "}
            <code className="font-mono">WARDEN_MCP_TOKEN</code>.
          </p>
          <div className="flex flex-wrap gap-1.5">
            {onRunContextCommand && (
              <button
                ref={firstActionRef}
                type="button"
                onClick={() => {
                  onRunContextCommand();
                  setOpen(false);
                }}
                className="flex items-center gap-1 rounded px-2 py-1 text-[11px] font-semibold"
                style={{
                  backgroundColor: "var(--wc-accent)",
                  color: "var(--wc-accent-fg)",
                }}
              >
                <Terminal className="h-3 w-3" />
                <span>Run warden-ai context</span>
              </button>
            )}
            <button
              ref={onRunContextCommand ? undefined : firstActionRef}
              type="button"
              onClick={handleCopyPrompt}
              className="flex items-center gap-1 rounded border px-2 py-1 text-[11px] font-medium"
              style={{
                backgroundColor: "var(--wc-bg-surface)",
                borderColor: "var(--wc-border)",
                color: "var(--wc-fg)",
              }}
            >
              {copied ? (
                <Check className="h-3 w-3" style={{ color: "var(--wc-success)" }} />
              ) : (
                <Copy className="h-3 w-3" />
              )}
              <span>{copied ? "Copied!" : "Copy AI Prompt"}</span>
            </button>
          </div>
          <p className="text-[10px]" style={{ color: "var(--wc-fg-muted)" }}>
            To use Codex with Warden MCP tools, run{" "}
            <code className="font-mono">warden-ai codex</code> inside this
            Embedded Local Shell (or add{" "}
            <code className="font-mono">warden-ai mcp-config codex</code> to{" "}
            <code className="font-mono">~/.codex/config.toml</code>) and set the
            SSH tab&apos;s AI policy to{" "}
            <code className="font-mono">READ_ONLY</code> or{" "}
            <code className="font-mono">READ_WRITE_GATED</code>.
          </p>
        </div>
      )}
    </div>
  );
}
