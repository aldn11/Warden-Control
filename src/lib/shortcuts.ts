import type { MacroRecord } from "../components/sidebar/macroTypes";

export const APP_SHORTCUTS = {
  toggleSidebar: "Ctrl+Shift+B",
  sidebarSessions: "Ctrl+1",
  sidebarSftp: "Ctrl+2",
  sidebarMacros: "Ctrl+3",
  openThemes: "Ctrl+,",
  newLocalShell: "Ctrl+Shift+T",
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
  | "newLocalShell";

export function matchAppShortcut(
  event: KeyboardEvent,
): AppShortcutAction | null {
  if (!event.ctrlKey || event.altKey || event.metaKey) {
    return null;
  }
  const key = event.key.toLowerCase();
  if (key === "b" && event.shiftKey) {
    return "toggleSidebar";
  }
  if (key === "t" && event.shiftKey) {
    return "newLocalShell";
  }
  if (!event.shiftKey) {
    if (key === "1") return "sidebarSessions";
    if (key === "2") return "sidebarSftp";
    if (key === "3") return "sidebarMacros";
    if (key === ",") return "openThemes";
  }
  return null;
}

export function formatKeyboardEventShortcut(
  event: KeyboardEvent,
): string | null {
  if (!((event.ctrlKey && event.shiftKey) || event.altKey)) {
    return null;
  }
  const key = event.key;
  if (
    key === "Control" ||
    key === "Shift" ||
    key === "Alt" ||
    key === "Meta"
  ) {
    return null;
  }
  const parts: string[] = [];
  if (event.ctrlKey) parts.push("Ctrl");
  if (event.altKey) parts.push("Alt");
  if (event.shiftKey) parts.push("Shift");
  parts.push(
    key.length === 1
      ? key.toUpperCase()
      : `${key.charAt(0).toUpperCase()}${key.slice(1).toLowerCase()}`,
  );
  return parts.join("+");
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
