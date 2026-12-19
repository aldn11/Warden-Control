import { render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it, vi } from "vitest";
import { TOKYO_NIGHT_THEME } from "../../themes/builtins";
import { TerminalWorkspace } from "../terminal/TerminalWorkspace";
import type { SessionTab } from "../terminal/types";

vi.mock("../terminal/XtermPane", () => ({
  XtermPane: ({ sessionId, active }: { sessionId: string; active: boolean }) => (
    <div data-testid={`mock-xterm-${sessionId}`} data-active={String(active)} />
  ),
}));

describe("WC-011 AI Access Policy Control", () => {
  it("shows short ID and OFF default for SSH tabs and emits policy changes", async () => {
    const user = userEvent.setup();
    const onChangeAiPolicy = vi.fn();

    const tabs: SessionTab[] = [
      {
        id: "ssh-full-uuid-1",
        shortId: "deadbeef",
        bookmarkId: "bm-1",
        label: "Prod API",
        protocol: "ssh",
        host: "10.0.0.10",
        port: 22,
        status: "connected",
        aiPolicy: "OFF",
      },
      {
        id: "shell-full-uuid-2",
        shortId: "cafebabe",
        bookmarkId: null,
        label: "Local Shell",
        protocol: "shell",
        host: "localhost",
        port: 0,
        status: "connected",
        aiPolicy: "OFF",
      },
    ];

    const { rerender } = render(
      <TerminalWorkspace
        tabs={tabs}
        activeTabId="ssh-full-uuid-1"
        activeTheme={TOKYO_NIGHT_THEME}
        connectionError={null}
        onSelectTab={vi.fn()}
        onCloseTab={vi.fn()}
        onReconnectTab={vi.fn()}
        onChangeAiPolicy={onChangeAiPolicy}
        onNewLocalShell={vi.fn()}
        onDismissError={vi.fn()}
      />,
    );

    expect(screen.getByText("#deadbeef")).toBeInTheDocument();
    const select = screen.getByLabelText("AI Access Policy") as HTMLSelectElement;
    expect(select.value).toBe("OFF");

    await user.selectOptions(select, "READ_ONLY");
    expect(onChangeAiPolicy).toHaveBeenCalledWith("ssh-full-uuid-1", "READ_ONLY");

    await user.selectOptions(select, "READ_WRITE_GATED");
    expect(onChangeAiPolicy).toHaveBeenCalledWith(
      "ssh-full-uuid-1",
      "READ_WRITE_GATED",
    );

    // Switching to Local Shell hides the SSH AI policy selector and shows MCP Ready badge
    rerender(
      <TerminalWorkspace
        tabs={tabs}
        activeTabId="shell-full-uuid-2"
        activeTheme={TOKYO_NIGHT_THEME}
        connectionError={null}
        mcpStatus={{ running: true, endpoint: "http://127.0.0.1:41234/mcp" }}
        onSelectTab={vi.fn()}
        onCloseTab={vi.fn()}
        onReconnectTab={vi.fn()}
        onChangeAiPolicy={onChangeAiPolicy}
        onNewLocalShell={vi.fn()}
        onDismissError={vi.fn()}
      />,
    );

    expect(screen.queryByLabelText("AI Access Policy")).not.toBeInTheDocument();
    expect(screen.getByTestId("mcp-status-badge")).toHaveTextContent(
      "MCP Ready",
    );
  });
});
