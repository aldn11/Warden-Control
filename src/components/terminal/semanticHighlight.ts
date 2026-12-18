export type HighlightColor =
  | "red"
  | "yellow"
  | "green"
  | "cyan"
  | "blue"
  | "magenta"
  | "brightBlue"
  | "brightCyan";

export interface HighlightRule {
  id: string;
  name: string;
  pattern: string;
  flags: string;
  color: HighlightColor;
  bold: boolean;
  enabled: boolean;
  builtin: boolean;
}

export const HIGHLIGHT_COLOR_SGR: Record<HighlightColor, string> = {
  red: "31",
  yellow: "33",
  green: "32",
  cyan: "36",
  blue: "34",
  magenta: "35",
  brightBlue: "94",
  brightCyan: "96",
};

export const DEFAULT_HIGHLIGHT_RULES: ReadonlyArray<HighlightRule> = [
  {
    id: "builtin-error",
    name: "Error",
    pattern: "\\b(ERROR|FATAL|CRITICAL|FAIL|FAILED|ERR|PANIC|Exception)\\b",
    flags: "g",
    color: "red",
    bold: true,
    enabled: true,
    builtin: true,
  },
  {
    id: "builtin-warning",
    name: "Warning",
    pattern: "\\b(WARN|WARNING|DEPRECATED|CAUTION)\\b",
    flags: "g",
    color: "yellow",
    bold: true,
    enabled: true,
    builtin: true,
  },
  {
    id: "builtin-success",
    name: "Success",
    pattern: "\\b(OK|SUCCESS|PASSED|READY|DONE|ACTIVE)\\b",
    flags: "g",
    color: "green",
    bold: true,
    enabled: true,
    builtin: true,
  },
  {
    id: "builtin-info",
    name: "Info",
    pattern: "\\b(INFO|NOTICE|DEBUG|TRACE)\\b",
    flags: "g",
    color: "cyan",
    bold: true,
    enabled: true,
    builtin: true,
  },
  {
    id: "builtin-ip",
    name: "IP Address",
    pattern:
      "\\b(?:(?:25[0-5]|2[0-4]\\d|1\\d\\d|[1-9]?\\d)\\.){3}(?:25[0-5]|2[0-4]\\d|1\\d\\d|[1-9]?\\d)(?::\\d{1,5}|/\\d{1,2})?\\b",
    flags: "g",
    color: "brightCyan",
    bold: false,
    enabled: true,
    builtin: true,
  },
  {
    id: "builtin-flags",
    name: "CLI Flags",
    pattern: "(?<=^|[\\s(\\[])(--[a-zA-Z0-9][a-zA-Z0-9_-]*|-[a-zA-Z0-9]+)(?=$|[\\s=,:;\\)\\]])",
    flags: "g",
    color: "magenta",
    bold: false,
    enabled: true,
    builtin: true,
  },
  {
    id: "builtin-paths",
    name: "File Paths",
    pattern: "(?<=^|[\\s'\"(=:])((?:~|\\.{1,2})?/[a-zA-Z0-9._-]+(?:/[a-zA-Z0-9._-]+)*)",
    flags: "g",
    color: "brightBlue",
    bold: false,
    enabled: true,
    builtin: true,
  },
];

export function validateRegexPattern(
  pattern: string,
  flags = "g",
): string | null {
  if (!pattern.trim()) {
    return "Regex pattern cannot be empty";
  }
  const normalizedFlags = flags.includes("g") ? flags : `${flags}g`;
  try {
    new RegExp(pattern, normalizedFlags);
    return null;
  } catch (err) {
    return err instanceof Error ? err.message : "Invalid regular expression";
  }
}

interface CompiledRule {
  regex: RegExp;
  openSeq: string;
}

export function compileHighlightRules(
  rules: ReadonlyArray<HighlightRule>,
): CompiledRule[] {
  const compiled: CompiledRule[] = [];
  for (const rule of rules) {
    if (!rule.enabled || !rule.pattern.trim()) continue;
    const flags = rule.flags.includes("g") ? rule.flags : `${rule.flags}g`;
    try {
      const regex = new RegExp(rule.pattern, flags);
      const code = HIGHLIGHT_COLOR_SGR[rule.color];
      const openSeq = rule.bold ? `\x1b[1;${code}m` : `\x1b[${code}m`;
      compiled.push({ regex, openSeq });
    } catch {
      // Skip invalid custom regex gracefully
    }
  }
  return compiled;
}

// Matches ANSI CSI, OSC (BEL or ST terminated), and 2-byte ESC sequences
// eslint-disable-next-line no-control-regex
const ANSI_TOKEN_RE = /(\x1b\][^\x07\x1b]*(?:\x07|\x1b\\)|\x1b\[[0-?]*[ -/]*[@-~]|\x1b[@-Z\\-_])/g;
// eslint-disable-next-line no-control-regex
const INCOMPLETE_CSI_RE = /^\x1b\[[0-?]*[ -/]*$/;

const MAX_PENDING_CSI_LEN = 64;
const MAX_PENDING_OSC_LEN = 4096;
const MAX_PENDING_LINE_LEN = 4096;

const ALT_SCREEN_ENTER = new Set(["\x1b[?1049h", "\x1b[?47h", "\x1b[?1047h"]);
const ALT_SCREEN_EXIT = new Set(["\x1b[?1049l", "\x1b[?47l", "\x1b[?1047l"]);

function isIncompleteEscapePrefix(seq: string): boolean {
  if (seq === "\x1b") {
    return true;
  }
  if (seq.startsWith("\x1b[")) {
    return seq.length <= MAX_PENDING_CSI_LEN && INCOMPLETE_CSI_RE.test(seq);
  }
  if (seq.startsWith("\x1b]")) {
    return (
      seq.length <= MAX_PENDING_OSC_LEN &&
      !seq.includes("\x07") &&
      !seq.includes("\x1b\\")
    );
  }
  return false;
}

function isSgrReset(seq: string): boolean {
  return seq === "\x1b[m" || seq === "\x1b[0m" || seq === "\x1b[00m";
}

function isSgrSequence(seq: string): boolean {
  return seq.startsWith("\x1b[") && seq.endsWith("m");
}

function highlightPlainSegment(
  text: string,
  compiled: ReadonlyArray<CompiledRule>,
): string {
  if (!text || compiled.length === 0) return text;

  interface MatchSpan {
    start: number;
    end: number;
    openSeq: string;
  }

  const spans: MatchSpan[] = [];

  for (const rule of compiled) {
    rule.regex.lastIndex = 0;
    let match = rule.regex.exec(text);
    while (match !== null) {
      if (match[0].length === 0) {
        rule.regex.lastIndex += 1;
        match = rule.regex.exec(text);
        continue;
      }
      const start = match.index;
      const end = start + match[0].length;
      const overlaps = spans.some(
        (existing) => start < existing.end && end > existing.start,
      );
      if (!overlaps) {
        spans.push({ start, end, openSeq: rule.openSeq });
      }
      match = rule.regex.exec(text);
    }
  }

  if (spans.length === 0) return text;

  spans.sort((a, b) => a.start - b.start);

  let out = "";
  let cursor = 0;
  for (const span of spans) {
    if (span.start > cursor) {
      out += text.slice(cursor, span.start);
    }
    out += `${span.openSeq}${text.slice(span.start, span.end)}\x1b[0m`;
    cursor = span.end;
  }
  if (cursor < text.length) {
    out += text.slice(cursor);
  }
  return out;
}

/**
 * Stateful ANSI-aware semantic highlighter for terminal output streams.
 * Automatically suspends highlighting inside alternate screen buffers (vim, htop, tmux),
 * buffers incomplete ANSI escape sequences and trailing line fragments across TCP chunks,
 * and never corrupts existing ANSI escape sequences.
 */
export class SemanticHighlightStream {
  private inAltScreen = false;
  private hasActiveSgr = false;
  private pendingLine = "";
  private pendingEsc = "";

  public hasPendingLine(): boolean {
    return this.pendingLine.length > 0;
  }

  public flush(
    compiledRules: ReadonlyArray<CompiledRule>,
    enabled: boolean,
  ): string {
    if (!this.pendingLine) {
      return "";
    }
    const line = this.pendingLine;
    this.pendingLine = "";
    return enabled && !this.inAltScreen && !this.hasActiveSgr
      ? highlightPlainSegment(line, compiledRules)
      : line;
  }

  public process(
    chunk: string,
    compiledRules: ReadonlyArray<CompiledRule>,
    enabled: boolean,
  ): string {
    if (!chunk && !this.pendingLine && !this.pendingEsc) {
      return "";
    }

    const work = this.pendingLine + this.pendingEsc + chunk;
    this.pendingLine = "";
    this.pendingEsc = "";

    ANSI_TOKEN_RE.lastIndex = 0;
    let out = "";
    let lastIndex = 0;
    let match = ANSI_TOKEN_RE.exec(work);

    while (match !== null) {
      if (match.index > lastIndex) {
        const plain = work.slice(lastIndex, match.index);
        out +=
          enabled && !this.inAltScreen && !this.hasActiveSgr
            ? highlightPlainSegment(plain, compiledRules)
            : plain;
      }

      const seq = match[0];
      if (ALT_SCREEN_ENTER.has(seq)) {
        this.inAltScreen = true;
      } else if (ALT_SCREEN_EXIT.has(seq)) {
        this.inAltScreen = false;
        this.hasActiveSgr = false;
      } else if (isSgrSequence(seq)) {
        this.hasActiveSgr = !isSgrReset(seq);
      }

      out += seq;
      lastIndex = match.index + seq.length;
      match = ANSI_TOKEN_RE.exec(work);
    }

    if (lastIndex < work.length) {
      let tail = work.slice(lastIndex);
      const escIdx = tail.indexOf("\x1b");
      if (escIdx !== -1) {
        const candidateEsc = tail.slice(escIdx);
        if (isIncompleteEscapePrefix(candidateEsc)) {
          this.pendingEsc = candidateEsc;
          tail = tail.slice(0, escIdx);
        }
      }

      if (tail.length > 0) {
        if (enabled && !this.inAltScreen && !this.hasActiveSgr) {
          const lastBreak = Math.max(
            tail.lastIndexOf("\n"),
            tail.lastIndexOf("\r"),
          );
          if (lastBreak !== -1) {
            const complete = tail.slice(0, lastBreak + 1);
            const remainder = tail.slice(lastBreak + 1);
            out += highlightPlainSegment(complete, compiledRules);
            if (remainder.length >= MAX_PENDING_LINE_LEN) {
              out += highlightPlainSegment(remainder, compiledRules);
            } else {
              this.pendingLine = remainder;
            }
          } else if (tail.length >= MAX_PENDING_LINE_LEN) {
            out += highlightPlainSegment(tail, compiledRules);
          } else {
            this.pendingLine = tail;
          }
        } else {
          out += tail;
        }
      }
    }

    return out;
  }
}
