import { Plus, RefreshCw, Server, Terminal, X } from "lucide-react";
import type { ThemeDefinition } from "../../themes/tokens";
import type { SessionTab } from "./types";
import { XtermPane } from "./XtermPane";

interface TerminalWorkspaceProps {
  tabs: ReadonlyArray<SessionTab>;
  activeTabId: string | null;
  activeTheme: ThemeDefinition;
  connectionError: string | null;
  onSelectTab: (id: string) => void;
  onCloseTab: (id: string) => void;
  onReconnectTab: (tab: SessionTab) => void;
  onNewLocalShell: () => void;
  onDismissError: () => void;
}

export function TerminalWorkspace({
  tabs,
  activeTabId,
  activeTheme,
  connectionError,
  onSelectTab,
  onCloseTab,
  onReconnectTab,
  onNewLocalShell,
  onDismissError,
}: TerminalWorkspaceProps) {
  const activeTab = tabs.find((t) => t.id === activeTabId) ?? null;

  return (
    <section
      aria-label="Área de terminais"
      className="flex min-h-0 flex-1 flex-col"
      style={{ backgroundColor: "var(--wc-bg)" }}
    >
      <div
        className="flex h-8 shrink-0 items-center gap-1 overflow-x-auto border-b px-1.5"
        style={{
          backgroundColor: "var(--wc-bg-elevated)",
          borderColor: "var(--wc-border)",
        }}
      >
        <div role="tablist" aria-label="Abas de sessão" className="flex items-center gap-1">
          {tabs.map((tab) => {
            const isActive = tab.id === activeTabId;
            const statusColor =
              tab.status === "connected"
                ? "var(--wc-success)"
                : tab.status === "connecting"
                  ? "var(--wc-warning)"
                  : "var(--wc-error)";
            return (
              <div
                key={tab.id}
                role="tab"
                aria-selected={isActive}
                onClick={() => onSelectTab(tab.id)}
                className="flex cursor-pointer items-center gap-1.5 rounded px-2 py-1 text-xs transition-colors"
                style={{
                  backgroundColor: isActive
                    ? "var(--wc-bg-surface)"
                    : "transparent",
                  color: isActive ? "var(--wc-fg)" : "var(--wc-fg-muted)",
                }}
              >
                <span
                  className="h-2 w-2 rounded-full"
                  style={{ backgroundColor: statusColor }}
                />
                {tab.protocol === "shell" ? (
                  <Terminal className="h-3 w-3 shrink-0" />
                ) : (
                  <Server className="h-3 w-3 shrink-0" />
                )}
                <span className="max-w-36 truncate">{tab.label}</span>
                <button
                  type="button"
                  onClick={(e) => {
                    e.stopPropagation();
                    onCloseTab(tab.id);
                  }}
                  aria-label={`Fechar aba ${tab.label}`}
                  className="rounded p-0.5 hover:opacity-80"
                >
                  <X className="h-3 w-3" />
                </button>
              </div>
            );
          })}
        </div>

        <button
          type="button"
          onClick={onNewLocalShell}
          title="Nova aba Shell Local (Ctrl+T)"
          aria-label="Nova aba Shell Local"
          className="rounded p-1 hover:opacity-80"
          style={{ color: "var(--wc-fg-muted)" }}
        >
          <Plus className="h-3.5 w-3.5" />
        </button>
      </div>

      {connectionError && (
        <div
          role="alert"
          className="flex items-center justify-between border-b px-3 py-1.5 text-xs"
          style={{
            backgroundColor: "var(--wc-bg-surface)",
            borderColor: "var(--wc-border)",
            color: "var(--wc-error)",
          }}
        >
          <span>{connectionError}</span>
          <button
            type="button"
            onClick={onDismissError}
            aria-label="Fechar aviso de erro"
            className="rounded p-0.5 hover:opacity-80"
          >
            <X className="h-3.5 w-3.5" />
          </button>
        </div>
      )}

      {activeTab && activeTab.status === "disconnected" && (
        <div
          role="status"
          className="flex items-center justify-between border-b px-3 py-1.5 text-xs"
          style={{
            backgroundColor: "var(--wc-bg-surface)",
            borderColor: "var(--wc-border)",
            color: "var(--wc-warning)",
          }}
        >
          <span>
            Desconectado
            {activeTab.disconnectReason
              ? `: ${activeTab.disconnectReason}`
              : ""}
          </span>
          <button
            type="button"
            onClick={() => onReconnectTab(activeTab)}
            className="flex items-center gap-1 rounded px-2 py-0.5 text-xs font-semibold"
            style={{
              backgroundColor: "var(--wc-accent)",
              color: "var(--wc-accent-fg)",
            }}
          >
            <RefreshCw className="h-3 w-3" />
            <span>Reconectar</span>
          </button>
        </div>
      )}

      {tabs.length === 0 ? (
        <div className="flex flex-1 flex-col items-center justify-center gap-3 p-6 text-center">
          <Terminal
            className="h-10 w-10 opacity-40"
            style={{ color: "var(--wc-accent)" }}
          />
          <div className="space-y-1">
            <h1 className="text-sm font-semibold" style={{ color: "var(--wc-fg)" }}>
              Warden Control
            </h1>
            <p className="text-xs" style={{ color: "var(--wc-fg-muted)" }}>
              Dê double-click em um bookmark na barra lateral ou abra um Shell Local para iniciar.
            </p>
          </div>
          <button
            type="button"
            onClick={onNewLocalShell}
            className="flex items-center gap-1.5 rounded px-3 py-1.5 text-xs font-semibold"
            style={{
              backgroundColor: "var(--wc-accent)",
              color: "var(--wc-accent-fg)",
            }}
          >
            <Terminal className="h-3.5 w-3.5" />
            <span>Abrir Shell Local</span>
          </button>
          <div
            className="flex flex-wrap items-center justify-center gap-3 text-[11px]"
            style={{ color: "var(--wc-fg-muted)" }}
          >
            <span>Ctrl+B: Barra lateral</span>
            <span>Ctrl+1/2/3: Abas laterais</span>
            <span>Ctrl+T: Novo Shell Local</span>
            <span>Ctrl+,: Temas</span>
          </div>
        </div>
      ) : (
        <div className="relative min-h-0 flex-1 overflow-hidden">
          {tabs.map((tab) => (
            <XtermPane
              key={tab.id}
              sessionId={tab.id}
              active={tab.id === activeTabId}
              theme={activeTheme}
            />
          ))}
        </div>
      )}
    </section>
  );
}
