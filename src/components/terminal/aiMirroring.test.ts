import { describe, expect, it } from "vitest";
import { AiMirrorFormatter } from "./aiMirroring";

describe("WC-014 AiMirrorFormatter", () => {
  it("formats a complete AI command execution block with stdout, stderr, and exit code", () => {
    const formatter = new AiMirrorFormatter();
    const parts = [
      formatter.format({
        executionId: "ex-1",
        sessionId: "sess-1",
        phase: "start",
        command: "df -h && free -m",
        cwd: "/var/log",
      }),
      formatter.format({
        executionId: "ex-1",
        sessionId: "sess-1",
        phase: "stdout",
        chunk: "Filesystem 100G\nMem 16G\n",
      }),
      formatter.format({
        executionId: "ex-1",
        sessionId: "sess-1",
        phase: "stderr",
        chunk: "warn: minor\n",
      }),
      formatter.format({
        executionId: "ex-1",
        sessionId: "sess-1",
        phase: "end",
        exitCode: 0,
      }),
    ].join("");

    expect(parts).toContain("[AI] $ df -h && free -m");
    expect(parts).toContain("(/var/log)");
    expect(parts).toContain("Filesystem 100G");
    expect(parts).toContain("Mem 16G");
    expect(parts).toContain("warn: minor");
    expect(parts).toContain("[AI] exit 0");
  });

  it("produces identical output when fed 1 character at a time across CRLF and LF boundaries", () => {
    const sampleStdout = "line one\r\nline two\npartial";
    const sampleStderr = "err one\r\nerr two";

    const bulk = new AiMirrorFormatter();
    const expected = [
      bulk.format({
        executionId: "ex-2",
        sessionId: "s-1",
        phase: "start",
        command: "uname -a",
      }),
      bulk.format({
        executionId: "ex-2",
        sessionId: "s-1",
        phase: "stdout",
        chunk: sampleStdout,
      }),
      bulk.format({
        executionId: "ex-2",
        sessionId: "s-1",
        phase: "stderr",
        chunk: sampleStderr,
      }),
      bulk.format({
        executionId: "ex-2",
        sessionId: "s-1",
        phase: "end",
        exitCode: 1,
      }),
    ].join("");

    const chunked = new AiMirrorFormatter();
    let actual = chunked.format({
      executionId: "ex-2",
      sessionId: "s-1",
      phase: "start",
      command: "uname -a",
    });
    for (const ch of sampleStdout) {
      actual += chunked.format({
        executionId: "ex-2",
        sessionId: "s-1",
        phase: "stdout",
        chunk: ch,
      });
    }
    for (const ch of sampleStderr) {
      actual += chunked.format({
        executionId: "ex-2",
        sessionId: "s-1",
        phase: "stderr",
        chunk: ch,
      });
    }
    actual += chunked.format({
      executionId: "ex-2",
      sessionId: "s-1",
      phase: "end",
      exitCode: 1,
    });

    expect(actual).toBe(expected);
    expect(actual).toContain("[AI] exit 1");
  });
});
