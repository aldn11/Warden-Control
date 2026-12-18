import { Activity, Lock, LockOpen, Palette } from "lucide-react";

interface TelemetryBarProps {
  sessionLabel?: string;
  activeThemeName?: string;
  vaultUnlocked?: boolean;
  onOpenThemeSelector?: () => void;
  onOpenVaultSettings?: () => void;
}

export function TelemetryBar({
  sessionLabel,
  activeThemeName,
  vaultUnlocked = false,
  onOpenThemeSelector,
  onOpenVaultSettings,
}: TelemetryBarProps) {
  return (
    <footer
      aria-label="Barra de telemetria"
      className="flex h-7 shrink-0 items-center justify-between border-t px-3 text-[11px]"
      style={{
        backgroundColor: "var(--wc-bg-elevated)",
        borderColor: "var(--wc-border)",
        color: "var(--wc-fg-muted)",
      }}
    >
      <div className="flex items-center gap-2">
        <Activity className="h-3.5 w-3.5" style={{ color: "var(--wc-accent)" }} />
        <span>
          {sessionLabel
            ? `Telemetria: ${sessionLabel}`
            : "Sem sessão remota ativa"}
        </span>
      </div>
      <div className="flex items-center gap-3">
        {onOpenVaultSettings && (
          <button
            type="button"
            onClick={onOpenVaultSettings}
            title="Configurações do Cofre"
            aria-label="Configurações do Cofre"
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
            <span>{vaultUnlocked ? "Cofre Aberto" : "Cofre Bloqueado"}</span>
          </button>
        )}
        {onOpenThemeSelector && (
          <button
            type="button"
            onClick={onOpenThemeSelector}
            title="Selecionar tema (Ctrl+,)"
            aria-label="Selecionar tema"
            className="flex items-center gap-1 rounded px-1.5 py-0.5 transition-colors hover:opacity-90"
            style={{ color: "var(--wc-fg-muted)" }}
          >
            <Palette className="h-3 w-3" style={{ color: "var(--wc-accent)" }} />
            <span>{activeThemeName ?? "Tema"}</span>
          </button>
        )}
        <span>AI Policy: OFF</span>
      </div>
    </footer>
  );
}
