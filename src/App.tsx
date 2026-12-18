import { useEffect, useState } from "react";
import { BookmarkModal } from "./components/sidebar/BookmarkModal";
import { SessionsPanel } from "./components/sidebar/SessionsPanel";
import { Sidebar, type SidebarTab } from "./components/sidebar/Sidebar";
import type { BookmarkInput, SessionBookmark } from "./components/sidebar/types";
import { useBookmarks } from "./components/sidebar/useBookmarks";
import { TelemetryBar } from "./components/telemetry/TelemetryBar";
import { TerminalWorkspace } from "./components/terminal/TerminalWorkspace";
import { useSessions } from "./components/terminal/useSessions";
import { CredentialsModal } from "./components/vault/CredentialsModal";
import { useCredentials } from "./components/vault/useCredentials";
import { useVault } from "./components/vault/useVault";
import { VaultSettingsModal } from "./components/vault/VaultSettingsModal";
import { VaultUnlockModal } from "./components/vault/VaultUnlockModal";
import { ThemeSelectorModal } from "./themes/ThemeSelectorModal";
import { useTheme } from "./themes/useTheme";

export function App() {
  const [activeSidebarTab, setActiveSidebarTab] =
    useState<SidebarTab>("sessions");
  const [sidebarCollapsed, setSidebarCollapsed] = useState(false);
  const [themeModalOpen, setThemeModalOpen] = useState(false);
  const [vaultSettingsOpen, setVaultSettingsOpen] = useState(false);
  const [credentialsModalOpen, setCredentialsModalOpen] = useState(false);
  const [bookmarkModalOpen, setBookmarkModalOpen] = useState(false);
  const [editingBookmark, setEditingBookmark] =
    useState<SessionBookmark | null>(null);

  const {
    activeTheme,
    selectedThemeId,
    omarchyAvailable,
    builtinThemes,
    selectTheme,
  } = useTheme();
  const vault = useVault();
  const credentialsStore = useCredentials(vault.status.unlocked);
  const bookmarksStore = useBookmarks(vault.status.unlocked);
  const sessions = useSessions();

  useEffect(() => {
    const handleKeyDown = (event: KeyboardEvent) => {
      if (!event.ctrlKey || event.altKey || event.metaKey) {
        return;
      }
      const key = event.key.toLowerCase();
      if (key === "b" && event.shiftKey) {
        event.preventDefault();
        setSidebarCollapsed((prev) => !prev);
      } else if (key === "1" && !event.shiftKey) {
        event.preventDefault();
        setActiveSidebarTab("sessions");
        setSidebarCollapsed(false);
      } else if (key === "2") {
        event.preventDefault();
        setActiveSidebarTab("sftp");
        setSidebarCollapsed(false);
      } else if (key === "3") {
        event.preventDefault();
        setActiveSidebarTab("macros");
        setSidebarCollapsed(false);
      } else if (key === ",") {
        event.preventDefault();
        setThemeModalOpen((prev) => !prev);
      } else if (key === "t" && vault.status.unlocked) {
        event.preventDefault();
        void sessions.openLocalShell();
      }
    };

    window.addEventListener("keydown", handleKeyDown);
    return () => window.removeEventListener("keydown", handleKeyDown);
  }, [vault.status.unlocked, sessions]);

  const handleSaveBookmark = async (
    input: BookmarkInput,
    editingId: string | null,
  ) => {
    if (editingId) {
      await bookmarksStore.updateBookmark(editingId, input);
    } else {
      await bookmarksStore.createBookmark(input);
    }
  };

  const activeSession =
    sessions.tabs.find((t) => t.id === sessions.activeTabId) ?? null;

  return (
    <div
      className="flex h-screen w-screen flex-col overflow-hidden"
      style={{ backgroundColor: "var(--wc-bg)", color: "var(--wc-fg)" }}
    >
      {!vault.loading && !vault.status.unlocked && (
        <VaultUnlockModal
          initialized={vault.status.initialized}
          error={vault.error}
          onCreateVault={vault.createVault}
          onUnlockVault={vault.unlockVault}
          onImportBackup={vault.importBackup}
        />
      )}

      <div className="flex min-h-0 flex-1 overflow-hidden">
        <Sidebar
          activeTab={activeSidebarTab}
          collapsed={sidebarCollapsed}
          onSelectTab={setActiveSidebarTab}
          onToggleCollapse={() => setSidebarCollapsed((prev) => !prev)}
          sessionsContent={
            <SessionsPanel
              bookmarks={bookmarksStore.bookmarks}
              onNewBookmark={() => {
                setEditingBookmark(null);
                setBookmarkModalOpen(true);
              }}
              onEditBookmark={(bm) => {
                setEditingBookmark(bm);
                setBookmarkModalOpen(true);
              }}
              onDeleteBookmark={(id) => {
                void bookmarksStore.deleteBookmark(id);
              }}
              onConnectBookmark={(bm) => {
                void sessions.openBookmark(bm);
              }}
              onOpenLocalShell={() => {
                void sessions.openLocalShell();
              }}
              onOpenCredentials={() => setCredentialsModalOpen(true)}
            />
          }
        />
        <main className="flex min-w-0 flex-1 flex-col overflow-hidden">
          <TerminalWorkspace
            tabs={sessions.tabs}
            activeTabId={sessions.activeTabId}
            activeTheme={activeTheme}
            connectionError={sessions.connectionError}
            onSelectTab={sessions.selectTab}
            onCloseTab={(id) => {
              void sessions.closeTab(id);
            }}
            onReconnectTab={(tab) => {
              void sessions.reconnectTab(tab, bookmarksStore.bookmarks);
            }}
            onNewLocalShell={() => {
              void sessions.openLocalShell();
            }}
            onDismissError={sessions.clearConnectionError}
          />
        </main>
      </div>
      <TelemetryBar
        sessionLabel={
          activeSession && activeSession.protocol !== "shell"
            ? `${activeSession.label} (${activeSession.host}:${activeSession.port})`
            : undefined
        }
        activeThemeName={activeTheme.name}
        vaultUnlocked={vault.status.unlocked}
        onOpenThemeSelector={() => setThemeModalOpen(true)}
        onOpenVaultSettings={() => setVaultSettingsOpen(true)}
      />
      <ThemeSelectorModal
        open={themeModalOpen}
        selectedThemeId={selectedThemeId}
        omarchyAvailable={omarchyAvailable}
        builtinThemes={builtinThemes}
        onSelect={selectTheme}
        onClose={() => setThemeModalOpen(false)}
      />
      <VaultSettingsModal
        open={vaultSettingsOpen}
        status={vault.status}
        error={vault.error}
        onSetAutoLock={vault.setAutoLockMinutes}
        onLockNow={vault.lockVault}
        onExportBackup={vault.exportBackup}
        onImportBackup={vault.importBackup}
        onClose={() => setVaultSettingsOpen(false)}
      />
      <CredentialsModal
        open={credentialsModalOpen}
        credentials={credentialsStore.credentials}
        onCreate={credentialsStore.createCredential}
        onUpdate={credentialsStore.updateCredential}
        onDelete={credentialsStore.deleteCredential}
        onClose={() => setCredentialsModalOpen(false)}
      />
      <BookmarkModal
        open={bookmarkModalOpen}
        editingBookmark={editingBookmark}
        protocols={bookmarksStore.protocols}
        credentials={credentialsStore.credentials}
        onSave={handleSaveBookmark}
        onClose={() => setBookmarkModalOpen(false)}
      />
    </div>
  );
}
