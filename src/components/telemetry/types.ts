export type HostProfile =
  | "linux-standard"
  | "termux-android"
  | "windows-ssh"
  | "network-device"
  | "unknown";

export interface TelemetrySnapshot {
  sessionId: string;
  hostProfile: HostProfile;
  degraded: boolean;
  osName: string | null;
  username: string | null;
  cpuPercent: number | null;
  ramUsedBytes: number | null;
  ramTotalBytes: number | null;
  netRxBytesPerSec: number | null;
  netTxBytesPerSec: number | null;
  diskUsedBytes: number | null;
  diskTotalBytes: number | null;
  diskPercent: number | null;
  notice: string | null;
}

export function formatBytesCompact(bytes: number): string {
  if (bytes < 1024) return `${bytes}B`;
  const units = ["K", "M", "G", "T"];
  let value = bytes / 1024;
  let idx = 0;
  while (value >= 1024 && idx < units.length - 1) {
    value /= 1024;
    idx += 1;
  }
  return `${value.toFixed(value >= 10 ? 0 : 1)}${units[idx]}`;
}

export function formatNetRate(bytesPerSec: number): string {
  return `${formatBytesCompact(bytesPerSec)}/s`;
}
