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

function parseHexColor(hex: string): [number, number, number] | null {
  const cleaned = hex.trim().replace(/^#/, "");
  if (cleaned.length === 3) {
    const c0 = cleaned.charAt(0);
    const c1 = cleaned.charAt(1);
    const c2 = cleaned.charAt(2);
    const r = Number.parseInt(c0 + c0, 16);
    const g = Number.parseInt(c1 + c1, 16);
    const b = Number.parseInt(c2 + c2, 16);
    if (Number.isNaN(r) || Number.isNaN(g) || Number.isNaN(b)) return null;
    return [r, g, b];
  }
  if (cleaned.length >= 6) {
    const r = Number.parseInt(cleaned.slice(0, 2), 16);
    const g = Number.parseInt(cleaned.slice(2, 4), 16);
    const b = Number.parseInt(cleaned.slice(4, 6), 16);
    if (Number.isNaN(r) || Number.isNaN(g) || Number.isNaN(b)) return null;
    return [r, g, b];
  }
  return null;
}

function toHexColor(r: number, g: number, b: number): string {
  const clamp = (v: number) => Math.max(0, Math.min(255, Math.round(v)));
  return (
    "#" +
    [clamp(r), clamp(g), clamp(b)]
      .map((v) => v.toString(16).padStart(2, "0"))
      .join("")
  );
}

function relativeLuminance(rgb: [number, number, number]): number {
  const channel = (c: number) => {
    const s = c / 255;
    return s <= 0.03928 ? s / 12.92 : Math.pow((s + 0.055) / 1.055, 2.4);
  };
  return 0.2126 * channel(rgb[0]) + 0.7152 * channel(rgb[1]) + 0.0722 * channel(rgb[2]);
}

export function contrastRatio(fgHex: string, bgHex: string): number {
  const fg = parseHexColor(fgHex);
  const bg = parseHexColor(bgHex);
  if (!fg || !bg) return 1;
  const l1 = relativeLuminance(fg);
  const l2 = relativeLuminance(bg);
  const lighter = Math.max(l1, l2);
  const darker = Math.min(l1, l2);
  return (lighter + 0.05) / (darker + 0.05);
}

export function isLightColor(hex: string): boolean {
  const rgb = parseHexColor(hex);
  if (!rgb) return false;
  return relativeLuminance(rgb) > 0.35;
}

/**
 * Adjusts `fgHex` toward white (on dark backgrounds) or black (on light backgrounds)
 * until it meets at least `minRatio` WCAG contrast against `bgHex`.
 */
export function ensureContrast(
  fgHex: string,
  bgHex: string,
  minRatio = 4.5,
): string {
  const fg = parseHexColor(fgHex);
  const bg = parseHexColor(bgHex);
  if (!fg || !bg) return fgHex;
  if (contrastRatio(fgHex, bgHex) >= minRatio) {
    return fgHex;
  }
  const bgLight = relativeLuminance(bg) > 0.35;
  const target: [number, number, number] = bgLight ? [15, 15, 20] : [248, 248, 252];
  let best = fgHex;
  for (let step = 1; step <= 16; step++) {
    const t = step / 16;
    const candidate = toHexColor(
      fg[0] + (target[0] - fg[0]) * t,
      fg[1] + (target[1] - fg[1]) * t,
      fg[2] + (target[2] - fg[2]) * t,
    );
    best = candidate;
    if (contrastRatio(candidate, bgHex) >= minRatio) {
      return candidate;
    }
  }
  return best;
}

export function applyThemeToDocument(theme: ThemeDefinition): void {
  if (typeof document === "undefined") {
    return;
  }
  const root = document.documentElement;
  root.style.colorScheme = isLightColor(theme.ui.bg) ? "light" : "dark";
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

  // Auto-contrasted hardware telemetry colors against the footer background
  const barBg = theme.ui.bgElevated;
  root.style.setProperty("--wc-tel-os", ensureContrast(theme.ui.info, barBg));
  root.style.setProperty("--wc-tel-cpu", ensureContrast(theme.ui.accent, barBg));
  root.style.setProperty(
    "--wc-tel-ram",
    ensureContrast(theme.ansi.magenta, barBg),
  );
  root.style.setProperty(
    "--wc-tel-net-up",
    ensureContrast(theme.ui.success, barBg),
  );
  root.style.setProperty(
    "--wc-tel-net-down",
    ensureContrast(theme.ansi.cyan, barBg),
  );
  root.style.setProperty(
    "--wc-tel-user",
    ensureContrast(theme.ui.warning, barBg),
  );
  root.style.setProperty(
    "--wc-tel-disk",
    ensureContrast(theme.ansi.brightBlue, barBg),
  );
  root.style.setProperty(
    "--wc-tel-warn",
    ensureContrast(theme.ui.warning, barBg),
  );
  root.style.setProperty(
    "--wc-tel-error",
    ensureContrast(theme.ui.error, barBg),
  );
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
