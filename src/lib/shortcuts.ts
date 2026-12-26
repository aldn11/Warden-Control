import type { MacroRecord } from "../components/sidebar/macroTypes";

export const APP_SHORTCUTS = {
  toggleSidebar: "Ctrl+Shift+B",
  sidebarSessions: "Ctrl+1",
  sidebarSftp: "Ctrl+2",
  sidebarMacros: "Ctrl+3",
  openThemes: "Ctrl+,",
  openAuditLog: "Ctrl+Shift+A",
  newLocalShell: "Ctrl+Shift+T",
  nextSession: "Ctrl+Tab",
  prevSession: "Ctrl+Shift+Tab",
  zoomReset: "Ctrl+0",
  terminalCopy: "Ctrl+Shift+C",
  terminalPaste: "Ctrl+Shift+V",
} as const;

export const RESERVED_SHORTCUTS: ReadonlySet<string> = new Set(
  Object.values(APP_SHORTCUTS).map((shortcut) => shortcut.toLowerCase()),
);

export type AppShortcutAction =
  | "toggleSidebar"
  | "sidebarSessions"
  | "sidebarSftp"
  | "sidebarMacros"
  | "openThemes"
  | "openAuditLog"
  | "newLocalShell"
  | "nextSession"
  | "prevSession"
  | "zoomReset";

export const TERMINAL_SHIFT_ENTER_SEQUENCE = "\x1b\r";

export function isShiftEnterNewline(event: KeyboardEvent): boolean {
  return (
    event.key === "Enter" &&
    event.shiftKey &&
    !event.ctrlKey &&
    !event.altKey &&
    !event.metaKey
  );
}

export function matchAppShortcut(
  event: KeyboardEvent,
): AppShortcutAction | null {
  if (!event.ctrlKey || event.altKey || event.metaKey) {
    return null;
  }
  if (event.key === "Tab" || event.code === "Tab") {
    return event.shiftKey ? "prevSession" : "nextSession";
  }
  const key = event.key.toLowerCase();
  if (key === "b" && event.shiftKey) {
    return "toggleSidebar";
  }
  if (key === "t" && event.shiftKey) {
    return "newLocalShell";
  }
  if (key === "a" && event.shiftKey) {
    return "openAuditLog";
  }
  if (!event.shiftKey) {
    if (key === "1") return "sidebarSessions";
    if (key === "2") return "sidebarSftp";
    if (key === "3") return "sidebarMacros";
    if (key === ",") return "openThemes";
    if (key === "0") return "zoomReset";
  }
  return null;
}

const CODE_TO_KEY_LABEL: Readonly<Record<string, string>> = {
  Minus: "-",
  Equal: "=",
  BracketLeft: "[",
  BracketRight: "]",
  Backslash: "\\",
  Semicolon: ";",
  Quote: "'",
  Comma: ",",
  Period: ".",
  Slash: "/",
  Backquote: "`",
  Space: "Space",
};

function resolveShortcutKeyLabel(event: KeyboardEvent): string | null {
  const key = event.key;
  if (
    key === "Control" ||
    key === "Shift" ||
    key === "Alt" ||
    key === "Meta" ||
    key === "AltGraph"
  ) {
    return null;
  }

  // Prefer physical key code for letters, digits, and function keys so Shift+Digit
  // (e.g. Ctrl+Shift+1 -> '!') and Alt+<key> international layouts match reliably.
  const code = event.code ?? "";
  if (/^Key[A-Z]$/.test(code)) {
    return code.slice(3);
  }
  if (/^Digit[0-9]$/.test(code)) {
    return code.slice(5);
  }
  if (/^F([1-9]|1[0-2])$/.test(code)) {
    return code;
  }
  const mappedCode = code ? CODE_TO_KEY_LABEL[code] : undefined;
  if (mappedCode) {
    return mappedCode;
  }

  if (!key || key === "Unidentified" || key === "Dead") {
    return null;
  }
  return key.length === 1
    ? key.toUpperCase()
    : `${key.charAt(0).toUpperCase()}${key.slice(1).toLowerCase()}`;
}

export function formatRecordedShortcut(
  event: KeyboardEvent,
): string | null {
  const keyLabel = resolveShortcutKeyLabel(event);
  if (!keyLabel) {
    return null;
  }
  const parts: string[] = [];
  if (event.ctrlKey) parts.push("Ctrl");
  if (event.altKey) parts.push("Alt");
  if (event.shiftKey) parts.push("Shift");
  parts.push(keyLabel);
  return parts.join("+");
}

export function formatKeyboardEventShortcut(
  event: KeyboardEvent,
): string | null {
  if (!((event.ctrlKey && event.shiftKey) || event.altKey)) {
    return null;
  }
  return formatRecordedShortcut(event);
}

export function findMatchingMacro(
  event: KeyboardEvent,
  macros: ReadonlyArray<MacroRecord>,
): MacroRecord | undefined {
  const combo = formatKeyboardEventShortcut(event);
  if (!combo) {
    return undefined;
  }
  const lowerCombo = combo.toLowerCase();
  return macros.find(
    (macro) =>
      macro.shortcut !== null && macro.shortcut.toLowerCase() === lowerCombo,
  );
}
