import {
  formatKeyboardEventShortcut,
  formatRecordedShortcut,
  RESERVED_SHORTCUTS,
} from "../../lib/shortcuts";

export { formatKeyboardEventShortcut, formatRecordedShortcut };

export interface MacroRecord {
  id: string;
  name: string;
  sequence: string;
  shortcut: string | null;
  createdAt: string;
  updatedAt: string;
}

export interface MacroInput {
  name: string;
  sequence: string;
  shortcut: string | null;
}

export function normalizeShortcut(raw: string): string | null {
  const trimmed = raw.trim();
  if (!trimmed) return null;

  let hasCtrl = false;
  let hasAlt = false;
  let hasShift = false;
  let mainKey: string | null = null;

  const tokens = trimmed
    .split("+")
    .map((t) => t.trim())
    .filter(Boolean);

  for (const token of tokens) {
    const lower = token.toLowerCase();
    if (lower === "ctrl" || lower === "control") {
      hasCtrl = true;
    } else if (lower === "alt" || lower === "option") {
      hasAlt = true;
    } else if (lower === "shift") {
      hasShift = true;
    } else {
      if (mainKey !== null) {
        return null;
      }
      mainKey =
        token.length === 1
          ? token.toUpperCase()
          : `${token.charAt(0).toUpperCase()}${token.slice(1).toLowerCase()}`;
    }
  }

  if (!mainKey) return null;

  const parts: string[] = [];
  if (hasCtrl) parts.push("Ctrl");
  if (hasAlt) parts.push("Alt");
  if (hasShift) parts.push("Shift");
  parts.push(mainKey);
  return parts.join("+");
}

export function validateMacroShortcut(
  raw: string,
  existingMacros: ReadonlyArray<MacroRecord>,
  editingId: string | null,
): { normalized: string | null; error: string | null } {
  const trimmed = raw.trim();
  if (!trimmed) {
    return { normalized: null, error: null };
  }

  const normalized = normalizeShortcut(trimmed);
  if (!normalized) {
    return {
      normalized: null,
      error: "Invalid shortcut format (e.g. Ctrl+Shift+M or Alt+1)",
    };
  }

  const parts = normalized.split("+");
  const hasCtrl = parts.includes("Ctrl");
  const hasAlt = parts.includes("Alt");
  const hasShift = parts.includes("Shift");

  if (!((hasCtrl && hasShift) || hasAlt)) {
    return {
      normalized: null,
      error:
        "Shortcut must use Ctrl+Shift+<key> or Alt+<key> to avoid terminal/TUI conflicts",
    };
  }

  if (RESERVED_SHORTCUTS.has(normalized.toLowerCase())) {
    return {
      normalized: null,
      error: `Shortcut '${normalized}' is reserved by Warden Control`,
    };
  }

  const conflict = existingMacros.find(
    (m) =>
      m.id !== editingId &&
      m.shortcut !== null &&
      m.shortcut.toLowerCase() === normalized.toLowerCase(),
  );
  if (conflict) {
    return {
      normalized: null,
      error: `Shortcut '${normalized}' is already assigned to '${conflict.name}'`,
    };
  }

  return { normalized, error: null };
}

export function normalizeSequenceForPty(sequence: string): string {
  // Convert LF to CR so multi-line shell macros execute each line in a PTY
  return sequence.replace(/\r?\n/g, "\r");
}
