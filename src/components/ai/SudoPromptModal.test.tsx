import { render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it, vi } from "vitest";
import { SudoPromptModal } from "./SudoPromptModal";
import type { SudoPromptRequest } from "./useSudoPrompts";

const SAMPLE_SUDO: SudoPromptRequest = {
  requestId: "sudo-req-1",
  sessionId: "sess-1",
  sessionShortId: "deadbeef",
  sessionLabel: "Prod Web",
  host: "10.0.0.10",
  port: 22,
  command: "sudo systemctl restart nginx",
};

describe("WC-016 SudoPromptModal", () => {
  it("auto-focuses password input, submits on Enter, and clears input", async () => {
    const user = userEvent.setup();
    const onSubmit = vi.fn();

    render(
      <SudoPromptModal
        requests={[SAMPLE_SUDO]}
        onSubmit={onSubmit}
        onCancel={vi.fn()}
      />,
    );

    const input = screen.getByPlaceholderText("Password...");
    expect(input).toHaveFocus();
    expect(screen.getByTestId("sudo-command-preview")).toHaveTextContent(
      "$ sudo systemctl restart nginx",
    );

    await user.type(input, "my-secret-pw{Enter}");
    expect(onSubmit).toHaveBeenCalledWith("sudo-req-1", "my-secret-pw");
    expect((input as HTMLInputElement).value).toBe("");
  });

  it("cancels on Escape key without submitting", async () => {
    const user = userEvent.setup();
    const onSubmit = vi.fn();
    const onCancel = vi.fn();

    render(
      <SudoPromptModal
        requests={[SAMPLE_SUDO]}
        onSubmit={onSubmit}
        onCancel={onCancel}
      />,
    );

    await user.keyboard("{Escape}");
    expect(onCancel).toHaveBeenCalledWith("sudo-req-1");
    expect(onSubmit).not.toHaveBeenCalled();
  });
});
