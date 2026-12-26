import { FitAddon } from "@xterm/addon-fit";
import { WebLinksAddon } from "@xterm/addon-web-links";
import { Terminal } from "@xterm/xterm";
import "@xterm/xterm/css/xterm.css";
import { useEffect, useMemo, useRef } from "react";
import {
  isShiftEnterNewline,
  matchAppShortcut,
  TERMINAL_SHIFT_ENTER_SEQUENCE,
} from "../../lib/shortcuts";
import { safeInvoke, safeListen } from "../../lib/tauri";
import { toXtermTheme, type ThemeDefinition } from "../../themes/tokens";
import { AiMirrorFormatter, type AiMirrorEventPayload } from "./aiMirroring";
import {
  compileHighlightRules,
  DEFAULT_HIGHLIGHT_RULES,
  SemanticHighlightStream,
  type HighlightRule,
} from "./semanticHighlight";
import type { TerminalOutputPayload } from "./types";

const TERMINAL_OUTPUT_EVENT = "terminal-output";
const AI_MIRROR_EVENT = "ai-command-mirror";

interface XtermPaneProps {
  sessionId: string;
  active: boolean;
  theme: ThemeDefinition;
  fontSize?: number;
  highlightEnabled?: boolean;
  highlightRules?: ReadonlyArray<HighlightRule>;
  matchesMacroShortcut?: (event: KeyboardEvent) => boolean;
  onUserInput?: (data: string) => void;
}

export function XtermPane({
  sessionId,
  active,
  theme,
  fontSize = 13,
  highlightEnabled = true,
  highlightRules = DEFAULT_HIGHLIGHT_RULES,
  matchesMacroShortcut,
  onUserInput,
}: XtermPaneProps) {
  const containerRef = useRef<HTMLDivElement | null>(null);
  const terminalRef = useRef<Terminal | null>(null);
  const fitAddonRef = useRef<FitAddon | null>(null);
  const compiledRules = useMemo(
    () => compileHighlightRules(highlightRules),
    [highlightRules],
  );
  const highlightEnabledRef = useRef(highlightEnabled);
  highlightEnabledRef.current = highlightEnabled;
  const compiledRulesRef = useRef(compiledRules);
  compiledRulesRef.current = compiledRules;
  const onUserInputRef = useRef(onUserInput);
  onUserInputRef.current = onUserInput;
  const matchesMacroShortcutRef = useRef(matchesMacroShortcut);
  matchesMacroShortcutRef.current = matchesMacroShortcut;

  useEffect(() => {
    const container = containerRef.current;
    if (!container) {
      return;
    }

    const terminal = new Terminal({
      cursorBlink: true,
      fontSize,
      fontFamily:
        '"JetBrains Mono", "Fira Code", "Cascadia Code", monospace',
      theme: toXtermTheme(theme),
      scrollback: 10_000,
      allowProposedApi: false,
    });
    const fitAddon = new FitAddon();
    const webLinksAddon = new WebLinksAddon();

    terminal.loadAddon(fitAddon);
    terminal.loadAddon(webLinksAddon);
    terminal.open(container);
    terminalRef.current = terminal;
    fitAddonRef.current = fitAddon;

    // Wayland clipboard shortcuts (Ctrl+Shift+C / Ctrl+Shift+V), Shift+Enter newline, + macro shortcut guard
    terminal.attachCustomKeyEventHandler((event) => {
      if (isShiftEnterNewline(event)) {
        event.preventDefault();
        if (event.type === "keydown") {
          onUserInputRef.current?.(TERMINAL_SHIFT_ENTER_SEQUENCE);
          void safeInvoke<void>("session_write_input", {
            sessionId,
            data: TERMINAL_SHIFT_ENTER_SEQUENCE,
          });
        }
        return false;
      }
      if (event.type !== "keydown") {
        return true;
      }
      if (matchesMacroShortcutRef.current?.(event) || matchAppShortcut(event)) {
        return false;
      }
      if (!event.ctrlKey || !event.shiftKey) {
        return true;
      }
      const key = event.key.toLowerCase();
      if (key === "c") {
        const selection = terminal.getSelection();
        if (selection && navigator.clipboard?.writeText) {
          void navigator.clipboard.writeText(selection);
        }
        return false;
      }
      if (key === "v") {
        if (navigator.clipboard?.readText) {
          void navigator.clipboard.readText().then((text) => {
            if (text) {
              void safeInvoke<void>("session_write_input", {
                sessionId,
                data: text,
              });
            }
          });
        }
        return false;
      }
      return true;
    });

    const inputDisposable = terminal.onData((data) => {
      onUserInputRef.current?.(data);
      void safeInvoke<void>("session_write_input", { sessionId, data });
    });

    const syncSize = () => {
      try {
        fitAddon.fit();
        if (terminal.cols > 0 && terminal.rows > 0) {
          void safeInvoke<void>("session_resize", {
            sessionId,
            cols: terminal.cols,
            rows: terminal.rows,
          });
        }
      } catch {
        // Container may be hidden during tab switch
      }
    };

    syncSize();

    const resizeObserver =
      typeof ResizeObserver !== "undefined"
        ? new ResizeObserver(() => syncSize())
        : null;
    resizeObserver?.observe(container);

    // Direct stream listener -> semantic highlight -> terminal.write(...) (NEVER through React useState)
    const decoder = new TextDecoder("utf-8", { fatal: false });
    const highlighter = new SemanticHighlightStream();
    const mirrorFormatter = new AiMirrorFormatter();
    const deferredMirrorBlocks: string[] = [];
    let flushTimer: ReturnType<typeof setTimeout> | null = null;
    let disposed = false;
    let unlisten: (() => void) | undefined;
    let unlistenMirror: (() => void) | undefined;

    const flushDeferredMirror = () => {
      if (
        deferredMirrorBlocks.length > 0 &&
        terminal.buffer.active.type === "normal"
      ) {
        terminal.write(deferredMirrorBlocks.join(""));
        deferredMirrorBlocks.length = 0;
      }
    };

    void safeListen<TerminalOutputPayload>(TERMINAL_OUTPUT_EVENT, (payload) => {
      if (disposed || payload.sessionId !== sessionId) {
        return;
      }
      if (flushTimer !== null) {
        clearTimeout(flushTimer);
        flushTimer = null;
      }
      const chunk = decoder.decode(new Uint8Array(payload.bytes), {
        stream: true,
      });
      const processed = highlighter.process(
        chunk,
        compiledRulesRef.current,
        highlightEnabledRef.current,
      );
      if (processed) {
        terminal.write(processed);
      }
      flushDeferredMirror();
      if (highlighter.hasPendingLine()) {
        flushTimer = setTimeout(() => {
          flushTimer = null;
          if (disposed) return;
          const flushed = highlighter.flush(
            compiledRulesRef.current,
            highlightEnabledRef.current,
          );
          if (flushed) {
            terminal.write(flushed);
          }
          flushDeferredMirror();
        }, 16);
      }
    }).then((fn) => {
      if (disposed) {
        fn();
      } else {
        unlisten = fn;
      }
    });

    // AI Command Mirroring listener: writes formatted blocks directly to xterm.js,
    // deferring while an interactive alternate-screen TUI (vim/htop) is active.
    void safeListen<AiMirrorEventPayload>(AI_MIRROR_EVENT, (payload) => {
      if (disposed || payload.sessionId !== sessionId) {
        return;
      }
      const formatted = mirrorFormatter.format(payload);
      if (!formatted) {
        return;
      }
      if (terminal.buffer.active.type === "alternate") {
        deferredMirrorBlocks.push(formatted);
      } else {
        if (flushTimer !== null) {
          clearTimeout(flushTimer);
          flushTimer = null;
        }
        if (highlighter.hasPendingLine()) {
          const flushed = highlighter.flush(
            compiledRulesRef.current,
            highlightEnabledRef.current,
          );
          if (flushed) {
            terminal.write(flushed);
          }
        }
        flushDeferredMirror();
        terminal.write(formatted);
      }
    }).then((fn) => {
      if (disposed) {
        fn();
      } else {
        unlistenMirror = fn;
      }
    });

    return () => {
      disposed = true;
      if (flushTimer !== null) {
        clearTimeout(flushTimer);
        flushTimer = null;
      }
      unlisten?.();
      unlistenMirror?.();
      resizeObserver?.disconnect();
      inputDisposable.dispose();
      terminal.dispose();
      terminalRef.current = null;
      fitAddonRef.current = null;
    };
    // Theme updates are handled in the separate effect below so we never recreate the PTY UI
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [sessionId]);

  useEffect(() => {
    if (terminalRef.current) {
      terminalRef.current.options.theme = toXtermTheme(theme);
    }
  }, [theme]);

  useEffect(() => {
    if (terminalRef.current && fitAddonRef.current) {
      terminalRef.current.options.fontSize = fontSize;
      if (active) {
        try {
          fitAddonRef.current.fit();
          if (terminalRef.current.cols > 0 && terminalRef.current.rows > 0) {
            void safeInvoke<void>("session_resize", {
              sessionId,
              cols: terminalRef.current.cols,
              rows: terminalRef.current.rows,
            });
          }
        } catch {
          // Ignore fit errors in headless test environments
        }
      }
    }
  }, [fontSize, active, sessionId]);

  useEffect(() => {
    if (active && fitAddonRef.current && terminalRef.current) {
      try {
        fitAddonRef.current.fit();
        terminalRef.current.focus();
        void safeInvoke<void>("session_resize", {
          sessionId,
          cols: terminalRef.current.cols,
          rows: terminalRef.current.rows,
        });
      } catch {
        // Ignore fit errors in headless test environments
      }
    }
  }, [active, sessionId]);

  return (
    <div
      ref={containerRef}
      data-testid={`xterm-pane-${sessionId}`}
      className={active ? "h-full w-full p-1" : "hidden"}
      style={{ backgroundColor: "var(--wc-bg)" }}
    />
  );
}
