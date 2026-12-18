import { Save, X } from "lucide-react";
import { useEffect, useRef, useState } from "react";
import {
  formatKeyboardEventShortcut,
  validateMacroShortcut,
  type MacroInput,
  type MacroRecord,
} from "./macroTypes";

interface MacroModalProps {
  open: boolean;
  editingMacro: MacroRecord | null;
  initialSequence?: string;
  existingMacros: ReadonlyArray<MacroRecord>;
  onSave: (input: MacroInput, editingId: string | null) => Promise<void>;
  onClose: () => void;
}

export function MacroModal({
  open,
  editingMacro,
  initialSequence = "",
  existingMacros,
  onSave,
  onClose,
}: MacroModalProps) {
  const [name, setName] = useState("");
  const [sequence, setSequence] = useState("");
  const [shortcut, setShortcut] = useState("");
  const [error, setError] = useState<string | null>(null);
  const [saving, setSaving] = useState(false);

  const nameInputRef = useRef<HTMLInputElement | null>(null);
  const previousFocusRef = useRef<HTMLElement | null>(null);

  useEffect(() => {
    if (!open) return;
    setName(editingMacro?.name ?? "");
    setSequence(editingMacro?.sequence ?? initialSequence);
    setShortcut(editingMacro?.shortcut ?? "");
    setError(null);
  }, [open, editingMacro, initialSequence]);

  useEffect(() => {
    if (!open) return;
    previousFocusRef.current = document.activeElement as HTMLElement | null;
    nameInputRef.current?.focus();
    return () => {
      previousFocusRef.current?.focus();
    };
  }, [open]);

  if (!open) return null;

  const shortcutCheck = validateMacroShortcut(
    shortcut,
    existingMacros,
    editingMacro?.id ?? null,
  );

  const handleSubmit = async (event: React.FormEvent) => {
    event.preventDefault();
    if (!name.trim()) {
      setError("Macro name is required");
      return;
    }
    if (!sequence.length) {
      setError("Command sequence cannot be empty");
      return;
    }
    if (shortcutCheck.error) {
      setError(shortcutCheck.error);
      return;
    }

    setSaving(true);
    setError(null);
    try {
      await onSave(
        {
          name: name.trim(),
          sequence,
          shortcut: shortcutCheck.normalized,
        },
        editingMacro?.id ?? null,
      );
      onClose();
    } catch (err) {
      setError(err instanceof Error ? err.message : "Failed to save macro");
    } finally {
      setSaving(false);
    }
  };

  return (
    <div
      role="dialog"
      aria-modal="true"
      aria-label={editingMacro ? "Edit macro" : "New macro"}
      onKeyDown={(e) => {
        if (e.key === "Escape") {
          e.preventDefault();
          onClose();
        }
      }}
      className="fixed inset-0 z-50 flex items-center justify-center bg-black/60 p-4"
    >
      <div
        className="w-full max-w-md rounded-lg border shadow-xl"
        style={{
          backgroundColor: "var(--wc-bg-elevated)",
          borderColor: "var(--wc-border)",
          color: "var(--wc-fg)",
        }}
      >
        <div
          className="flex items-center justify-between border-b px-4 py-2.5"
          style={{ borderColor: "var(--wc-border)" }}
        >
          <h2 className="text-sm font-semibold">
            {editingMacro ? "Edit Macro" : "New Macro"}
          </h2>
          <button
            type="button"
            onClick={onClose}
            aria-label="Close macro dialog"
            className="rounded p-1 hover:opacity-80"
            style={{ color: "var(--wc-fg-muted)" }}
          >
            <X className="h-4 w-4" />
          </button>
        </div>

        <form onSubmit={(e) => void handleSubmit(e)} className="space-y-3 p-4">
          <div className="space-y-1">
            <label htmlFor="macro-name" className="block text-xs font-medium">
              Name
            </label>
            <input
              id="macro-name"
              ref={nameInputRef}
              type="text"
              value={name}
              onChange={(e) => setName(e.target.value)}
              placeholder="e.g. Tail Nginx Errors"
              className="w-full rounded border px-2.5 py-1.5 text-xs outline-none"
              style={{
                backgroundColor: "var(--wc-bg)",
                borderColor: "var(--wc-border)",
                color: "var(--wc-fg)",
              }}
            />
          </div>

          <div className="space-y-1">
            <label
              htmlFor="macro-sequence"
              className="block text-xs font-medium"
            >
              Command / Keystroke Sequence
            </label>
            <textarea
              id="macro-sequence"
              rows={5}
              value={sequence}
              onChange={(e) => setSequence(e.target.value)}
              placeholder={"cd /var/log/nginx\ntail -n 50 error.log\n"}
              spellCheck={false}
              className="w-full rounded border p-2 font-mono text-xs outline-none"
              style={{
                backgroundColor: "var(--wc-bg)",
                borderColor: "var(--wc-border)",
                color: "var(--wc-fg)",
              }}
            />
          </div>

          <div className="space-y-1">
            <label
              htmlFor="macro-shortcut"
              className="block text-xs font-medium"
            >
              Keyboard Shortcut (optional)
            </label>
            <input
              id="macro-shortcut"
              type="text"
              value={shortcut}
              onChange={(e) => setShortcut(e.target.value)}
              onKeyDown={(e) => {
                if (e.key === "Backspace" || e.key === "Delete") {
                  return;
                }
                const combo = formatKeyboardEventShortcut(e.nativeEvent);
                if (combo) {
                  e.preventDefault();
                  setShortcut(combo);
                }
              }}
              placeholder="e.g. Ctrl+Shift+M or Alt+1"
              className="w-full rounded border px-2.5 py-1.5 font-mono text-xs outline-none"
              style={{
                backgroundColor: "var(--wc-bg)",
                borderColor: shortcutCheck.error
                  ? "var(--wc-error)"
                  : "var(--wc-border)",
                color: "var(--wc-fg)",
              }}
            />
            {shortcutCheck.error && (
              <p
                role="alert"
                className="text-[11px]"
                style={{ color: "var(--wc-error)" }}
              >
                {shortcutCheck.error}
              </p>
            )}
          </div>

          {error && error !== shortcutCheck.error && (
            <div
              role="alert"
              className="rounded border px-2.5 py-1.5 text-xs"
              style={{
                backgroundColor: "var(--wc-bg-surface)",
                borderColor: "var(--wc-error)",
                color: "var(--wc-error)",
              }}
            >
              {error}
            </div>
          )}

          <div className="flex items-center justify-end gap-2 pt-1">
            <button
              type="button"
              onClick={onClose}
              className="rounded border px-3 py-1 text-xs"
              style={{
                borderColor: "var(--wc-border)",
                color: "var(--wc-fg-muted)",
              }}
            >
              Cancel
            </button>
            <button
              type="submit"
              disabled={saving || Boolean(shortcutCheck.error)}
              className="flex items-center gap-1.5 rounded px-3 py-1 text-xs font-semibold disabled:opacity-50"
              style={{
                backgroundColor: "var(--wc-accent)",
                color: "var(--wc-accent-fg)",
              }}
            >
              <Save className="h-3.5 w-3.5" />
              <span>{saving ? "Saving..." : "Save Macro"}</span>
            </button>
          </div>
        </form>
      </div>
    </div>
  );
}
