import { useCallback, useEffect, useState } from "react";
import { ApprovalGateModal } from "./components/ai/ApprovalGateModal";
import { SudoPromptModal } from "./components/ai/SudoPromptModal";
import { useApprovals } from "./components/ai/useApprovals";
import { useMcpStatus } from "./components/ai/useMcpStatus";
import { useSudoPrompts } from "./components/ai/useSudoPrompts";
import { BookmarkModal } from "./components/sidebar/BookmarkModal";
import { MacroModal } from "./components/sidebar/MacroModal";
import { MacrosPanel } from "./components/sidebar/MacrosPanel";
import type { MacroInput, MacroRecord } from "./components/sidebar/macroTypes";
import { findMatchingMacro, matchAppShortcut } from "./lib/shortcuts";
import { SessionsPanel } from "./components/sidebar/SessionsPanel";
import { SftpPanel } from "./components/sidebar/SftpPanel";
import { Sidebar, type SidebarTab } from "./components/sidebar/Sidebar";
import type { BookmarkInput, SessionBookmark } from "./components/sidebar/types";
import { useBookmarks } from "./components/sidebar/useBookmarks";
import { useMacros } from "./components/sidebar/useMacros";
import { useSftp } from "./components/sidebar/useSftp";
import { TelemetryBar } from "./components/telemetry/TelemetryBar";
import { useTelemetry } from "./components/telemetry/useTelemetry";
import { HighlightRulesModal } from "./components/terminal/HighlightRulesModal";
import { TerminalWorkspace } from "./components/terminal/TerminalWorkspace";
import { useHighlightRules } from "./components/terminal/useHighlightRules";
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
  const [macroModalOpen, setMacroModalOpen] = useState(false);
  const [editingMacro, setEditingMacro] = useState<MacroRecord | null>(null);
  const [recordedSequenceDraft, setRecordedSequenceDraft] = useState("");
  const [highlightModalOpen, setHighlightModalOpen] = useState(false);
  const [highlightByTab, setHighlightByTab] = useState<Record<string, boolean>>(
    {},
  );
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
  const macrosStore = useMacros(vault.status.unlocked);
  const sessions = useSessions();
  const highlightStore = useHighlightRules();
  const mcpStatus = useMcpStatus(vault.status.unlocked);
  const approvals = useApprovals(vault.status.unlocked);
  const sudoPrompts = useSudoPrompts(vault.status.unlocked);

  const anyModalOpen =
    themeModalOpen ||
    vaultSettingsOpen ||
    credentialsModalOpen ||
    bookmarkModalOpen ||
    macroModalOpen ||
    highlightModalOpen ||
    approvals.pendingApprovals.length > 0 ||
    sudoPrompts.pendingPrompts.length > 0 ||
    !vault.status.unlocked;

  const resolveActiveMacro = useCallback(
    (event: KeyboardEvent): MacroRecord | undefined => {
      if (anyModalOpen || !sessions.activeTabId) {
        return undefined;
      }
      return findMatchingMacro(event, macrosStore.macros);
    },
    [anyModalOpen, sessions.activeTabId, macrosStore.macros],
  );

  useEffect(() => {
    const handleKeyDown = (event: KeyboardEvent) => {
      // Intercept user-configured macro shortcuts in capture phase before xterm.js handles them
      const matchedMacro = resolveActiveMacro(event);
      if (matchedMacro && sessions.activeTabId) {
        event.preventDefault();
        event.stopPropagation();
        void macrosStore.executeMacro(matchedMacro, sessions.activeTabId);
        return;
      }

      const action = matchAppShortcut(event);
      if (!action) {
        return;
      }

      switch (action) {
        case "toggleSidebar":
          event.preventDefault();
          setSidebarCollapsed((prev) => !prev);
          break;
        case "sidebarSessions":
          event.preventDefault();
          setActiveSidebarTab("sessions");
          setSidebarCollapsed(false);
          break;
        case "sidebarSftp":
          event.preventDefault();
          setActiveSidebarTab("sftp");
          setSidebarCollapsed(false);
          break;
        case "sidebarMacros":
          event.preventDefault();
          setActiveSidebarTab("macros");
          setSidebarCollapsed(false);
          break;
        case "openThemes":
          event.preventDefault();
          setThemeModalOpen((prev) => !prev);
          break;
        case "newLocalShell":
          if (vault.status.unlocked) {
            event.preventDefault();
            void sessions.openLocalShell();
          }
          break;
      }
    };

    window.addEventListener("keydown", handleKeyDown, { capture: true });
    return () =>
      window.removeEventListener("keydown", handleKeyDown, { capture: true });
  }, [vault.status.unlocked, sessions, macrosStore, resolveActiveMacro]);

  const handleSaveMacro = async (
    input: MacroInput,
    editingId: string | null,
  ) => {
    if (editingId) {
      await macrosStore.updateMacro(editingId, input);
    } else {
      await macrosStore.createMacro(input);
    }
  };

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
  const sftp = useSftp(activeSession);
  const telemetry = useTelemetry(activeSession);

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
                if (bm.protocol === "sftp") {
                  setActiveSidebarTab("sftp");
                  setSidebarCollapsed(false);
                }
                void sessions.openBookmark(bm);
              }}
              onOpenLocalShell={() => {
                void sessions.openLocalShell();
              }}
              onOpenCredentials={() => setCredentialsModalOpen(true)}
            />
          }
          sftpContent={
            <SftpPanel
              isRemoteSession={sftp.isRemoteSession}
              available={sftp.available}
              currentPath={sftp.currentPath}
              entries={sftp.entries}
              loading={sftp.loading}
              error={sftp.error}
              followFolder={sftp.followFolder}
              transfers={sftp.transfers}
              lastDownloadNotice={sftp.lastDownloadNotice}
              onToggleFollowFolder={sftp.toggleFollowFolder}
              onNavigate={sftp.navigate}
              onGoUp={sftp.goUp}
              onRefresh={sftp.refresh}
              onUploadFiles={sftp.uploadFiles}
              onUploadLocalPaths={sftp.uploadLocalPaths}
              onDownloadFile={sftp.downloadFile}
              onCreateFolder={sftp.createFolder}
              onCreateFile={sftp.createFile}
              onRenameEntry={sftp.renameEntry}
              onDeleteEntry={sftp.deleteEntry}
              onReadFile={sftp.readFile}
              onSaveFile={sftp.saveFile}
              onClearTransfers={sftp.clearTransfers}
              onClearDownloadNotice={sftp.clearDownloadNotice}
            />
          }
          macrosContent={
            <MacrosPanel
              macros={macrosStore.macros}
              isRecording={macrosStore.isRecording}
              recordedLength={macrosStore.recordedBuffer.length}
              hasActiveSession={activeSession !== null}
              notice={macrosStore.lastExecutedNotice}
              onNewMacro={() => {
                setEditingMacro(null);
                setRecordedSequenceDraft("");
                setMacroModalOpen(true);
              }}
              onEditMacro={(macro) => {
                setEditingMacro(macro);
                setRecordedSequenceDraft("");
                setMacroModalOpen(true);
              }}
              onDeleteMacro={(id) => {
                void macrosStore.deleteMacro(id);
              }}
              onExecuteMacro={(macro) => {
                void macrosStore.executeMacro(macro, sessions.activeTabId);
              }}
              onStartRecording={macrosStore.startRecording}
              onStopRecording={() => {
                const captured = macrosStore.stopRecording();
                setEditingMacro(null);
                setRecordedSequenceDraft(captured);
                setMacroModalOpen(true);
              }}
              onClearNotice={macrosStore.clearNotice}
            />
          }
        />
        <main className="flex min-w-0 flex-1 flex-col overflow-hidden">
          <TerminalWorkspace
            tabs={sessions.tabs}
            activeTabId={sessions.activeTabId}
            activeTheme={activeTheme}
            connectionError={sessions.connectionError}
            highlightByTab={highlightByTab}
            highlightRules={highlightStore.rules}
            onToggleTabHighlight={(sessionId) =>
              setHighlightByTab((prev) => ({
                ...prev,
                [sessionId]: !(prev[sessionId] ?? true),
              }))
            }
            onOpenHighlightSettings={() => setHighlightModalOpen(true)}
            onOpenSftpPanel={() => {
              setActiveSidebarTab("sftp");
              setSidebarCollapsed(false);
            }}
            matchesMacroShortcut={(ev) => resolveActiveMacro(ev) !== undefined}
            onUserInput={(_sid, data) => macrosStore.appendRecordedInput(data)}
            onSelectTab={sessions.selectTab}
            onCloseTab={(id) => {
              void sessions.closeTab(id);
            }}
            onReconnectTab={(tab) => {
              void sessions.reconnectTab(tab, bookmarksStore.bookmarks);
            }}
            onChangeAiPolicy={(sessionId, policy) => {
              void sessions.setAiPolicy(sessionId, policy);
            }}
            mcpStatus={mcpStatus}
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
        telemetry={telemetry}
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
      <MacroModal
        open={macroModalOpen}
        editingMacro={editingMacro}
        initialSequence={recordedSequenceDraft}
        existingMacros={macrosStore.macros}
        onSave={handleSaveMacro}
        onClose={() => setMacroModalOpen(false)}
      />
      <HighlightRulesModal
        open={highlightModalOpen}
        rules={highlightStore.rules}
        onToggleRule={highlightStore.toggleRule}
        onAddCustomRule={highlightStore.addCustomRule}
        onDeleteRule={highlightStore.deleteRule}
        onResetDefaults={highlightStore.resetDefaults}
        onClose={() => setHighlightModalOpen(false)}
      />
      <ApprovalGateModal
        requests={approvals.pendingApprovals}
        onApprove={approvals.approve}
        onEditAndApprove={approvals.editAndApprove}
        onDeny={approvals.deny}
      />
      <SudoPromptModal
        requests={sudoPrompts.pendingPrompts}
        onSubmit={sudoPrompts.submitPassword}
        onCancel={sudoPrompts.cancelPrompt}
      />
    </div>
  );
}
