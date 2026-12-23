import { Download, Lock, Shield, Upload, X } from "lucide-react";
import { useEffect, useState } from "react";
import type { VaultStatus } from "./types";

interface VaultSettingsModalProps {
  open: boolean;
  status: VaultStatus;
  error: string | null;
  onSetAutoLock: (minutes: number | null) => Promise<boolean>;
  onLockNow: () => Promise<void>;
  onExportBackup: (destination: string) => Promise<boolean>;
  onImportBackup: (source: string) => Promise<boolean>;
  onClose: () => void;
}

const AUTO_LOCK_OPTIONS: ReadonlyArray<{
  label: string;
  value: number | null;
}> = [
  { label: "Disabled (default)", value: null },
  { label: "5 minutes", value: 5 },
  { label: "15 minutes", value: 15 },
  { label: "30 minutes", value: 30 },
];

export function VaultSettingsModal({
  open,
  status,
  error,
  onSetAutoLock,
  onLockNow,
  onExportBackup,
  onImportBackup,
  onClose,
}: VaultSettingsModalProps) {
  const [exportPath, setExportPath] = useState("");
  const [importPath, setImportPath] = useState("");
  const [feedback, setFeedback] = useState<string | null>(null);

  useEffect(() => {
    if (!open) {
      return;
    }
    const handleKeyDown = (event: KeyboardEvent) => {
      if (event.key === "Escape") {
        event.preventDefault();
        onClose();
      }
    };
    window.addEventListener("keydown", handleKeyDown);
    return () => window.removeEventListener("keydown", handleKeyDown);
  }, [open, onClose]);

  if (!open) {
    return null;
  }

  return (
    <div
      role="dialog"
      aria-modal="true"
      aria-label="Vault Settings"
      className="fixed inset-0 z-50 flex items-center justify-center bg-black/60 p-4"
      onClick={onClose}
    >
      <div
        className="w-full max-w-md space-y-4 rounded-lg border p-4 shadow-xl"
        style={{
          backgroundColor: "var(--wc-bg-elevated)",
          borderColor: "var(--wc-border)",
          color: "var(--wc-fg)",
        }}
        onClick={(e) => e.stopPropagation()}
      >
        <div
          className="flex items-center justify-between border-b pb-2"
          style={{ borderColor: "var(--wc-border)" }}
        >
          <div className="flex items-center gap-2">
            <Shield className="h-4 w-4" style={{ color: "var(--wc-accent)" }} />
            <h2 className="text-sm font-semibold">Vault & Portable Backup</h2>
          </div>
          <button
            type="button"
            onClick={onClose}
            aria-label="Close Vault Settings"
            className="rounded p-1 hover:opacity-80"
            style={{ color: "var(--wc-fg-muted)" }}
          >
            <X className="h-4 w-4" />
          </button>
        </div>

        <div className="space-y-1 text-xs">
          <div style={{ color: "var(--wc-fg-muted)" }}>Vault File:</div>
          <div
            className="truncate rounded px-2 py-1 font-mono-terminal text-[11px]"
            style={{ backgroundColor: "var(--wc-bg)" }}
          >
            {status.vaultPath}
          </div>
        </div>

        <div className="space-y-1.5">
          <label
            htmlFor="vault-auto-lock-select"
            className="block text-xs font-medium"
          >
            Inactivity auto-lock
          </label>
          <select
            id="vault-auto-lock-select"
            value={status.autoLockMinutes ?? ""}
            onChange={(e) => {
              const val = e.target.value === "" ? null : Number(e.target.value);
              void onSetAutoLock(val);
            }}
            className="wc-select w-full rounded border px-2.5 py-1.5 text-xs outline-none"
            style={{
              backgroundColor: "var(--wc-bg-surface)",
              borderColor: "var(--wc-border)",
              color: "var(--wc-fg)",
            }}
          >
            {AUTO_LOCK_OPTIONS.map((opt) => (
              <option key={opt.label} value={opt.value ?? ""}>
                {opt.label}
              </option>
            ))}
          </select>
        </div>

        <div className="space-y-2 border-t pt-3" style={{ borderColor: "var(--wc-border)" }}>
          <div className="text-xs font-medium">Export Backup</div>
          <div className="flex gap-2">
            <input
              type="text"
              value={exportPath}
              onChange={(e) => setExportPath(e.target.value)}
              placeholder="/path/to/warden-backup.db"
              className="min-w-0 flex-1 rounded border px-2.5 py-1 text-xs outline-none"
              style={{
                backgroundColor: "var(--wc-bg)",
                borderColor: "var(--wc-border)",
                color: "var(--wc-fg)",
              }}
            />
            <button
              type="button"
              onClick={async () => {
                if (!exportPath.trim()) return;
                const ok = await onExportBackup(exportPath.trim());
                if (ok) setFeedback("Backup exported successfully.");
              }}
              className="flex items-center gap-1 rounded px-2.5 py-1 text-xs font-medium"
              style={{
                backgroundColor: "var(--wc-bg-surface)",
                color: "var(--wc-fg)",
              }}
            >
              <Download className="h-3.5 w-3.5" />
              <span>Export</span>
            </button>
          </div>
        </div>

        <div className="space-y-2">
          <div className="text-xs font-medium">Restore Backup</div>
          <div className="flex gap-2">
            <input
              type="text"
              value={importPath}
              onChange={(e) => setImportPath(e.target.value)}
              placeholder="/path/to/warden-backup.db"
              className="min-w-0 flex-1 rounded border px-2.5 py-1 text-xs outline-none"
              style={{
                backgroundColor: "var(--wc-bg)",
                borderColor: "var(--wc-border)",
                color: "var(--wc-fg)",
              }}
            />
            <button
              type="button"
              onClick={async () => {
                if (!importPath.trim()) return;
                const ok = await onImportBackup(importPath.trim());
                if (ok) {
                  setFeedback("Backup restored. Unlock with your Master Password.");
                  onClose();
                }
              }}
              className="flex items-center gap-1 rounded px-2.5 py-1 text-xs font-medium"
              style={{
                backgroundColor: "var(--wc-bg-surface)",
                color: "var(--wc-fg)",
              }}
            >
              <Upload className="h-3.5 w-3.5" />
              <span>Restore</span>
            </button>
          </div>
        </div>

        {(feedback || error) && (
          <p
            className="rounded px-2.5 py-1.5 text-xs"
            style={{
              backgroundColor: "var(--wc-bg-surface)",
              color: error ? "var(--wc-error)" : "var(--wc-success)",
            }}
          >
            {error ?? feedback}
          </p>
        )}

        <div className="flex justify-end border-t pt-3" style={{ borderColor: "var(--wc-border)" }}>
          <button
            type="button"
            onClick={() => {
              void onLockNow();
              onClose();
            }}
            className="flex items-center gap-1.5 rounded px-3 py-1.5 text-xs font-medium"
            style={{
              backgroundColor: "var(--wc-bg-surface)",
              color: "var(--wc-warning)",
            }}
          >
            <Lock className="h-3.5 w-3.5" />
            <span>Lock Vault Now</span>
          </button>
        </div>
      </div>
    </div>
  );
}
