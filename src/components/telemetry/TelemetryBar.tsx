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
import {
  formatBytesCompact,
  formatNetRate,
  type TelemetrySnapshot,
} from "./types";

interface TelemetryBarProps {
  sessionLabel?: string;
  telemetry?: TelemetrySnapshot | null;
  activeThemeName?: string;
  vaultUnlocked?: boolean;
  onOpenThemeSelector?: () => void;
  onOpenVaultSettings?: () => void;
}

export function TelemetryBar({
  sessionLabel,
  telemetry = null,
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
                className="flex items-center gap-1"
                title={`Host profile: ${telemetry.hostProfile}`}
              >
                <Monitor className="h-3 w-3 shrink-0" />
                <span>{telemetry.osName}</span>
              </span>
            )}

            {telemetry.cpuPercent !== null && (
              <span className="flex items-center gap-1 font-mono">
                <Cpu
                  className="h-3 w-3 shrink-0"
                  style={{ color: "var(--wc-accent)" }}
                />
                <span>CPU {telemetry.cpuPercent.toFixed(1)}%</span>
              </span>
            )}

            {telemetry.ramUsedBytes !== null &&
              telemetry.ramTotalBytes !== null && (
                <span className="flex items-center gap-1 font-mono">
                  <MemoryStick className="h-3 w-3 shrink-0" />
                  <span>
                    RAM {formatBytesCompact(telemetry.ramUsedBytes)}/
                    {formatBytesCompact(telemetry.ramTotalBytes)}
                  </span>
                </span>
              )}

            {telemetry.netRxBytesPerSec !== null &&
              telemetry.netTxBytesPerSec !== null && (
                <span className="flex items-center gap-1 font-mono">
                  <ArrowUp
                    className="h-3 w-3 shrink-0"
                    style={{ color: "var(--wc-success)" }}
                  />
                  <span>{formatNetRate(telemetry.netTxBytesPerSec)}</span>
                  <ArrowDown
                    className="h-3 w-3 shrink-0"
                    style={{ color: "var(--wc-accent)" }}
                  />
                  <span>{formatNetRate(telemetry.netRxBytesPerSec)}</span>
                </span>
              )}

            {telemetry.username && (
              <span className="flex items-center gap-1 font-mono">
                <User className="h-3 w-3 shrink-0" />
                <span>{telemetry.username}</span>
              </span>
            )}

            {telemetry.diskPercent !== null && (
              <span className="flex items-center gap-1 font-mono">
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
        <span>AI Policy: OFF</span>
      </div>
    </footer>
  );
}
