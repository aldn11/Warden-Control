import {
  FolderTree,
  PanelLeftClose,
  PanelLeftOpen,
  Play,
  Server,
} from "lucide-react";
import type { ReactNode } from "react";
import { APP_SHORTCUTS } from "../../lib/shortcuts";

export type SidebarTab = "sessions" | "sftp" | "macros";

interface SidebarProps {
  activeTab: SidebarTab;
  collapsed: boolean;
  onSelectTab: (tab: SidebarTab) => void;
  onToggleCollapse: () => void;
  sessionsContent?: ReactNode;
  sftpContent?: ReactNode;
  macrosContent?: ReactNode;
}

const TABS: ReadonlyArray<{
  id: SidebarTab;
  label: string;
  shortcut: string;
  icon: typeof Server;
}> = [
  {
    id: "sessions",
    label: "Sessions",
    shortcut: APP_SHORTCUTS.sidebarSessions,
    icon: Server,
  },
  {
    id: "sftp",
    label: "SFTP",
    shortcut: APP_SHORTCUTS.sidebarSftp,
    icon: FolderTree,
  },
  {
    id: "macros",
    label: "Macros",
    shortcut: APP_SHORTCUTS.sidebarMacros,
    icon: Play,
  },
];

export function Sidebar({
  activeTab,
  collapsed,
  onSelectTab,
  onToggleCollapse,
  sessionsContent,
  sftpContent,
  macrosContent,
}: SidebarProps) {
  if (collapsed) {
    return (
      <aside
        aria-label="Collapsed sidebar"
        className="flex h-full w-10 shrink-0 flex-col items-center gap-2 border-r py-2"
        style={{
          backgroundColor: "var(--wc-bg-elevated)",
          borderColor: "var(--wc-border)",
        }}
      >
        <button
          type="button"
          onClick={onToggleCollapse}
          title={`Expand sidebar (${APP_SHORTCUTS.toggleSidebar})`}
          aria-label="Expand sidebar"
          className="rounded p-1.5 transition-colors hover:opacity-90"
          style={{ color: "var(--wc-fg)" }}
        >
          <PanelLeftOpen className="h-4 w-4" />
        </button>
        <div
          className="my-1 h-px w-6"
          style={{ backgroundColor: "var(--wc-border)" }}
        />
        {TABS.map((tab) => {
          const Icon = tab.icon;
          const isActive = activeTab === tab.id;
          return (
            <button
              key={tab.id}
              type="button"
              onClick={() => {
                onSelectTab(tab.id);
                onToggleCollapse();
              }}
              title={`${tab.label} (${tab.shortcut})`}
              aria-label={tab.label}
              className="rounded p-1.5 transition-colors"
              style={{
                color: isActive ? "var(--wc-accent)" : "var(--wc-fg-muted)",
                backgroundColor: isActive
                  ? "var(--wc-bg-surface)"
                  : "transparent",
              }}
            >
              <Icon className="h-4 w-4" />
            </button>
          );
        })}
      </aside>
    );
  }

  return (
    <aside
      aria-label="Sidebar"
      className="flex h-full w-72 shrink-0 flex-col border-r"
      style={{
        backgroundColor: "var(--wc-bg-elevated)",
        borderColor: "var(--wc-border)",
      }}
    >
      <div
        className="flex items-center justify-between gap-1 border-b px-2 py-1.5"
        style={{ borderColor: "var(--wc-border)" }}
      >
        <div
          role="tablist"
          aria-label="Sidebar tabs"
          className="flex min-w-0 flex-1 items-center gap-1"
        >
          {TABS.map((tab) => {
            const Icon = tab.icon;
            const isActive = activeTab === tab.id;
            return (
              <button
                key={tab.id}
                type="button"
                role="tab"
                aria-selected={isActive}
                title={`${tab.label} (${tab.shortcut})`}
                onClick={() => onSelectTab(tab.id)}
                className="flex items-center gap-1 rounded px-2 py-1 text-xs font-medium transition-colors"
                style={{
                  backgroundColor: isActive
                    ? "var(--wc-bg-surface)"
                    : "transparent",
                  color: isActive ? "var(--wc-accent)" : "var(--wc-fg-muted)",
                }}
              >
                <Icon className="h-3.5 w-3.5 shrink-0" />
                <span>{tab.label}</span>
              </button>
            );
          })}
        </div>
        <button
          type="button"
          onClick={onToggleCollapse}
          title={`Collapse sidebar (${APP_SHORTCUTS.toggleSidebar})`}
          aria-label="Collapse sidebar"
          className="shrink-0 rounded border p-1 transition-colors hover:opacity-90"
          style={{
            backgroundColor: "var(--wc-bg-surface)",
            borderColor: "var(--wc-border)",
            color: "var(--wc-fg)",
          }}
        >
          <PanelLeftClose className="h-4 w-4" />
        </button>
      </div>

      <div className="min-h-0 flex-1 overflow-y-auto p-2">
        {activeTab === "sessions" &&
          (sessionsContent ?? (
            <div
              className="flex h-full flex-col items-center justify-center gap-2 text-center text-xs"
              style={{ color: "var(--wc-fg-muted)" }}
            >
              <Server className="h-6 w-6 opacity-50" />
              <p>No bookmarks yet.</p>
            </div>
          ))}
        {activeTab === "sftp" &&
          (sftpContent ?? (
            <div
              className="flex h-full flex-col items-center justify-center gap-2 text-center text-xs"
              style={{ color: "var(--wc-fg-muted)" }}
            >
              <FolderTree className="h-6 w-6 opacity-50" />
              <p>Connect to an SSH session to browse via SFTP.</p>
            </div>
          ))}
        {activeTab === "macros" &&
          (macrosContent ?? (
            <div
              className="flex h-full flex-col items-center justify-center gap-2 text-center text-xs"
              style={{ color: "var(--wc-fg-muted)" }}
            >
              <Play className="h-6 w-6 opacity-50" />
              <p>No macros recorded.</p>
            </div>
          ))}
      </div>
    </aside>
  );
}
