import { useCallback, useEffect, useState } from "react";
import { ApprovalGateModal } from "./components/ai/ApprovalGateModal";
import { AuditLogModal } from "./components/ai/AuditLogModal";
import { SudoPromptModal } from "./components/ai/SudoPromptModal";
import { useApprovals } from "./components/ai/useApprovals";
import { useAuditLog } from "./components/ai/useAuditLog";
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

const UI_SCALE_STORAGE_KEY = "warden.uiScale";
const MIN_UI_SCALE = 0.75;
const MAX_UI_SCALE = 1.75;
const UI_SCALE_STEP = 0.05;
const BASE_FONT_SIZE = 13;

function loadInitialUiScale(): number {
  if (typeof window === "undefined") return 1;
  try {
    const raw = window.localStorage.getItem(UI_SCALE_STORAGE_KEY);
    if (!raw) return 1;
    const parsed = Number.parseFloat(raw);
    if (Number.isFinite(parsed)) {
      return Math.min(MAX_UI_SCALE, Math.max(MIN_UI_SCALE, parsed));
    }
  } catch {
    // Ignore storage errors
  }
  return 1;
}

export function App() {
  const [uiScale, setUiScale] = useState<number>(loadInitialUiScale);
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
  const [auditLogModalOpen, setAuditLogModalOpen] = useState(false);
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
  const auditLog = useAuditLog(vault.status.unlocked);

  const anyModalOpen =
    themeModalOpen ||
    vaultSettingsOpen ||
    credentialsModalOpen ||
    bookmarkModalOpen ||
    macroModalOpen ||
    highlightModalOpen ||
    auditLogModalOpen ||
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
    if (typeof document !== "undefined") {
      const scaledPx = Math.round(BASE_FONT_SIZE * uiScale * 10) / 10;
      document.documentElement.style.fontSize = `${scaledPx}px`;
    }
    try {
      window.localStorage.setItem(UI_SCALE_STORAGE_KEY, String(uiScale));
    } catch {
      // Ignore storage errors
    }
  }, [uiScale]);

  useEffect(() => {
    const handleWheel = (event: WheelEvent) => {
      if (!event.ctrlKey) {
        return;
      }
      event.preventDefault();
      const delta = event.deltaY < 0 ? UI_SCALE_STEP : -UI_SCALE_STEP;
      setUiScale((prev) => {
        const next = Math.round((prev + delta) * 100) / 100;
        return Math.min(MAX_UI_SCALE, Math.max(MIN_UI_SCALE, next));
      });
    };

    window.addEventListener("wheel", handleWheel, { passive: false });
    return () => window.removeEventListener("wheel", handleWheel);
  }, []);

  useEffect(() => {
    const handleKeyDown = (event: KeyboardEvent) => {
      // Do not hijack shortcuts while a modal (e.g. Macro shortcut recorder) is open
      if (anyModalOpen) {
        return;
      }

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
        case "openAuditLog":
          if (vault.status.unlocked) {
            event.preventDefault();
            setAuditLogModalOpen((prev) => !prev);
          }
          break;
        case "newLocalShell":
          if (vault.status.unlocked) {
            event.preventDefault();
            void sessions.openLocalShell();
          }
          break;
        case "nextSession":
        case "prevSession":
          if (sessions.tabs.length > 1) {
            event.preventDefault();
            event.stopPropagation();
            const currentIndex = sessions.tabs.findIndex(
              (t) => t.id === sessions.activeTabId,
            );
            const step = action === "nextSession" ? 1 : -1;
            const nextIndex =
              (currentIndex + step + sessions.tabs.length) %
              sessions.tabs.length;
            const nextTab = sessions.tabs[nextIndex];
            if (nextTab) {
              sessions.selectTab(nextTab.id);
            }
          }
          break;
        case "zoomReset":
          event.preventDefault();
          setUiScale(1);
          break;
      }
    };

    window.addEventListener("keydown", handleKeyDown, { capture: true });
    return () =>
      window.removeEventListener("keydown", handleKeyDown, { capture: true });
  }, [anyModalOpen, vault.status.unlocked, sessions, macrosStore, resolveActiveMacro]);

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
              canGoBack={sftp.canGoBack}
              canGoForward={sftp.canGoForward}
              onGoBack={sftp.goBack}
              onGoForward={sftp.goForward}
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
              onCancelTransfer={sftp.cancelTransfer}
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
            terminalFontSize={Math.round(BASE_FONT_SIZE * uiScale)}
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
            onChangeAiScope={(sessionId, allowedRoot) => {
              void sessions.setAiScope(sessionId, allowedRoot);
            }}
            activeSftpPath={sftp.available ? sftp.currentPath : null}
            onRunWardenContext={(sessionId) => {
              void sessions.sendInput(sessionId, "warden-ai context\r");
            }}
            onOpenAuditLog={() => {
              void auditLog.refresh();
              setAuditLogModalOpen(true);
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
        activeAiPolicy={activeSession?.protocol === "ssh" ? activeSession.aiPolicy : undefined}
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
        onCreateCredential={credentialsStore.createCredential}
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
      <AuditLogModal
        open={auditLogModalOpen}
        entries={auditLog.entries}
        loading={auditLog.loading}
        error={auditLog.error}
        activeSessionId={activeSession?.id ?? null}
        onRefresh={(filter) => auditLog.refresh(filter)}
        onClear={(scope) => auditLog.clearLogs(scope)}
        onClose={() => setAuditLogModalOpen(false)}
      />
    </div>
  );
}
