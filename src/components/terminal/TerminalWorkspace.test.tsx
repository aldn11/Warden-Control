import { render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it, vi } from "vitest";
import { TOKYO_NIGHT_THEME } from "../../themes/builtins";
import { TerminalWorkspace } from "./TerminalWorkspace";
import type { SessionTab } from "./types";

vi.mock("./XtermPane", () => ({
  XtermPane: ({ sessionId, active }: { sessionId: string; active: boolean }) => (
    <div data-testid={`mock-xterm-${sessionId}`} data-active={String(active)} />
  ),
}));

describe("WC-006 TerminalWorkspace", () => {
  it("renders tabs, shows disconnect banner with reconnect button, and closes tabs", async () => {
    const user = userEvent.setup();
    const onSelect = vi.fn();
    const onClose = vi.fn();
    const onReconnect = vi.fn();
    const onNewShell = vi.fn();

    const tabs: SessionTab[] = [
      {
        id: "s-1",
        shortId: "a1b2c3d4",
        bookmarkId: "bm-1",
        label: "Prod Server",
        protocol: "ssh",
        host: "10.0.0.10",
        port: 22,
        status: "disconnected",
        aiPolicy: "OFF",
        disconnectReason: "Conexão encerrada pelo host remoto",
      },
      {
        id: "s-2",
        shortId: "e5f60708",
        bookmarkId: null,
        label: "Shell Local",
        protocol: "shell",
        host: "localhost",
        port: 0,
        status: "connected",
        aiPolicy: "OFF",
      },
    ];

    render(
      <TerminalWorkspace
        tabs={tabs}
        activeTabId="s-1"
        activeTheme={TOKYO_NIGHT_THEME}
        connectionError={null}
        onSelectTab={onSelect}
        onCloseTab={onClose}
        onReconnectTab={onReconnect}
        onNewLocalShell={onNewShell}
        onDismissError={vi.fn()}
      />,
    );

    expect(screen.getByRole("status")).toHaveTextContent(
      "Desconectado: Conexão encerrada pelo host remoto",
    );

    await user.click(screen.getByRole("button", { name: "Reconectar" }));
    expect(onReconnect).toHaveBeenCalledWith(tabs[0]);

    await user.click(screen.getByRole("button", { name: "Fechar aba Shell Local" }));
    expect(onClose).toHaveBeenCalledWith("s-2");
  });

  it("renders a dedicated standalone SFTP view instead of a dead XtermPane for sftp tabs", async () => {
    const user = userEvent.setup();
    const onOpenSftpPanel = vi.fn();
    const sftpTab: SessionTab = {
      id: "s-sftp",
      shortId: "11223344",
      bookmarkId: "bm-sftp",
      label: "Prod Files",
      protocol: "sftp",
      host: "files.internal",
      port: 22,
      status: "connected",
      aiPolicy: "OFF",
    };

    render(
      <TerminalWorkspace
        tabs={[sftpTab]}
        activeTabId="s-sftp"
        activeTheme={TOKYO_NIGHT_THEME}
        connectionError={null}
        onOpenSftpPanel={onOpenSftpPanel}
        onSelectTab={vi.fn()}
        onCloseTab={vi.fn()}
        onReconnectTab={vi.fn()}
        onNewLocalShell={vi.fn()}
        onDismissError={vi.fn()}
      />,
    );

    expect(screen.queryByTestId("mock-xterm-s-sftp")).not.toBeInTheDocument();
    expect(screen.getByTestId("sftp-session-view-s-sftp")).toBeInTheDocument();
    expect(screen.getByText(/SFTP Session — Prod Files/)).toBeInTheDocument();

    await user.click(screen.getByRole("button", { name: /Open SFTP Panel/i }));
    expect(onOpenSftpPanel).toHaveBeenCalledTimes(1);
  });
});
