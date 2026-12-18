import type { ITheme } from "@xterm/xterm";

export interface UiPalette {
  bg: string;
  bgElevated: string;
  bgSurface: string;
  border: string;
  fg: string;
  fgMuted: string;
  accent: string;
  accentFg: string;
  success: string;
  warning: string;
  error: string;
  info: string;
  selection: string;
}

export interface AnsiPalette {
  black: string;
  red: string;
  green: string;
  yellow: string;
  blue: string;
  magenta: string;
  cyan: string;
  white: string;
  brightBlack: string;
  brightRed: string;
  brightGreen: string;
  brightYellow: string;
  brightBlue: string;
  brightMagenta: string;
  brightCyan: string;
  brightWhite: string;
}

export interface ThemeDefinition {
  id: string;
  name: string;
  source: "builtin" | "omarchy" | string;
  ui: UiPalette;
  ansi: AnsiPalette;
}

export function applyThemeToDocument(theme: ThemeDefinition): void {
  if (typeof document === "undefined") {
    return;
  }
  const root = document.documentElement;
  root.style.setProperty("--wc-bg", theme.ui.bg);
  root.style.setProperty("--wc-bg-elevated", theme.ui.bgElevated);
  root.style.setProperty("--wc-bg-surface", theme.ui.bgSurface);
  root.style.setProperty("--wc-border", theme.ui.border);
  root.style.setProperty("--wc-fg", theme.ui.fg);
  root.style.setProperty("--wc-fg-muted", theme.ui.fgMuted);
  root.style.setProperty("--wc-accent", theme.ui.accent);
  root.style.setProperty("--wc-accent-fg", theme.ui.accentFg);
  root.style.setProperty("--wc-success", theme.ui.success);
  root.style.setProperty("--wc-warning", theme.ui.warning);
  root.style.setProperty("--wc-error", theme.ui.error);
  root.style.setProperty("--wc-info", theme.ui.info);
  root.style.setProperty("--wc-selection", theme.ui.selection);
}

export function toXtermTheme(theme: ThemeDefinition): ITheme {
  return {
    background: theme.ui.bg,
    foreground: theme.ui.fg,
    cursor: theme.ui.accent,
    cursorAccent: theme.ui.accentFg,
    selectionBackground: theme.ui.selection,
    black: theme.ansi.black,
    red: theme.ansi.red,
    green: theme.ansi.green,
    yellow: theme.ansi.yellow,
    blue: theme.ansi.blue,
    magenta: theme.ansi.magenta,
    cyan: theme.ansi.cyan,
    white: theme.ansi.white,
    brightBlack: theme.ansi.brightBlack,
    brightRed: theme.ansi.brightRed,
    brightGreen: theme.ansi.brightGreen,
    brightYellow: theme.ansi.brightYellow,
    brightBlue: theme.ansi.brightBlue,
    brightMagenta: theme.ansi.brightMagenta,
    brightCyan: theme.ansi.brightCyan,
    brightWhite: theme.ansi.brightWhite,
  };
}
