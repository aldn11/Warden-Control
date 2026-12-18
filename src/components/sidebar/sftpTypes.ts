export interface SftpEntry {
  name: string;
  path: string;
  isDir: boolean;
  isSymlink: boolean;
  size: number;
  permissions: number | null;
  permissionsDisplay: string;
  modified: number | null;
}

export interface SftpDirListing {
  path: string;
  entries: SftpEntry[];
}

export interface SftpSessionStatus {
  available: boolean;
  currentPath: string | null;
  homePath: string | null;
}

export type SftpTransferDirection = "upload" | "download";

export interface SftpTransferProgress {
  transferId: string;
  sessionId: string;
  direction: SftpTransferDirection;
  fileName: string;
  remotePath: string;
  bytesTransferred: number;
  totalBytes: number;
  done: boolean;
  error: string | null;
}

export interface SftpCwdPayload {
  sessionId: string;
  path: string;
  source: string;
}

export function formatFileSize(bytes: number): string {
  if (bytes < 1024) return `${bytes} B`;
  const units = ["KB", "MB", "GB", "TB"];
  let value = bytes / 1024;
  let unitIndex = 0;
  while (value >= 1024 && unitIndex < units.length - 1) {
    value /= 1024;
    unitIndex += 1;
  }
  return `${value.toFixed(value >= 10 ? 0 : 1)} ${units[unitIndex]}`;
}

export function joinRemotePath(base: string, name: string): string {
  const trimmed = name.replace(/^\/+/, "");
  if (!base || base === "/") {
    return `/${trimmed}`;
  }
  return `${base.replace(/\/+$/, "")}/${trimmed}`;
}

export function parentRemotePath(path: string): string {
  const trimmed = path.replace(/\/+$/, "");
  if (!trimmed || trimmed === "/") {
    return "/";
  }
  const idx = trimmed.lastIndexOf("/");
  if (idx <= 0) {
    return "/";
  }
  return trimmed.slice(0, idx);
}
