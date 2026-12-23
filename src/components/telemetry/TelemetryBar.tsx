import {
  Activity,
  ArrowDown,
  ArrowUp,
  Cpu,
  HardDrive,
  Lock,
  LockOpen,
  MemoryStick,
  Monitor,
  Palette,
  User,
} from "lucide-react";
import { APP_SHORTCUTS } from "../../lib/shortcuts";
import type { AiAccessPolicy } from "../terminal/types";
import {
  formatBytesCompact,
  formatNetRate,
  type TelemetrySnapshot,
} from "./types";

interface TelemetryBarProps {
  sessionLabel?: string;
  telemetry?: TelemetrySnapshot | null;
  activeAiPolicy?: AiAccessPolicy;
  activeThemeName?: string;
  vaultUnlocked?: boolean;
  onOpenThemeSelector?: () => void;
  onOpenVaultSettings?: () => void;
}

function cpuColor(percent: number): string {
  if (percent >= 90) return "var(--wc-tel-error)";
  if (percent >= 75) return "var(--wc-tel-warn)";
  return "var(--wc-tel-cpu)";
}

function diskColor(percent: number): string {
  if (percent >= 90) return "var(--wc-tel-error)";
  if (percent >= 75) return "var(--wc-tel-warn)";
  return "var(--wc-tel-disk)";
}

function policyColor(policy: AiAccessPolicy): string {
  switch (policy) {
    case "READ_ONLY":
      return "var(--wc-tel-os)";
    case "READ_WRITE_GATED":
      return "var(--wc-tel-warn)";
    case "OFF":
      return "var(--wc-fg-muted)";
  }
}

export function TelemetryBar({
  sessionLabel,
  telemetry = null,
  activeAiPolicy = "OFF",
  activeThemeName,
  vaultUnlocked = false,
  onOpenThemeSelector,
  onOpenVaultSettings,
}: TelemetryBarProps) {
  return (
    <footer
      aria-label="Telemetry bar"
      className="flex h-7 shrink-0 items-center justify-between gap-2 overflow-hidden border-t px-3 text-[11px]"
      style={{
        backgroundColor: "var(--wc-bg-elevated)",
        borderColor: "var(--wc-border)",
        color: "var(--wc-fg-muted)",
      }}
    >
      <div className="flex min-w-0 items-center gap-3 overflow-x-auto whitespace-nowrap">
        <span className="flex items-center gap-1.5">
          <Activity
            className="h-3.5 w-3.5 shrink-0"
            style={{ color: "var(--wc-accent)" }}
          />
          {!sessionLabel && <span>No active remote session</span>}
          {sessionLabel && !telemetry && <span>{sessionLabel}</span>}
          {sessionLabel && telemetry?.degraded && (
            <span>
              {sessionLabel} · {telemetry.notice ?? "Telemetry unavailable"}
            </span>
          )}
        </span>

        {telemetry && !telemetry.degraded && (
          <>
            {telemetry.osName && (
              <span
                className="flex items-center gap-1 font-medium"
                style={{ color: "var(--wc-tel-os)" }}
                title={`Host profile: ${telemetry.hostProfile}`}
              >
                <Monitor className="h-3 w-3 shrink-0" />
                <span>{telemetry.osName}</span>
              </span>
            )}

            {telemetry.cpuPercent !== null && (
              <span
                className="flex items-center gap-1 font-mono font-medium"
                style={{ color: cpuColor(telemetry.cpuPercent) }}
              >
                <Cpu className="h-3 w-3 shrink-0" />
                <span>CPU {telemetry.cpuPercent.toFixed(1)}%</span>
              </span>
            )}

            {telemetry.ramUsedBytes !== null &&
              telemetry.ramTotalBytes !== null && (
                <span
                  className="flex items-center gap-1 font-mono font-medium"
                  style={{ color: "var(--wc-tel-ram)" }}
                >
                  <MemoryStick className="h-3 w-3 shrink-0" />
                  <span>
                    RAM {formatBytesCompact(telemetry.ramUsedBytes)}/
                    {formatBytesCompact(telemetry.ramTotalBytes)}
                  </span>
                </span>
              )}

            {telemetry.netRxBytesPerSec !== null &&
              telemetry.netTxBytesPerSec !== null && (
                <span className="flex items-center gap-1 font-mono font-medium">
                  <span
                    className="flex items-center gap-0.5"
                    style={{ color: "var(--wc-tel-net-up)" }}
                  >
                    <ArrowUp className="h-3 w-3 shrink-0" />
                    <span>{formatNetRate(telemetry.netTxBytesPerSec)}</span>
                  </span>
                  <span
                    className="flex items-center gap-0.5"
                    style={{ color: "var(--wc-tel-net-down)" }}
                  >
                    <ArrowDown className="h-3 w-3 shrink-0" />
                    <span>{formatNetRate(telemetry.netRxBytesPerSec)}</span>
                  </span>
                </span>
              )}

            {telemetry.username && (
              <span
                className="flex items-center gap-1 font-mono font-medium"
                style={{ color: "var(--wc-tel-user)" }}
              >
                <User className="h-3 w-3 shrink-0" />
                <span>{telemetry.username}</span>
              </span>
            )}

            {telemetry.diskPercent !== null && (
              <span
                className="flex items-center gap-1 font-mono font-medium"
                style={{ color: diskColor(telemetry.diskPercent) }}
              >
                <HardDrive className="h-3 w-3 shrink-0" />
                <span>Disk {Math.round(telemetry.diskPercent)}%</span>
              </span>
            )}
          </>
        )}
      </div>

      <div className="flex shrink-0 items-center gap-3">
        {onOpenVaultSettings && (
          <button
            type="button"
            onClick={onOpenVaultSettings}
            title="Vault Settings"
            aria-label="Vault Settings"
            className="flex items-center gap-1 rounded px-1.5 py-0.5 transition-colors hover:opacity-90"
            style={{ color: "var(--wc-fg-muted)" }}
          >
            {vaultUnlocked ? (
              <LockOpen
                className="h-3 w-3"
                style={{ color: "var(--wc-success)" }}
              />
            ) : (
              <Lock className="h-3 w-3" style={{ color: "var(--wc-warning)" }} />
            )}
            <span>{vaultUnlocked ? "Vault Unlocked" : "Vault Locked"}</span>
          </button>
        )}
        {onOpenThemeSelector && (
          <button
            type="button"
            onClick={onOpenThemeSelector}
            title={`Select theme (${APP_SHORTCUTS.openThemes})`}
            aria-label="Select theme"
            className="flex items-center gap-1 rounded px-1.5 py-0.5 transition-colors hover:opacity-90"
            style={{ color: "var(--wc-fg-muted)" }}
          >
            <Palette className="h-3 w-3" style={{ color: "var(--wc-accent)" }} />
            <span>{activeThemeName ?? "Theme"}</span>
          </button>
        )}
        <span
          className="font-medium"
          style={{ color: policyColor(activeAiPolicy) }}
        >
          AI Policy: {activeAiPolicy}
        </span>
      </div>
    </footer>
  );
}
