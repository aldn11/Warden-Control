import { render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it, vi } from "vitest";
import { McpStatusBadge } from "./McpStatusBadge";

describe("McpStatusBadge", () => {
  it("opens popover with focus management, closes on Escape, and restores focus to trigger", async () => {
    const user = userEvent.setup();
    const onRunContextCommand = vi.fn();

    render(
      <McpStatusBadge
        status={{ running: true, endpoint: "http://127.0.0.1:4242/mcp" }}
        onRunContextCommand={onRunContextCommand}
      />,
    );

    const trigger = screen.getByTestId("mcp-status-badge");
    await user.click(trigger);

    expect(
      screen.getByRole("dialog", { name: "Warden AI Helper" }),
    ).toBeInTheDocument();
    expect(
      screen.getByRole("button", { name: /Run warden-ai context/i }),
    ).toHaveFocus();

    await user.keyboard("{Escape}");
    expect(
      screen.queryByRole("dialog", { name: "Warden AI Helper" }),
    ).not.toBeInTheDocument();
    expect(trigger).toHaveFocus();
  });

  it("exposes Install /warden Skill button in the helper popover", async () => {
    const user = userEvent.setup();
    render(
      <McpStatusBadge
        status={{ running: true, endpoint: "http://127.0.0.1:4242/mcp" }}
      />,
    );

    await user.click(screen.getByTestId("mcp-status-badge"));
    const installBtn = screen.getByRole("button", {
      name: /Install \/warden Skill/i,
    });
    await user.click(installBtn);

    expect(
      await screen.findByRole("button", { name: /\/warden Installed!/i }),
    ).toBeInTheDocument();
  });
});
