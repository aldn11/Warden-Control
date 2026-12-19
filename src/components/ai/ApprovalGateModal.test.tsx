import { render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it, vi } from "vitest";
import { ApprovalGateModal } from "./ApprovalGateModal";
import type { ApprovalRequest } from "./useApprovals";

const SAMPLE_REQUEST: ApprovalRequest = {
  requestId: "req-1",
  sessionId: "sess-1",
  sessionShortId: "deadbeef",
  sessionLabel: "Prod Web",
  host: "10.0.0.10",
  port: 22,
  command: "systemctl restart nginx",
  cwd: "/etc/nginx",
  reasons: ["'systemctl restart' is not a read-only subcommand"],
  requiresSudo: false,
};

describe("WC-015 ApprovalGateModal", () => {
  it("renders target server and command and handles Approve", async () => {
    const user = userEvent.setup();
    const onApprove = vi.fn();

    render(
      <ApprovalGateModal
        requests={[SAMPLE_REQUEST]}
        onApprove={onApprove}
        onEditAndApprove={vi.fn()}
        onDeny={vi.fn()}
      />,
    );

    expect(screen.getByText("Prod Web")).toBeInTheDocument();
    expect(screen.getByText("#deadbeef")).toBeInTheDocument();
    expect(screen.getByTestId("approval-command-preview")).toHaveTextContent(
      "$ systemctl restart nginx",
    );

    await user.click(screen.getByRole("button", { name: /^Approve$/i }));
    expect(onApprove).toHaveBeenCalledWith("req-1");
  });

  it("supports Edit & Approve with user-modified command", async () => {
    const user = userEvent.setup();
    const onEditAndApprove = vi.fn();

    render(
      <ApprovalGateModal
        requests={[SAMPLE_REQUEST]}
        onApprove={vi.fn()}
        onEditAndApprove={onEditAndApprove}
        onDeny={vi.fn()}
      />,
    );

    await user.click(screen.getByRole("button", { name: /Edit & Approve/i }));
    const textarea = screen.getByLabelText("Edited command");
    await user.clear(textarea);
    await user.type(textarea, "systemctl reload nginx");
    await user.click(
      screen.getByRole("button", { name: /Run Edited Command/i }),
    );

    expect(onEditAndApprove).toHaveBeenCalledWith(
      "req-1",
      "systemctl reload nginx",
    );
  });

  it("denies on Deny click and Escape key", async () => {
    const user = userEvent.setup();
    const onDeny = vi.fn();

    render(
      <ApprovalGateModal
        requests={[SAMPLE_REQUEST]}
        onApprove={vi.fn()}
        onEditAndApprove={vi.fn()}
        onDeny={onDeny}
      />,
    );

    await user.keyboard("{Escape}");
    expect(onDeny).toHaveBeenCalledWith("req-1");
  });
});
