import { Save, X } from "lucide-react";
import { useEffect, useRef, useState } from "react";

interface RemoteFileEditorModalProps {
  open: boolean;
  filePath: string | null;
  initialContent: string;
  onSave: (path: string, content: string) => Promise<void>;
  onClose: () => void;
}

export function RemoteFileEditorModal({
  open,
  filePath,
  initialContent,
  onSave,
  onClose,
}: RemoteFileEditorModalProps) {
  const [content, setContent] = useState(initialContent);
  const [saving, setSaving] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const textareaRef = useRef<HTMLTextAreaElement | null>(null);
  const previousFocusRef = useRef<HTMLElement | null>(null);

  useEffect(() => {
    setContent(initialContent);
    setError(null);
  }, [initialContent, filePath]);

  useEffect(() => {
    if (!open) return;
    previousFocusRef.current = document.activeElement as HTMLElement | null;
    textareaRef.current?.focus();

    return () => {
      previousFocusRef.current?.focus();
    };
  }, [open]);

  if (!open || !filePath) {
    return null;
  }

  const isDirty = content !== initialContent;

  const handleSave = async () => {
    setSaving(true);
    setError(null);
    try {
      await onSave(filePath, content);
      onClose();
    } catch (err) {
      setError(
        err instanceof Error ? err.message : "Failed to save remote file",
      );
    } finally {
      setSaving(false);
    }
  };

  const handleKeyDown = (event: React.KeyboardEvent) => {
    if (event.key === "Escape") {
      event.preventDefault();
      onClose();
    } else if ((event.ctrlKey || event.metaKey) && event.key.toLowerCase() === "s") {
      event.preventDefault();
      void handleSave();
    }
  };

  return (
    <div
      role="dialog"
      aria-modal="true"
      aria-label={`Edit remote file ${filePath}`}
      onKeyDown={handleKeyDown}
      className="fixed inset-0 z-50 flex items-center justify-center bg-black/60 p-4"
    >
      <div
        className="flex h-[75vh] w-full max-w-3xl flex-col rounded-lg border shadow-xl"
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
          <div className="flex min-w-0 items-center gap-2">
            <h2 className="truncate font-mono text-xs font-semibold">
              {filePath}
            </h2>
            {isDirty && (
              <span
                className="rounded px-1.5 py-0.5 text-[10px] font-medium"
                style={{
                  backgroundColor: "var(--wc-bg-surface)",
                  color: "var(--wc-warning)",
                }}
              >
                Modified
              </span>
            )}
          </div>
          <button
            type="button"
            onClick={onClose}
            aria-label="Close remote file editor"
            className="rounded p-1 hover:opacity-80"
            style={{ color: "var(--wc-fg-muted)" }}
          >
            <X className="h-4 w-4" />
          </button>
        </div>

        {error && (
          <div
            role="alert"
            className="border-b px-4 py-2 text-xs"
            style={{
              backgroundColor: "var(--wc-bg-surface)",
              borderColor: "var(--wc-border)",
              color: "var(--wc-error)",
            }}
          >
            {error}
          </div>
        )}

        <textarea
          ref={textareaRef}
          value={content}
          onChange={(e) => setContent(e.target.value)}
          spellCheck={false}
          aria-label="Remote file content"
          className="min-h-0 flex-1 resize-none p-3 font-mono text-xs outline-none"
          style={{
            backgroundColor: "var(--wc-bg)",
            color: "var(--wc-fg)",
          }}
        />

        <div
          className="flex items-center justify-between border-t px-4 py-2"
          style={{ borderColor: "var(--wc-border)" }}
        >
          <span className="text-[11px]" style={{ color: "var(--wc-fg-muted)" }}>
            Ctrl+S to save and upload · Esc to close
          </span>
          <div className="flex items-center gap-2">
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
              type="button"
              disabled={saving}
              onClick={() => void handleSave()}
              className="flex items-center gap-1.5 rounded px-3 py-1 text-xs font-semibold disabled:opacity-50"
              style={{
                backgroundColor: "var(--wc-accent)",
                color: "var(--wc-accent-fg)",
              }}
            >
              <Save className="h-3.5 w-3.5" />
              <span>{saving ? "Uploading..." : "Save & Upload"}</span>
            </button>
          </div>
        </div>
      </div>
    </div>
  );
}
