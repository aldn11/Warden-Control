import {
  ArrowLeft,
  ArrowRight,
  ArrowUp,
  Download,
  File as FileIcon,
  FilePlus,
  Folder,
  FolderPlus,
  FolderTree,
  Link,
  Pencil,
  RefreshCw,
  Trash2,
  Unlink,
  Upload,
  X,
} from "lucide-react";
import { useEffect, useRef, useState } from "react";
import { safeOnDragDropEvent } from "../../lib/tauri";
import { RemoteFileEditorModal } from "./RemoteFileEditorModal";
import {
  formatFileSize,
  type SftpEntry,
  type SftpTransferProgress,
} from "./sftpTypes";

interface SftpPanelProps {
  isRemoteSession: boolean;
  available: boolean;
  currentPath: string;
  entries: ReadonlyArray<SftpEntry>;
  loading: boolean;
  error: string | null;
  followFolder: boolean;
  transfers: ReadonlyArray<SftpTransferProgress>;
  lastDownloadNotice: string | null;
  onToggleFollowFolder: () => void;
  onNavigate: (path: string) => Promise<void>;
  onGoUp: () => void;
  canGoBack?: boolean;
  canGoForward?: boolean;
  onGoBack?: () => void;
  onGoForward?: () => void;
  onRefresh: () => void;
  onUploadFiles: (files: FileList | File[]) => Promise<void>;
  onUploadLocalPaths?: (paths: string[]) => Promise<void>;
  onDownloadFile: (entry: SftpEntry) => Promise<void>;
  onCreateFolder: (name: string) => Promise<void>;
  onCreateFile: (name: string) => Promise<void>;
  onRenameEntry: (entry: SftpEntry, newName: string) => Promise<void>;
  onDeleteEntry: (entry: SftpEntry) => Promise<void>;
  onReadFile: (path: string) => Promise<string>;
  onSaveFile: (path: string, content: string) => Promise<void>;
  onCancelTransfer?: (transferId: string) => void;
  onClearTransfers: () => void;
  onClearDownloadNotice: () => void;
}

type InlinePromptMode =
  | { kind: "new-folder" }
  | { kind: "new-file" }
  | { kind: "rename"; entry: SftpEntry }
  | { kind: "delete"; entry: SftpEntry }
  | null;

export function SftpPanel({
  isRemoteSession,
  available,
  currentPath,
  entries,
  loading,
  error,
  followFolder,
  transfers,
  lastDownloadNotice,
  onToggleFollowFolder,
  onNavigate,
  onGoUp,
  canGoBack = false,
  canGoForward = false,
  onGoBack,
  onGoForward,
  onRefresh,
  onUploadFiles,
  onUploadLocalPaths,
  onDownloadFile,
  onCreateFolder,
  onCreateFile,
  onRenameEntry,
  onDeleteEntry,
  onReadFile,
  onSaveFile,
  onCancelTransfer,
  onClearTransfers,
  onClearDownloadNotice,
}: SftpPanelProps) {
  const [pathInput, setPathInput] = useState(currentPath);
  const [isDragOver, setIsDragOver] = useState(false);
  const [promptMode, setPromptMode] = useState<InlinePromptMode>(null);
  const [promptValue, setPromptValue] = useState("");
  const [editorState, setEditorState] = useState<{
    open: boolean;
    path: string | null;
    content: string;
  }>({ open: false, path: null, content: "" });
  const [editorLoadError, setEditorLoadError] = useState<string | null>(null);
  const fileInputRef = useRef<HTMLInputElement | null>(null);
  const dropZoneRef = useRef<HTMLDivElement | null>(null);
  const onUploadLocalPathsRef = useRef(onUploadLocalPaths);
  onUploadLocalPathsRef.current = onUploadLocalPaths;

  useEffect(() => {
    setPathInput(currentPath);
  }, [currentPath]);

  // Native Tauri v2 drag-and-drop listener (required when dragDropEnabled is true)
  useEffect(() => {
    if (!isRemoteSession || !available) {
      setIsDragOver(false);
      return;
    }

    let active = true;
    let unlisten: (() => void) | undefined;

    const isInsideDropZone = (pos: { x: number; y: number }): boolean => {
      const el = dropZoneRef.current;
      if (!el) return false;
      const rect = el.getBoundingClientRect();
      const scale = window.devicePixelRatio || 1;
      const x = pos.x / scale;
      const y = pos.y / scale;
      return (
        x >= rect.left &&
        x <= rect.right &&
        y >= rect.top &&
        y <= rect.bottom
      );
    };

    void safeOnDragDropEvent((event) => {
      if (!active) return;
      if (event.type === "enter" || event.type === "over") {
        setIsDragOver(isInsideDropZone(event.position));
      } else if (event.type === "leave") {
        setIsDragOver(false);
      } else if (event.type === "drop") {
        setIsDragOver(false);
        if (event.paths.length > 0 && isInsideDropZone(event.position)) {
          void onUploadLocalPathsRef.current?.(event.paths);
        }
      }
    }).then((fn) => {
      if (!active) {
        fn();
      } else {
        unlisten = fn;
      }
    });

    return () => {
      active = false;
      unlisten?.();
    };
  }, [isRemoteSession, available]);

  if (!isRemoteSession) {
    return (
      <div
        className="flex h-full flex-col items-center justify-center gap-2 p-4 text-center text-xs"
        style={{ color: "var(--wc-fg-muted)" }}
      >
        <FolderTree className="h-6 w-6 opacity-50" />
        <p>Connect to an SSH or SFTP session to browse remote files.</p>
      </div>
    );
  }

  if (!available && !loading) {
    return (
      <div
        className="flex h-full flex-col items-center justify-center gap-2 p-4 text-center text-xs"
        style={{ color: "var(--wc-fg-muted)" }}
      >
        <FolderTree className="h-6 w-6 opacity-50" />
        <p>SFTP subsystem is unavailable on this host.</p>
      </div>
    );
  }

  const handleOpenFile = async (entry: SftpEntry) => {
    setEditorLoadError(null);
    try {
      const content = await onReadFile(entry.path);
      setEditorState({ open: true, path: entry.path, content });
    } catch (err) {
      setEditorLoadError(
        err instanceof Error ? err.message : "Failed to open remote file",
      );
    }
  };

  const handlePromptSubmit = async (event: React.FormEvent) => {
    event.preventDefault();
    if (!promptMode) return;
    if (promptMode.kind === "new-folder") {
      await onCreateFolder(promptValue);
    } else if (promptMode.kind === "new-file") {
      await onCreateFile(promptValue);
    } else if (promptMode.kind === "rename") {
      await onRenameEntry(promptMode.entry, promptValue);
    }
    setPromptMode(null);
    setPromptValue("");
  };

  const handleDragOver = (event: React.DragEvent) => {
    event.preventDefault();
    setIsDragOver(true);
  };

  const handleDragLeave = (event: React.DragEvent) => {
    if (event.currentTarget.contains(event.relatedTarget as Node | null)) {
      return;
    }
    setIsDragOver(false);
  };

  const handleDrop = (event: React.DragEvent) => {
    event.preventDefault();
    setIsDragOver(false);
    if (event.dataTransfer.files && event.dataTransfer.files.length > 0) {
      void onUploadFiles(event.dataTransfer.files);
    }
  };

  const handleMouseDown = (event: React.MouseEvent) => {
    if (event.button === 3) {
      event.preventDefault();
      event.stopPropagation();
      if (canGoBack) {
        onGoBack?.();
      }
    } else if (event.button === 4) {
      event.preventDefault();
      event.stopPropagation();
      if (canGoForward) {
        onGoForward?.();
      }
    }
  };

  const handleMouseSideButtonSuppress = (event: React.MouseEvent) => {
    if (event.button === 3 || event.button === 4) {
      event.preventDefault();
      event.stopPropagation();
    }
  };

  return (
    <div
      ref={dropZoneRef}
      className="flex h-full flex-col gap-2"
      onMouseDown={handleMouseDown}
      onMouseUp={handleMouseSideButtonSuppress}
      onAuxClick={handleMouseSideButtonSuppress}
      onDragOver={handleDragOver}
      onDragLeave={handleDragLeave}
      onDrop={handleDrop}
      data-testid="sftp-drop-zone"
    >
      {/* Toolbar */}
      <div className="flex items-center justify-between gap-1">
        <div className="flex items-center gap-0.5">
          {onGoBack && (
            <button
              type="button"
              onClick={onGoBack}
              disabled={!canGoBack}
              title="Back (Mouse Back button)"
              aria-label="Back"
              className="rounded p-1 hover:opacity-80 disabled:opacity-35"
              style={{ color: "var(--wc-fg-muted)" }}
            >
              <ArrowLeft className="h-3.5 w-3.5" />
            </button>
          )}
          {onGoForward && (
            <button
              type="button"
              onClick={onGoForward}
              disabled={!canGoForward}
              title="Forward (Mouse Forward button)"
              aria-label="Forward"
              className="rounded p-1 hover:opacity-80 disabled:opacity-35"
              style={{ color: "var(--wc-fg-muted)" }}
            >
              <ArrowRight className="h-3.5 w-3.5" />
            </button>
          )}
          <button
            type="button"
            onClick={onGoUp}
            title="Parent directory"
            aria-label="Parent directory"
            className="rounded p-1 hover:opacity-80"
            style={{ color: "var(--wc-fg-muted)" }}
          >
            <ArrowUp className="h-3.5 w-3.5" />
          </button>
          <button
            type="button"
            onClick={onRefresh}
            title="Refresh directory"
            aria-label="Refresh directory"
            className="rounded p-1 hover:opacity-80"
            style={{ color: "var(--wc-fg-muted)" }}
          >
            <RefreshCw className={`h-3.5 w-3.5 ${loading ? "animate-spin" : ""}`} />
          </button>
          <button
            type="button"
            onClick={onToggleFollowFolder}
            title={
              followFolder
                ? "Follow Folder: ON (click to lock)"
                : "Follow Folder: Locked (click to unlock)"
            }
            aria-label={
              followFolder ? "Lock Follow Folder" : "Unlock Follow Folder"
            }
            aria-pressed={followFolder}
            className="flex items-center gap-1 rounded px-1.5 py-0.5 text-[10px] font-medium"
            style={{
              backgroundColor: followFolder
                ? "var(--wc-bg-surface)"
                : "transparent",
              color: followFolder ? "var(--wc-accent)" : "var(--wc-fg-muted)",
            }}
          >
            {followFolder ? (
              <Link className="h-3 w-3" />
            ) : (
              <Unlink className="h-3 w-3" />
            )}
            <span>{followFolder ? "Follow" : "Locked"}</span>
          </button>
        </div>

        <div className="flex items-center gap-0.5">
          <button
            type="button"
            onClick={() => fileInputRef.current?.click()}
            title="Upload file"
            aria-label="Upload file"
            className="rounded p-1 hover:opacity-80"
            style={{ color: "var(--wc-fg-muted)" }}
          >
            <Upload className="h-3.5 w-3.5" />
          </button>
          <input
            ref={fileInputRef}
            type="file"
            multiple
            className="hidden"
            onChange={(e) => {
              if (e.target.files) {
                void onUploadFiles(e.target.files);
                e.target.value = "";
              }
            }}
          />
          <button
            type="button"
            onClick={() => {
              setPromptMode({ kind: "new-folder" });
              setPromptValue("");
            }}
            title="New folder"
            aria-label="New folder"
            className="rounded p-1 hover:opacity-80"
            style={{ color: "var(--wc-fg-muted)" }}
          >
            <FolderPlus className="h-3.5 w-3.5" />
          </button>
          <button
            type="button"
            onClick={() => {
              setPromptMode({ kind: "new-file" });
              setPromptValue("");
            }}
            title="New file"
            aria-label="New file"
            className="rounded p-1 hover:opacity-80"
            style={{ color: "var(--wc-fg-muted)" }}
          >
            <FilePlus className="h-3.5 w-3.5" />
          </button>
        </div>
      </div>

      {/* Path input */}
      <form
        onSubmit={(e) => {
          e.preventDefault();
          void onNavigate(pathInput);
        }}
      >
        <input
          type="text"
          value={pathInput}
          onChange={(e) => setPathInput(e.target.value)}
          aria-label="Remote path"
          className="w-full rounded border px-2 py-1 font-mono text-[11px] outline-none"
          style={{
            backgroundColor: "var(--wc-bg)",
            borderColor: "var(--wc-border)",
            color: "var(--wc-fg)",
          }}
        />
      </form>

      {/* Inline prompt for New Folder / New File / Rename / Delete */}
      {promptMode && promptMode.kind !== "delete" && (
        <form
          onSubmit={(e) => void handlePromptSubmit(e)}
          className="flex items-center gap-1 rounded border p-1.5"
          style={{
            backgroundColor: "var(--wc-bg-surface)",
            borderColor: "var(--wc-border)",
          }}
        >
          <input
            type="text"
            autoFocus
            value={promptValue}
            onChange={(e) => setPromptValue(e.target.value)}
            placeholder={
              promptMode.kind === "new-folder"
                ? "Folder name..."
                : promptMode.kind === "new-file"
                  ? "File name..."
                  : "New name..."
            }
            aria-label="Entry name"
            className="min-w-0 flex-1 rounded border px-1.5 py-0.5 text-xs outline-none"
            style={{
              backgroundColor: "var(--wc-bg)",
              borderColor: "var(--wc-border)",
              color: "var(--wc-fg)",
            }}
          />
          <button
            type="submit"
            className="rounded px-2 py-0.5 text-[11px] font-semibold"
            style={{
              backgroundColor: "var(--wc-accent)",
              color: "var(--wc-accent-fg)",
            }}
          >
            OK
          </button>
          <button
            type="button"
            onClick={() => setPromptMode(null)}
            aria-label="Cancel action"
            className="rounded p-0.5"
            style={{ color: "var(--wc-fg-muted)" }}
          >
            <X className="h-3.5 w-3.5" />
          </button>
        </form>
      )}

      {promptMode && promptMode.kind === "delete" && (
        <div
          role="alertdialog"
          aria-label="Confirm delete"
          className="flex flex-col gap-1.5 rounded border p-2 text-xs"
          style={{
            backgroundColor: "var(--wc-bg-surface)",
            borderColor: "var(--wc-error)",
          }}
        >
          <span>
            Delete <strong>{promptMode.entry.name}</strong>?
          </span>
          <div className="flex items-center justify-end gap-1.5">
            <button
              type="button"
              onClick={() => setPromptMode(null)}
              className="rounded border px-2 py-0.5 text-[11px]"
              style={{
                borderColor: "var(--wc-border)",
                color: "var(--wc-fg-muted)",
              }}
            >
              Cancel
            </button>
            <button
              type="button"
              onClick={() => {
                const target = promptMode.entry;
                setPromptMode(null);
                void onDeleteEntry(target);
              }}
              className="rounded px-2 py-0.5 text-[11px] font-semibold"
              style={{
                backgroundColor: "var(--wc-error)",
                color: "var(--wc-accent-fg)",
              }}
            >
              Delete
            </button>
          </div>
        </div>
      )}

      {(error || editorLoadError) && (
        <div
          role="alert"
          className="rounded border px-2 py-1 text-[11px]"
          style={{
            backgroundColor: "var(--wc-bg-surface)",
            borderColor: "var(--wc-error)",
            color: "var(--wc-error)",
          }}
        >
          {error ?? editorLoadError}
        </div>
      )}

      {lastDownloadNotice && (
        <div
          role="status"
          className="flex items-center justify-between rounded border px-2 py-1 text-[11px]"
          style={{
            backgroundColor: "var(--wc-bg-surface)",
            borderColor: "var(--wc-border)",
            color: "var(--wc-success)",
          }}
        >
          <span className="truncate">{lastDownloadNotice}</span>
          <button
            type="button"
            onClick={onClearDownloadNotice}
            aria-label="Dismiss download notice"
          >
            <X className="h-3 w-3" />
          </button>
        </div>
      )}

      {/* Drag-and-drop highlight + File list */}
      <div
        className="relative min-h-0 flex-1 overflow-y-auto rounded border"
        style={{
          borderColor: isDragOver ? "var(--wc-accent)" : "var(--wc-border)",
          backgroundColor: "var(--wc-bg)",
        }}
      >
        {isDragOver && (
          <div
            className="pointer-events-none absolute inset-0 z-10 flex items-center justify-center text-xs font-semibold"
            style={{
              backgroundColor: "var(--wc-bg-surface)",
              color: "var(--wc-accent)",
              opacity: 0.92,
            }}
          >
            Drop files to upload to {currentPath}
          </div>
        )}

        {entries.length === 0 && !loading ? (
          <div
            className="p-4 text-center text-[11px]"
            style={{ color: "var(--wc-fg-muted)" }}
          >
            Empty directory. Drop files here to upload.
          </div>
        ) : (
          <ul className="divide-y" style={{ borderColor: "var(--wc-border)" }}>
            {entries.map((entry) => (
              <li
                key={entry.path}
                className="group flex items-center justify-between gap-1 px-2 py-1 text-xs hover:opacity-95"
              >
                <button
                  type="button"
                  onClick={() => {
                    if (entry.isDir) {
                      void onNavigate(entry.path);
                    } else {
                      void handleOpenFile(entry);
                    }
                  }}
                  className="flex min-w-0 flex-1 items-center gap-1.5 text-left"
                >
                  {entry.isDir ? (
                    <Folder
                      className="h-3.5 w-3.5 shrink-0"
                      style={{ color: "var(--wc-accent)" }}
                    />
                  ) : (
                    <FileIcon
                      className="h-3.5 w-3.5 shrink-0"
                      style={{ color: "var(--wc-fg-muted)" }}
                    />
                  )}
                  <div className="min-w-0 flex-1">
                    <div className="truncate font-mono text-[11px]">
                      {entry.name}
                    </div>
                    <div
                      className="flex items-center gap-2 font-mono text-[10px]"
                      style={{ color: "var(--wc-fg-muted)" }}
                    >
                      <span>{entry.permissionsDisplay}</span>
                      {!entry.isDir && <span>{formatFileSize(entry.size)}</span>}
                    </div>
                  </div>
                </button>

                <div className="flex shrink-0 items-center gap-0.5 opacity-80 group-hover:opacity-100">
                  {!entry.isDir && (
                    <button
                      type="button"
                      onClick={() => void onDownloadFile(entry)}
                      title={`Download ${entry.name}`}
                      aria-label={`Download ${entry.name}`}
                      className="rounded p-1 hover:opacity-80"
                      style={{ color: "var(--wc-fg-muted)" }}
                    >
                      <Download className="h-3 w-3" />
                    </button>
                  )}
                  <button
                    type="button"
                    onClick={() => {
                      setPromptMode({ kind: "rename", entry });
                      setPromptValue(entry.name);
                    }}
                    title={`Rename ${entry.name}`}
                    aria-label={`Rename ${entry.name}`}
                    className="rounded p-1 hover:opacity-80"
                    style={{ color: "var(--wc-fg-muted)" }}
                  >
                    <Pencil className="h-3 w-3" />
                  </button>
                  <button
                    type="button"
                    onClick={() => setPromptMode({ kind: "delete", entry })}
                    title={`Delete ${entry.name}`}
                    aria-label={`Delete ${entry.name}`}
                    className="rounded p-1 hover:opacity-80"
                    style={{ color: "var(--wc-error)" }}
                  >
                    <Trash2 className="h-3 w-3" />
                  </button>
                </div>
              </li>
            ))}
          </ul>
        )}
      </div>

      {/* Transfer progress panel */}
      {transfers.length > 0 && (
        <div
          aria-label="SFTP transfers"
          className="space-y-1 rounded border p-1.5 text-[11px]"
          style={{
            backgroundColor: "var(--wc-bg-surface)",
            borderColor: "var(--wc-border)",
          }}
        >
          <div className="flex items-center justify-between">
            <span className="font-semibold" style={{ color: "var(--wc-fg)" }}>
              Transfers
            </span>
            <button
              type="button"
              onClick={onClearTransfers}
              className="text-[10px] hover:underline"
              style={{ color: "var(--wc-fg-muted)" }}
            >
              Clear
            </button>
          </div>
          {transfers.map((tr) => {
            const pct =
              tr.totalBytes > 0
                ? Math.min(100, Math.round((tr.bytesTransferred / tr.totalBytes) * 100))
                : tr.done
                  ? 100
                  : 0;
            return (
              <div key={tr.transferId} className="space-y-0.5">
                <div className="flex items-center justify-between gap-1">
                  <span className="truncate font-mono">
                    {tr.direction === "upload" ? "↑" : "↓"} {tr.fileName}
                  </span>
                  <div className="flex shrink-0 items-center gap-1">
                    <span
                      style={{
                        color: tr.error
                          ? "var(--wc-error)"
                          : tr.done
                            ? "var(--wc-success)"
                            : "var(--wc-accent)",
                      }}
                    >
                      {tr.error ? "Failed" : `${pct}%`}
                    </span>
                    {!tr.done && onCancelTransfer && (
                      <button
                        type="button"
                        onClick={() => onCancelTransfer(tr.transferId)}
                        title={`Cancel ${tr.fileName}`}
                        aria-label={`Cancel ${tr.fileName}`}
                        className="rounded p-0.5 hover:opacity-80"
                        style={{ color: "var(--wc-error)" }}
                      >
                        <X className="h-3 w-3" />
                      </button>
                    )}
                  </div>
                </div>
                <div
                  className="h-1 w-full overflow-hidden rounded"
                  style={{ backgroundColor: "var(--wc-bg)" }}
                >
                  <div
                    className="h-full transition-all"
                    style={{
                      width: `${pct}%`,
                      backgroundColor: tr.error
                        ? "var(--wc-error)"
                        : "var(--wc-accent)",
                    }}
                  />
                </div>
              </div>
            );
          })}
        </div>
      )}

      <RemoteFileEditorModal
        open={editorState.open}
        filePath={editorState.path}
        initialContent={editorState.content}
        onSave={onSaveFile}
        onClose={() =>
          setEditorState({ open: false, path: null, content: "" })
        }
      />
    </div>
  );
}
