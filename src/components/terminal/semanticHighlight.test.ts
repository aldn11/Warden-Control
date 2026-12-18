import { describe, expect, it } from "vitest";
import {
  compileHighlightRules,
  DEFAULT_HIGHLIGHT_RULES,
  SemanticHighlightStream,
  validateRegexPattern,
} from "./semanticHighlight";

describe("WC-009 SemanticHighlightStream", () => {
  const compiled = compileHighlightRules(DEFAULT_HIGHLIGHT_RULES);

  it("highlights ERROR, WARN, INFO, OK, flags, IPs, and file paths using ANSI theme colors", () => {
    const stream = new SemanticHighlightStream();
    const input =
      "INFO started service --config /etc/nginx/nginx.conf on 192.168.1.10:8080 OK\nWARN retrying\nERROR failed";

    const output =
      stream.process(input, compiled, true) + stream.flush(compiled, true);

    expect(output).toContain("\x1b[1;36mINFO\x1b[0m");
    expect(output).toContain("\x1b[35m--config\x1b[0m");
    expect(output).toContain("\x1b[94m/etc/nginx/nginx.conf\x1b[0m");
    expect(output).toContain("\x1b[96m192.168.1.10:8080\x1b[0m");
    expect(output).toContain("\x1b[1;32mOK\x1b[0m");
    expect(output).toContain("\x1b[1;33mWARN\x1b[0m");
    expect(output).toContain("\x1b[1;31mERROR\x1b[0m");
  });

  it("toggles highlighting off immediately without modifying stream content", () => {
    const stream = new SemanticHighlightStream();
    const raw = "ERROR connection refused --retry 10.0.0.1";

    expect(stream.process(raw, compiled, false)).toBe(raw);
    expect(
      stream.process(raw, compiled, true) + stream.flush(compiled, true),
    ).toContain("\x1b[1;31mERROR\x1b[0m");
  });

  it("suspends highlighting inside alternate screen TUIs (vim/htop) and preserves existing ANSI codes", () => {
    const stream = new SemanticHighlightStream();

    // Enter alternate screen
    const insideTui = stream.process(
      "\x1b[?1049hERROR inside vim buffer",
      compiled,
      true,
    );
    expect(insideTui).toBe("\x1b[?1049hERROR inside vim buffer");

    // Exit alternate screen -> highlighting resumes
    const afterTui =
      stream.process("\x1b[?1049lERROR back in shell\n", compiled, true) +
      stream.flush(compiled, true);
    expect(afterTui).toContain("\x1b[1;31mERROR\x1b[0m");

    // Already-colored output is not double-wrapped
    const preColored = "\x1b[32mERROR already green\x1b[0m";
    expect(stream.process(preColored, compiled, true)).toBe(preColored);
  });

  it("buffers split ANSI sequences and line tails across TCP chunk boundaries", () => {
    const stream = new SemanticHighlightStream();

    // Alt-screen enter split across chunks must still suspend highlighting
    const enter1 = stream.process("\x1b[?104", compiled, true);
    const enter2 = stream.process("9hERROR in vim", compiled, true);
    expect(enter1 + enter2).toBe("\x1b[?1049hERROR in vim");

    // Alt-screen exit split across chunks must resume highlighting
    const exit1 = stream.process("\x1b[?104", compiled, true);
    const exit2 = stream.process("9lERR", compiled, true);
    const exit3 = stream.process("OR recovered\n", compiled, true);
    expect(exit1 + exit2 + exit3).toBe(
      "\x1b[?1049l\x1b[1;31mERROR\x1b[0m recovered\n",
    );

    // Split SGR open/reset must preserve hasActiveSgr without double-wrapping
    const sgr1 = stream.process("\x1b[3", compiled, true);
    const sgr2 = stream.process("2mERROR green\x1b[0", compiled, true);
    const sgr3 = stream.process("m", compiled, true);
    expect(sgr1 + sgr2 + sgr3).toBe("\x1b[32mERROR green\x1b[0m");

    // Interactive prompt without newline flushes cleanly on idle timer
    expect(stream.process("user@host:~$ ", compiled, true)).toBe("");
    expect(stream.hasPendingLine()).toBe(true);
    expect(stream.flush(compiled, true)).toBe("user@host:~$ ");
    expect(stream.hasPendingLine()).toBe(false);
  });

  it("validates custom regex patterns safely", () => {
    expect(validateRegexPattern("\\b5\\d{2}\\b", "g")).toBeNull();
    expect(validateRegexPattern("", "g")).not.toBeNull();
    expect(validateRegexPattern("[unclosed", "g")).not.toBeNull();
  });
});
