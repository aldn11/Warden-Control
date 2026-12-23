import {
  FolderTree,
  Plus,
  RefreshCw,
  ScrollText,
  Server,
  SlidersHorizontal,
  Sparkles,
  Terminal,
  X,
} from "lucide-react";
import { APP_SHORTCUTS } from "../../lib/shortcuts";
import type { ThemeDefinition } from "../../themes/tokens";
import { AiPolicyBadge } from "../ai/AiPolicyBadge";
import { AiPolicySelector } from "../ai/AiPolicySelector";
import { McpStatusBadge } from "../ai/McpStatusBadge";
import type { McpServerStatus } from "../ai/useMcpStatus";
import {
  DEFAULT_HIGHLIGHT_RULES,
  type HighlightRule,
} from "./semanticHighlight";
import type { AiAccessPolicy, SessionTab } from "./types";
import { XtermPane } from "./XtermPane";

interface TerminalWorkspaceProps {
  tabs: ReadonlyArray<SessionTab>;
  activeTabId: string | null;
  activeTheme: ThemeDefinition;
  terminalFontSize?: number;
  connectionError: string | null;
  highlightByTab?: Record<string, boolean>;
  highlightRules?: ReadonlyArray<HighlightRule>;
  onToggleTabHighlight?: (sessionId: string) => void;
  onOpenHighlightSettings?: () => void;
  onOpenSftpPanel?: () => void;
  matchesMacroShortcut?: (event: KeyboardEvent) => boolean;
  onUserInput?: (sessionId: string, data: string) => void;
  onSelectTab: (id: string) => void;
  onCloseTab: (id: string) => void;
  onReconnectTab: (tab: SessionTab) => void;
  onChangeAiPolicy?: (sessionId: string, policy: AiAccessPolicy) => void;
  onChangeAiScope?: (sessionId: string, allowedRoot: string | null) => void;
  activeSftpPath?: string | null;
  onRunWardenContext?: (sessionId: string) => void;
  onOpenAuditLog?: () => void;
  mcpStatus?: McpServerStatus;
  onNewLocalShell: () => void;
  onDismissError: () => void;
}

export function TerminalWorkspace({
  tabs,
  activeTabId,
  activeTheme,
  terminalFontSize = 13,
  connectionError,
  highlightByTab = {},
  highlightRules = DEFAULT_HIGHLIGHT_RULES,
  onToggleTabHighlight,
  onOpenHighlightSettings,
  onOpenSftpPanel,
  matchesMacroShortcut,
  onUserInput,
  onSelectTab,
  onCloseTab,
  onReconnectTab,
  onChangeAiPolicy,
  onChangeAiScope,
  activeSftpPath,
  onRunWardenContext,
  onOpenAuditLog,
  mcpStatus,
  onNewLocalShell,
  onDismissError,
}: TerminalWorkspaceProps) {
  const activeTab = tabs.find((t) => t.id === activeTabId) ?? null;
  const activeHighlightEnabled = activeTab
    ? (highlightByTab[activeTab.id] ?? true)
    : true;

  return (
    <section
      aria-label="Terminal workspace"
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
        <div role="tablist" aria-label="Session tabs" className="flex items-center gap-1">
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
                ) : tab.protocol === "sftp" ? (
                  <FolderTree className="h-3 w-3 shrink-0" />
                ) : (
                  <Server className="h-3 w-3 shrink-0" />
                )}
                <span className="max-w-36 truncate">{tab.label}</span>
                {tab.protocol === "ssh" && tab.aiPolicy !== "OFF" && (
                  <AiPolicyBadge policy={tab.aiPolicy} compact />
                )}
                <button
                  type="button"
                  onClick={(e) => {
                    e.stopPropagation();
                    onCloseTab(tab.id);
                  }}
                  aria-label={`Close tab ${tab.label}`}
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
          title={`New Local Shell tab (${APP_SHORTCUTS.newLocalShell})`}
          aria-label="New Local Shell tab"
          className="rounded p-1 hover:opacity-80"
          style={{ color: "var(--wc-fg-muted)" }}
        >
          <Plus className="h-3.5 w-3.5" />
        </button>

        <div className="ml-auto flex shrink-0 items-center gap-1.5">
          {activeTab && activeTab.protocol === "ssh" && onChangeAiPolicy && (
            <AiPolicySelector
              sessionId={activeTab.id}
              shortId={activeTab.shortId}
              policy={activeTab.aiPolicy}
              allowedRoot={activeTab.aiAllowedRoot ?? null}
              currentPath={activeSftpPath ?? null}
              disabled={activeTab.status !== "connected"}
              onChange={(policy) => onChangeAiPolicy(activeTab.id, policy)}
              onChangeScope={
                onChangeAiScope
                  ? (root) => onChangeAiScope(activeTab.id, root)
                  : undefined
              }
            />
          )}
          {activeTab && activeTab.protocol === "shell" && mcpStatus && (
            <McpStatusBadge
              status={mcpStatus}
              onRunContextCommand={
                onRunWardenContext
                  ? () => onRunWardenContext(activeTab.id)
                  : undefined
              }
            />
          )}
          {onOpenAuditLog && (
            <button
              type="button"
              onClick={onOpenAuditLog}
              title={`AI Action Audit Log (${APP_SHORTCUTS.openAuditLog})`}
              aria-label="Open AI Action Audit Log"
              className="flex items-center gap-1 rounded px-1.5 py-0.5 text-[11px] font-medium hover:opacity-85"
              style={{
                backgroundColor: "var(--wc-bg-surface)",
                color: "var(--wc-fg-muted)",
              }}
            >
              <ScrollText className="h-3 w-3" />
              <span>Audit Log</span>
            </button>
          )}
          {activeTab && activeTab.protocol !== "sftp" && onToggleTabHighlight && (
            <button
              type="button"
              onClick={() => onToggleTabHighlight(activeTab.id)}
              aria-pressed={activeHighlightEnabled}
              title={
                activeHighlightEnabled
                  ? "Semantic Highlight: ON (click to disable)"
                  : "Semantic Highlight: OFF (click to enable)"
              }
              aria-label="Toggle semantic highlight"
              className="flex items-center gap-1 rounded px-1.5 py-0.5 text-[11px] font-medium transition-colors"
              style={{
                backgroundColor: activeHighlightEnabled
                  ? "var(--wc-bg-surface)"
                  : "transparent",
                color: activeHighlightEnabled
                  ? "var(--wc-accent)"
                  : "var(--wc-fg-muted)",
              }}
            >
              <Sparkles className="h-3 w-3" />
              <span>{activeHighlightEnabled ? "Highlight ON" : "Highlight OFF"}</span>
            </button>
          )}
          {onOpenHighlightSettings && (
            <button
              type="button"
              onClick={onOpenHighlightSettings}
              title="Configure highlight rules"
              aria-label="Configure highlight rules"
              className="rounded p-1 hover:opacity-80"
              style={{ color: "var(--wc-fg-muted)" }}
            >
              <SlidersHorizontal className="h-3.5 w-3.5" />
            </button>
          )}
        </div>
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
            aria-label="Dismiss error banner"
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
            Disconnected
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
            <span>Reconnect</span>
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
              Double-click a bookmark in the sidebar or open a Local Shell to get started.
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
            <span>Open Local Shell</span>
          </button>
          <div
            className="flex flex-wrap items-center justify-center gap-3 text-[11px]"
            style={{ color: "var(--wc-fg-muted)" }}
          >
            <span>{APP_SHORTCUTS.toggleSidebar}: Sidebar</span>
            <span>Ctrl+1/2/3: Sidebar tabs</span>
            <span>{APP_SHORTCUTS.nextSession}: Switch session</span>
            <span>{APP_SHORTCUTS.newLocalShell}: New Local Shell</span>
            <span>{APP_SHORTCUTS.openThemes}: Themes</span>
            <span>Ctrl+Wheel: Zoom</span>
          </div>
        </div>
      ) : (
        <div className="relative min-h-0 flex-1 overflow-hidden">
          {tabs.map((tab) =>
            tab.protocol === "sftp" ? (
              <div
                key={tab.id}
                data-testid={`sftp-session-view-${tab.id}`}
                className={
                  tab.id === activeTabId
                    ? "flex h-full w-full flex-col items-center justify-center gap-3 p-6 text-center"
                    : "hidden"
                }
                style={{ backgroundColor: "var(--wc-bg)" }}
              >
                <FolderTree
                  className="h-10 w-10 opacity-60"
                  style={{ color: "var(--wc-accent)" }}
                />
                <div className="space-y-1">
                  <h2
                    className="text-sm font-semibold"
                    style={{ color: "var(--wc-fg)" }}
                  >
                    SFTP Session — {tab.label}
                  </h2>
                  <p
                    className="font-mono text-xs"
                    style={{ color: "var(--wc-fg-muted)" }}
                  >
                    {tab.host}:{tab.port}
                  </p>
                  <p
                    className="text-xs"
                    style={{ color: "var(--wc-fg-muted)" }}
                  >
                    Standalone SFTP sessions do not open a remote PTY. Browse,
                    upload, and edit files using the SFTP panel in the sidebar.
                  </p>
                </div>
                {onOpenSftpPanel && (
                  <button
                    type="button"
                    onClick={onOpenSftpPanel}
                    className="flex items-center gap-1.5 rounded px-3 py-1.5 text-xs font-semibold"
                    style={{
                      backgroundColor: "var(--wc-accent)",
                      color: "var(--wc-accent-fg)",
                    }}
                  >
                    <FolderTree className="h-3.5 w-3.5" />
                    <span>Open SFTP Panel</span>
                  </button>
                )}
              </div>
            ) : (
              <XtermPane
                key={tab.id}
                sessionId={tab.id}
                active={tab.id === activeTabId}
                theme={activeTheme}
                fontSize={terminalFontSize}
                highlightEnabled={highlightByTab[tab.id] ?? true}
                highlightRules={highlightRules}
                matchesMacroShortcut={matchesMacroShortcut}
                onUserInput={
                  onUserInput ? (data) => onUserInput(tab.id, data) : undefined
                }
              />
            ),
          )}
        </div>
      )}
    </section>
  );
}
