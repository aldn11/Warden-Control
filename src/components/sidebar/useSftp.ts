import { useCallback, useEffect, useRef, useState } from "react";
import { invokeOrDevMock, safeListen } from "../../lib/tauri";
import type { SessionTab } from "../terminal/types";
import {
  joinRemotePath,
  parentRemotePath,
  type SftpCwdPayload,
  type SftpDirListing,
  type SftpEntry,
  type SftpSessionStatus,
  type SftpTransferProgress,
} from "./sftpTypes";

export const SFTP_CWD_CHANGED_EVENT = "sftp-cwd-changed";
export const SFTP_TRANSFER_PROGRESS_EVENT = "sftp-transfer-progress";

function extractError(err: unknown): string {
  if (typeof err === "object" && err !== null && "message" in err) {
    const msg = (err as { message: unknown }).message;
    if (typeof msg === "string") return msg;
  }
  if (err instanceof Error) return err.message;
  return "SFTP operation failed";
}

interface MockFsState {
  dirs: Record<string, SftpEntry[]>;
  files: Record<string, string>;
}

function createInitialMockFs(): MockFsState {
  return {
    dirs: {
      "/home/user": [
        {
          name: "logs",
          path: "/home/user/logs",
          isDir: true,
          isSymlink: false,
          size: 4096,
          permissions: 0o755,
          permissionsDisplay: "drwxr-xr-x",
          modified: 1700000000,
        },
        {
          name: "config.toml",
          path: "/home/user/config.toml",
          isDir: false,
          isSymlink: false,
          size: 28,
          permissions: 0o644,
          permissionsDisplay: "-rw-r--r--",
          modified: 1700000000,
        },
      ],
      "/var/log": [
        {
          name: "syslog",
          path: "/var/log/syslog",
          isDir: false,
          isSymlink: false,
          size: 2048,
          permissions: 0o640,
          permissionsDisplay: "-rw-r-----",
          modified: 1700000000,
        },
      ],
      "/home/user/logs": [],
      "/": [
        {
          name: "home",
          path: "/home",
          isDir: true,
          isSymlink: false,
          size: 4096,
          permissions: 0o755,
          permissionsDisplay: "drwxr-xr-x",
          modified: 1700000000,
        },
        {
          name: "var",
          path: "/var",
          isDir: true,
          isSymlink: false,
          size: 4096,
          permissions: 0o755,
          permissionsDisplay: "drwxr-xr-x",
          modified: 1700000000,
        },
      ],
    },
    files: {
      "/home/user/config.toml": 'env = "production"\nport = 8080\n',
      "/var/log/syslog": "INFO service started\n",
    },
  };
}

export function useSftp(activeSession: SessionTab | null) {
  const sessionId = activeSession?.id ?? null;
  const isRemoteSession =
    activeSession !== null &&
    (activeSession.protocol === "ssh" || activeSession.protocol === "sftp") &&
    activeSession.status === "connected";

  const [available, setAvailable] = useState(false);
  const [currentPath, setCurrentPath] = useState("/");
  const [entries, setEntries] = useState<SftpEntry[]>([]);
  const [loading, setLoading] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [followFolder, setFollowFolder] = useState(true);
  const [transfers, setTransfers] = useState<SftpTransferProgress[]>([]);
  const [lastDownloadNotice, setLastDownloadNotice] = useState<string | null>(
    null,
  );

  const followFolderRef = useRef(followFolder);
  followFolderRef.current = followFolder;
  const mockFsRef = useRef<MockFsState>(createInitialMockFs());

  const listDirectory = useCallback(
    async (targetPath?: string) => {
      if (!sessionId || !isRemoteSession) {
        setAvailable(false);
        setEntries([]);
        return;
      }

      setLoading(true);
      setError(null);

      try {
        const status = await invokeOrDevMock<SftpSessionStatus>(
          "sftp_status",
          { sessionId },
          () => ({
            available: true,
            homePath: "/home/user",
            currentPath: "/home/user",
          }),
        );
        if (!status.available) {
          setAvailable(false);
          setEntries([]);
          return;
        }
        setAvailable(true);
        const resolvedTarget = targetPath ?? status.currentPath ?? undefined;
        const listing = await invokeOrDevMock<SftpDirListing>(
          "sftp_list_dir",
          {
            sessionId,
            path: resolvedTarget,
            updateCwd: followFolderRef.current,
          },
          () => {
            const resolved =
              targetPath && targetPath.trim()
                ? targetPath.trim()
                : "/home/user";
            return {
              path: resolved,
              entries: [...(mockFsRef.current.dirs[resolved] ?? [])],
            };
          },
        );
        setCurrentPath(listing.path);
        setEntries(listing.entries);
      } catch (err) {
        setAvailable(false);
        setError(extractError(err));
      } finally {
        setLoading(false);
      }
    },
    [sessionId, isRemoteSession],
  );

  useEffect(() => {
    if (!sessionId || !isRemoteSession) {
      setAvailable(false);
      setEntries([]);
      setError(null);
      return;
    }
    void listDirectory();
  }, [sessionId, isRemoteSession, listDirectory]);

  // Listen for Follow Folder CWD events from OSC 7 or cd heuristic
  useEffect(() => {
    if (!sessionId || !isRemoteSession) {
      return;
    }
    let active = true;
    let unlisten: (() => void) | undefined;

    void safeListen<SftpCwdPayload>(SFTP_CWD_CHANGED_EVENT, (payload) => {
      if (!active || payload.sessionId !== sessionId) {
        return;
      }
      if (!followFolderRef.current) {
        return;
      }
      void listDirectory(payload.path);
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
  }, [sessionId, isRemoteSession, listDirectory]);

  // Listen for transfer progress events
  useEffect(() => {
    if (!sessionId) {
      return;
    }
    let active = true;
    let unlisten: (() => void) | undefined;

    void safeListen<SftpTransferProgress>(
      SFTP_TRANSFER_PROGRESS_EVENT,
      (payload) => {
        if (!active || payload.sessionId !== sessionId) {
          return;
        }
        setTransfers((prev) => {
          const exists = prev.some((t) => t.transferId === payload.transferId);
          if (exists) {
            return prev.map((t) =>
              t.transferId === payload.transferId ? payload : t,
            );
          }
          return [payload, ...prev].slice(0, 6);
        });
      },
    ).then((fn) => {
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
  }, [sessionId]);

  const goUp = useCallback(() => {
    const parent = parentRemotePath(currentPath);
    void listDirectory(parent);
  }, [currentPath, listDirectory]);

  const refresh = useCallback(() => {
    void listDirectory(currentPath);
  }, [currentPath, listDirectory]);

  const uploadFiles = useCallback(
    async (files: FileList | File[]) => {
      if (!sessionId || !isRemoteSession) return;
      const list = Array.from(files);
      if (list.length === 0) return;

      setError(null);

      for (const file of list) {
        const buffer = await file.arrayBuffer();
        const bytes = Array.from(new Uint8Array(buffer));
        const remotePath = joinRemotePath(currentPath, file.name);

        try {
          await invokeOrDevMock<string>(
            "sftp_upload_bytes",
            {
              sessionId,
              remoteDir: currentPath,
              fileName: file.name,
              bytes,
            },
            () => {
              const transferId = crypto.randomUUID();
              const progressItem: SftpTransferProgress = {
                transferId,
                sessionId,
                direction: "upload",
                fileName: file.name,
                remotePath,
                bytesTransferred: bytes.length,
                totalBytes: bytes.length,
                done: true,
                error: null,
              };
              setTransfers((prev) => [progressItem, ...prev].slice(0, 6));

              const dirEntries = mockFsRef.current.dirs[currentPath] ?? [];
              const nextEntry: SftpEntry = {
                name: file.name,
                path: remotePath,
                isDir: false,
                isSymlink: false,
                size: bytes.length,
                permissions: 0o644,
                permissionsDisplay: "-rw-r--r--",
                modified: Math.floor(Date.now() / 1000),
              };
              mockFsRef.current.dirs[currentPath] = [
                ...dirEntries.filter((e) => e.name !== file.name),
                nextEntry,
              ];
              mockFsRef.current.files[remotePath] = new TextDecoder().decode(
                new Uint8Array(bytes),
              );
              return remotePath;
            },
          );
        } catch (err) {
          setError(extractError(err));
          return;
        }
      }

      await listDirectory(currentPath);
    },
    [sessionId, isRemoteSession, currentPath, listDirectory],
  );

  const uploadLocalPaths = useCallback(
    async (localPaths: string[]) => {
      if (!sessionId || !isRemoteSession || localPaths.length === 0) return;
      setError(null);

      for (const localPath of localPaths) {
        try {
          await invokeOrDevMock<string>(
            "sftp_upload_local_file",
            {
              sessionId,
              localPath,
              remoteDir: currentPath,
            },
            () => localPath,
          );
        } catch (err) {
          setError(extractError(err));
          return;
        }
      }

      await listDirectory(currentPath);
    },
    [sessionId, isRemoteSession, currentPath, listDirectory],
  );

  const downloadFile = useCallback(
    async (entry: SftpEntry) => {
      if (!sessionId || !isRemoteSession || entry.isDir) return;
      setError(null);
      setLastDownloadNotice(null);

      try {
        let downloadedViaMock = false;
        const savedPath = await invokeOrDevMock<string>(
          "sftp_download_file",
          {
            sessionId,
            remotePath: entry.path,
            localPath: null,
          },
          () => {
            downloadedViaMock = true;
            const transferId = crypto.randomUUID();
            const progressItem: SftpTransferProgress = {
              transferId,
              sessionId,
              direction: "download",
              fileName: entry.name,
              remotePath: entry.path,
              bytesTransferred: entry.size,
              totalBytes: entry.size,
              done: true,
              error: null,
            };
            setTransfers((prev) => [progressItem, ...prev].slice(0, 6));
            return entry.name;
          },
        );
        setLastDownloadNotice(
          downloadedViaMock
            ? `Downloaded ${savedPath}`
            : `Saved to ${savedPath}`,
        );
      } catch (err) {
        setError(extractError(err));
      }
    },
    [sessionId, isRemoteSession],
  );

  const createFolder = useCallback(
    async (name: string) => {
      if (!sessionId || !isRemoteSession) return;
      const trimmed = name.trim();
      if (!trimmed) return;
      const targetPath = joinRemotePath(currentPath, trimmed);
      setError(null);

      try {
        await invokeOrDevMock<void>(
          "sftp_create_dir",
          {
            sessionId,
            path: targetPath,
          },
          () => {
            const dirEntries = mockFsRef.current.dirs[currentPath] ?? [];
            mockFsRef.current.dirs[currentPath] = [
              {
                name: trimmed,
                path: targetPath,
                isDir: true,
                isSymlink: false,
                size: 4096,
                permissions: 0o755,
                permissionsDisplay: "drwxr-xr-x",
                modified: Math.floor(Date.now() / 1000),
              },
              ...dirEntries,
            ];
            mockFsRef.current.dirs[targetPath] = [];
          },
        );
        await listDirectory(currentPath);
      } catch (err) {
        setError(extractError(err));
      }
    },
    [sessionId, isRemoteSession, currentPath, listDirectory],
  );

  const createFile = useCallback(
    async (name: string) => {
      if (!sessionId || !isRemoteSession) return;
      const trimmed = name.trim();
      if (!trimmed) return;
      const targetPath = joinRemotePath(currentPath, trimmed);
      setError(null);

      try {
        await invokeOrDevMock<void>(
          "sftp_create_file",
          {
            sessionId,
            path: targetPath,
          },
          () => {
            const dirEntries = mockFsRef.current.dirs[currentPath] ?? [];
            mockFsRef.current.dirs[currentPath] = [
              ...dirEntries,
              {
                name: trimmed,
                path: targetPath,
                isDir: false,
                isSymlink: false,
                size: 0,
                permissions: 0o644,
                permissionsDisplay: "-rw-r--r--",
                modified: Math.floor(Date.now() / 1000),
              },
            ];
            mockFsRef.current.files[targetPath] = "";
          },
        );
        await listDirectory(currentPath);
      } catch (err) {
        setError(extractError(err));
      }
    },
    [sessionId, isRemoteSession, currentPath, listDirectory],
  );

  const renameEntry = useCallback(
    async (entry: SftpEntry, newName: string) => {
      if (!sessionId || !isRemoteSession) return;
      const trimmed = newName.trim();
      if (!trimmed || trimmed === entry.name) return;
      const parent = parentRemotePath(entry.path);
      const newPath = joinRemotePath(parent, trimmed);
      setError(null);

      try {
        await invokeOrDevMock<void>(
          "sftp_rename",
          {
            sessionId,
            oldPath: entry.path,
            newPath,
          },
          () => {
            const dirEntries = mockFsRef.current.dirs[currentPath] ?? [];
            mockFsRef.current.dirs[currentPath] = dirEntries.map((e) =>
              e.path === entry.path ? { ...e, name: trimmed, path: newPath } : e,
            );
            const existingContent = mockFsRef.current.files[entry.path];
            if (existingContent !== undefined) {
              mockFsRef.current.files[newPath] = existingContent;
              delete mockFsRef.current.files[entry.path];
            }
          },
        );
        await listDirectory(currentPath);
      } catch (err) {
        setError(extractError(err));
      }
    },
    [sessionId, isRemoteSession, currentPath, listDirectory],
  );

  const deleteEntry = useCallback(
    async (entry: SftpEntry) => {
      if (!sessionId || !isRemoteSession) return;
      setError(null);

      try {
        await invokeOrDevMock<void>(
          "sftp_delete",
          {
            sessionId,
            path: entry.path,
            isDir: entry.isDir,
          },
          () => {
            const dirEntries = mockFsRef.current.dirs[currentPath] ?? [];
            mockFsRef.current.dirs[currentPath] = dirEntries.filter(
              (e) => e.path !== entry.path,
            );
            delete mockFsRef.current.files[entry.path];
          },
        );
        await listDirectory(currentPath);
      } catch (err) {
        setError(extractError(err));
      }
    },
    [sessionId, isRemoteSession, currentPath, listDirectory],
  );

  const readFile = useCallback(
    async (path: string): Promise<string> => {
      if (!sessionId || !isRemoteSession) {
        throw new Error("No active remote session");
      }
      return invokeOrDevMock<string>(
        "sftp_read_file",
        { sessionId, path },
        () => mockFsRef.current.files[path] ?? "",
      );
    },
    [sessionId, isRemoteSession],
  );

  const saveFile = useCallback(
    async (path: string, content: string): Promise<void> => {
      if (!sessionId || !isRemoteSession) {
        throw new Error("No active remote session");
      }
      await invokeOrDevMock<void>(
        "sftp_write_file",
        { sessionId, path, content },
        () => {
          mockFsRef.current.files[path] = content;
          const dirEntries = mockFsRef.current.dirs[currentPath] ?? [];
          mockFsRef.current.dirs[currentPath] = dirEntries.map((e) =>
            e.path === path ? { ...e, size: content.length } : e,
          );
        },
      );
      await listDirectory(currentPath);
    },
    [sessionId, isRemoteSession, currentPath, listDirectory],
  );

  return {
    isRemoteSession,
    available,
    currentPath,
    entries,
    loading,
    error,
    followFolder,
    transfers,
    lastDownloadNotice,
    toggleFollowFolder: () => setFollowFolder((prev) => !prev),
    navigate: listDirectory,
    goUp,
    refresh,
    uploadFiles,
    uploadLocalPaths,
    downloadFile,
    createFolder,
    createFile,
    renameEntry,
    deleteEntry,
    readFile,
    saveFile,
    clearTransfers: () => setTransfers([]),
    clearDownloadNotice: () => setLastDownloadNotice(null),
  };
}
