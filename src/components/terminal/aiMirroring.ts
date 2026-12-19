export type AiMirrorPhase = "start" | "stdout" | "stderr" | "end";

export interface AiMirrorEventPayload {
  executionId: string;
  sessionId: string;
  phase: AiMirrorPhase;
  command?: string | null;
  cwd?: string | null;
  chunk?: string | null;
  exitCode?: number | null;
}

const ANSI_RESET = "\x1b[0m";
const ANSI_CYAN_BOLD = "\x1b[1;36m";
const ANSI_CYAN = "\x1b[36m";
const ANSI_RED = "\x1b[31m";
const ANSI_GREEN_BOLD = "\x1b[1;32m";
const ANSI_RED_BOLD = "\x1b[1;31m";
const ANSI_YELLOW_BOLD = "\x1b[1;33m";
const ANSI_DIM = "\x1b[2m";

/**
 * Incremental formatter for AI Command Mirroring blocks rendered directly into xterm.js.
 *
 * Handles arbitrary chunk boundaries (including 1-byte / 1-char streaming chunks across
 * `\n` and `\r\n` boundaries) without corrupting the visual block framing.
 */
export class AiMirrorFormatter {
  private atLineStart = true;
  private pendingCarriageReturn = false;
  private activeStream: "stdout" | "stderr" | null = null;

  format(payload: AiMirrorEventPayload): string {
    switch (payload.phase) {
      case "start": {
        this.atLineStart = true;
        this.pendingCarriageReturn = false;
        this.activeStream = null;
        const cmd = payload.command ?? "";
        const cwdSuffix = payload.cwd
          ? ` ${ANSI_DIM}(${payload.cwd})${ANSI_RESET}`
          : "";
        return `\r\n${ANSI_CYAN_BOLD}┌─ [AI] $ ${cmd}${ANSI_RESET}${cwdSuffix}\r\n`;
      }
      case "stdout":
        return this.formatChunk("stdout", payload.chunk ?? "");
      case "stderr":
        return this.formatChunk("stderr", payload.chunk ?? "");
      case "end": {
        let out = "";
        if (this.pendingCarriageReturn) {
          this.pendingCarriageReturn = false;
          out += "\r\n";
          this.atLineStart = true;
        } else if (!this.atLineStart) {
          out += `${ANSI_RESET}\r\n`;
          this.atLineStart = true;
        }
        if (payload.chunk) {
          out += this.formatChunk("stderr", payload.chunk);
          if (!this.atLineStart) {
            out += `${ANSI_RESET}\r\n`;
            this.atLineStart = true;
          }
        }
        this.activeStream = null;
        if (payload.exitCode === null || payload.exitCode === undefined) {
          out += `${ANSI_YELLOW_BOLD}└─ [AI] finished (unknown exit)${ANSI_RESET}\r\n`;
        } else {
          const color =
            payload.exitCode === 0 ? ANSI_GREEN_BOLD : ANSI_RED_BOLD;
          out += `${color}└─ [AI] exit ${payload.exitCode}${ANSI_RESET}\r\n`;
        }
        return out;
      }
    }
  }

  private formatChunk(stream: "stdout" | "stderr", chunk: string): string {
    if (!chunk) {
      return "";
    }
    let out = "";

    // If switching between stdout and stderr mid-line, close the current line cleanly first
    if (
      this.activeStream !== null &&
      this.activeStream !== stream &&
      !this.atLineStart
    ) {
      out += `${ANSI_RESET}\r\n`;
      this.atLineStart = true;
      this.pendingCarriageReturn = false;
    }
    this.activeStream = stream;

    const prefix =
      stream === "stderr"
        ? `${ANSI_RED}│ ${ANSI_RESET}${ANSI_RED}`
        : `${ANSI_CYAN}│ ${ANSI_RESET}`;

    for (let i = 0; i < chunk.length; i += 1) {
      const ch = chunk[i];

      if (this.pendingCarriageReturn) {
        this.pendingCarriageReturn = false;
        if (ch === "\n") {
          out += `${ANSI_RESET}\r\n`;
          this.atLineStart = true;
          continue;
        }
        // Standalone CR: end line cleanly before emitting current char
        out += `${ANSI_RESET}\r\n`;
        this.atLineStart = true;
      }

      if (ch === "\r") {
        this.pendingCarriageReturn = true;
        continue;
      }

      if (ch === "\n") {
        if (this.atLineStart) {
          out += prefix;
        }
        out += `${ANSI_RESET}\r\n`;
        this.atLineStart = true;
        continue;
      }

      if (this.atLineStart) {
        out += prefix;
        this.atLineStart = false;
      }
      out += ch;
    }

    return out;
  }
}
