import { Plus, RotateCcw, Trash2, X } from "lucide-react";
import { useEffect, useRef, useState } from "react";
import {
  validateRegexPattern,
  type HighlightColor,
  type HighlightRule,
} from "./semanticHighlight";

interface HighlightRulesModalProps {
  open: boolean;
  rules: ReadonlyArray<HighlightRule>;
  onToggleRule: (id: string) => void;
  onAddCustomRule: (input: {
    name: string;
    pattern: string;
    flags: string;
    color: HighlightColor;
    bold: boolean;
  }) => void;
  onDeleteRule: (id: string) => void;
  onResetDefaults: () => void;
  onClose: () => void;
}

const COLOR_OPTIONS: ReadonlyArray<{ value: HighlightColor; label: string }> = [
  { value: "red", label: "Red (Error)" },
  { value: "yellow", label: "Yellow (Warning)" },
  { value: "green", label: "Green (Success)" },
  { value: "cyan", label: "Cyan (Info)" },
  { value: "magenta", label: "Magenta (Flags)" },
  { value: "brightCyan", label: "Bright Cyan (IPs)" },
  { value: "brightBlue", label: "Bright Blue (Paths)" },
  { value: "blue", label: "Blue" },
];

export function HighlightRulesModal({
  open,
  rules,
  onToggleRule,
  onAddCustomRule,
  onDeleteRule,
  onResetDefaults,
  onClose,
}: HighlightRulesModalProps) {
  const [name, setName] = useState("");
  const [pattern, setPattern] = useState("");
  const [flags, setFlags] = useState("gi");
  const [color, setColor] = useState<HighlightColor>("yellow");
  const [bold, setBold] = useState(true);
  const [formError, setFormError] = useState<string | null>(null);

  const nameInputRef = useRef<HTMLInputElement | null>(null);
  const previousFocusRef = useRef<HTMLElement | null>(null);

  useEffect(() => {
    if (!open) return;
    previousFocusRef.current = document.activeElement as HTMLElement | null;
    nameInputRef.current?.focus();
    return () => {
      previousFocusRef.current?.focus();
    };
  }, [open]);

  if (!open) return null;

  const handleAdd = (event: React.FormEvent) => {
    event.preventDefault();
    if (!name.trim()) {
      setFormError("Rule name is required");
      return;
    }
    const regexErr = validateRegexPattern(pattern, flags);
    if (regexErr) {
      setFormError(`Invalid regex: ${regexErr}`);
      return;
    }
    setFormError(null);
    onAddCustomRule({ name, pattern, flags, color, bold });
    setName("");
    setPattern("");
  };

  return (
    <div
      role="dialog"
      aria-modal="true"
      aria-label="Semantic highlight rules"
      onKeyDown={(e) => {
        if (e.key === "Escape") {
          e.preventDefault();
          onClose();
        }
      }}
      className="fixed inset-0 z-50 flex items-center justify-center bg-black/60 p-4"
    >
      <div
        className="flex max-h-[80vh] w-full max-w-2xl flex-col rounded-lg border shadow-xl"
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
            Terminal Color-Coding (Semantic Highlight)
          </h2>
          <button
            type="button"
            onClick={onClose}
            aria-label="Close highlight rules"
            className="rounded p-1 hover:opacity-80"
            style={{ color: "var(--wc-fg-muted)" }}
          >
            <X className="h-4 w-4" />
          </button>
        </div>

        <div className="min-h-0 flex-1 space-y-4 overflow-y-auto p-4">
          <form
            onSubmit={handleAdd}
            className="space-y-2 rounded border p-3"
            style={{
              backgroundColor: "var(--wc-bg-surface)",
              borderColor: "var(--wc-border)",
            }}
          >
            <div className="text-xs font-semibold">Add Custom Regex Rule</div>
            <div className="grid grid-cols-1 gap-2 sm:grid-cols-2">
              <input
                ref={nameInputRef}
                type="text"
                value={name}
                onChange={(e) => setName(e.target.value)}
                placeholder="Rule name (e.g. HTTP 5xx)"
                aria-label="Rule name"
                className="rounded border px-2 py-1 text-xs outline-none"
                style={{
                  backgroundColor: "var(--wc-bg)",
                  borderColor: "var(--wc-border)",
                  color: "var(--wc-fg)",
                }}
              />
              <input
                type="text"
                value={pattern}
                onChange={(e) => setPattern(e.target.value)}
                placeholder="Regex pattern (e.g. \\b5\\d{2}\\b)"
                aria-label="Regex pattern"
                className="rounded border px-2 py-1 font-mono text-xs outline-none"
                style={{
                  backgroundColor: "var(--wc-bg)",
                  borderColor: "var(--wc-border)",
                  color: "var(--wc-fg)",
                }}
              />
            </div>

            <div className="flex flex-wrap items-center gap-2">
              <select
                value={color}
                onChange={(e) => setColor(e.target.value as HighlightColor)}
                aria-label="Highlight color"
                className="rounded border px-2 py-1 text-xs outline-none"
                style={{
                  backgroundColor: "var(--wc-bg)",
                  borderColor: "var(--wc-border)",
                  color: "var(--wc-fg)",
                }}
              >
                {COLOR_OPTIONS.map((opt) => (
                  <option key={opt.value} value={opt.value}>
                    {opt.label}
                  </option>
                ))}
              </select>

              <input
                type="text"
                value={flags}
                onChange={(e) => setFlags(e.target.value)}
                aria-label="Regex flags"
                className="w-16 rounded border px-2 py-1 font-mono text-xs outline-none"
                style={{
                  backgroundColor: "var(--wc-bg)",
                  borderColor: "var(--wc-border)",
                  color: "var(--wc-fg)",
                }}
              />

              <label className="flex items-center gap-1 text-xs">
                <input
                  type="checkbox"
                  checked={bold}
                  onChange={(e) => setBold(e.target.checked)}
                />
                <span>Bold</span>
              </label>

              <button
                type="submit"
                className="ml-auto flex items-center gap-1 rounded px-3 py-1 text-xs font-semibold"
                style={{
                  backgroundColor: "var(--wc-accent)",
                  color: "var(--wc-accent-fg)",
                }}
              >
                <Plus className="h-3.5 w-3.5" />
                <span>Add Rule</span>
              </button>
            </div>

            {formError && (
              <div
                role="alert"
                className="text-xs"
                style={{ color: "var(--wc-error)" }}
              >
                {formError}
              </div>
            )}
          </form>

          <div className="space-y-1.5">
            <div className="flex items-center justify-between">
              <span className="text-xs font-semibold">Active Rules</span>
              <button
                type="button"
                onClick={onResetDefaults}
                className="flex items-center gap-1 text-[11px] hover:underline"
                style={{ color: "var(--wc-fg-muted)" }}
              >
                <RotateCcw className="h-3 w-3" />
                <span>Reset Defaults</span>
              </button>
            </div>

            <ul
              className="divide-y rounded border"
              style={{
                borderColor: "var(--wc-border)",
                backgroundColor: "var(--wc-bg)",
              }}
            >
              {rules.map((rule) => (
                <li
                  key={rule.id}
                  className="flex items-center justify-between gap-2 px-3 py-2 text-xs"
                >
                  <label className="flex min-w-0 flex-1 cursor-pointer items-center gap-2">
                    <input
                      type="checkbox"
                      checked={rule.enabled}
                      onChange={() => onToggleRule(rule.id)}
                      aria-label={`Toggle ${rule.name}`}
                    />
                    <div className="min-w-0 flex-1">
                      <div className="flex items-center gap-2">
                        <span className="font-medium">{rule.name}</span>
                        <span
                          className="rounded px-1.5 py-0.5 font-mono text-[10px]"
                          style={{
                            backgroundColor: "var(--wc-bg-surface)",
                            color: "var(--wc-fg-muted)",
                          }}
                        >
                          {rule.color}
                          {rule.bold ? " · bold" : ""}
                        </span>
                      </div>
                      <div
                        className="truncate font-mono text-[11px]"
                        style={{ color: "var(--wc-fg-muted)" }}
                      >
                        /{rule.pattern}/{rule.flags}
                      </div>
                    </div>
                  </label>
                  {!rule.builtin && (
                    <button
                      type="button"
                      onClick={() => onDeleteRule(rule.id)}
                      aria-label={`Delete ${rule.name}`}
                      className="rounded p-1 hover:opacity-80"
                      style={{ color: "var(--wc-error)" }}
                    >
                      <Trash2 className="h-3.5 w-3.5" />
                    </button>
                  )}
                </li>
              ))}
            </ul>
          </div>
        </div>
      </div>
    </div>
  );
}
