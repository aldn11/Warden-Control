import { render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it, vi } from "vitest";
import { AuditLogModal } from "./AuditLogModal";
import type { AuditLogEntry } from "./auditTypes";

const SAMPLE_ENTRIES: AuditLogEntry[] = [
  {
    id: "aud-1",
    timestamp: "2026-12-18T22:00:00Z",
    sessionId: "sess-prod",
    sessionShortId: "prod1",
    sessionLabel: "prod-api",
    host: "10.0.0.10",
    port: 22,
    command: "df -h && free -m",
    executedCommand: "df -h && free -m",
    cwd: "/var/log",
    classification: "SAFE_READ",
    decision: "AUTO_ALLOWED",
    exitCode: 0,
    detail: null,
  },
  {
    id: "aud-2",
    timestamp: "2026-12-18T22:01:00Z",
    sessionId: "sess-prod",
    sessionShortId: "prod1",
    sessionLabel: "prod-api",
    host: "10.0.0.10",
    port: 22,
    command: "sudo systemctl restart nginx",
    executedCommand: "sudo systemctl reload nginx",
    cwd: null,
    classification: "REQUIRES_APPROVAL",
    decision: "EDITED_AND_APPROVED",
    exitCode: 0,
    detail: null,
  },
  {
    id: "aud-3",
    timestamp: "2026-12-18T22:02:00Z",
    sessionId: "sess-stg",
    sessionShortId: "stg2",
    sessionLabel: "staging-db",
    host: "10.0.0.20",
    port: 2222,
    command: "rm -rf /tmp/cache",
    executedCommand: null,
    cwd: null,
    classification: "REQUIRES_APPROVAL",
    decision: "DENIED",
    exitCode: null,
    detail: "Command denied by user: Too risky",
  },
];

describe("WC-017 AuditLogModal", () => {
  it("renders audit entries including edited commands and filters by search, session, decision, and AST class", async () => {
    const user = userEvent.setup();
    render(
      <AuditLogModal
        open={true}
        entries={SAMPLE_ENTRIES}
        loading={false}
        error={null}
        activeSessionId="sess-prod"
        onRefresh={vi.fn()}
        onClear={vi.fn()}
        onClose={vi.fn()}
      />,
    );

    expect(screen.getByTestId("audit-entry-aud-1")).toBeInTheDocument();
    expect(screen.getByTestId("audit-entry-aud-2")).toBeInTheDocument();
    expect(screen.getByTestId("audit-entry-aud-3")).toBeInTheDocument();
    expect(
      screen.getByText(/edited → \$ sudo systemctl reload nginx/i),
    ).toBeInTheDocument();

    // Filter by decision
    await user.selectOptions(
      screen.getByLabelText("Filter by decision"),
      "DENIED",
    );
    expect(screen.queryByTestId("audit-entry-aud-1")).not.toBeInTheDocument();
    expect(screen.getByTestId("audit-entry-aud-3")).toBeInTheDocument();

    // Reset decision, filter by server host
    await user.selectOptions(
      screen.getByLabelText("Filter by decision"),
      "ALL",
    );
    await user.selectOptions(
      screen.getByLabelText("Filter by server or session"),
      "host:10.0.0.10",
    );
    expect(screen.getByTestId("audit-entry-aud-1")).toBeInTheDocument();
    expect(screen.getByTestId("audit-entry-aud-2")).toBeInTheDocument();
    expect(screen.queryByTestId("audit-entry-aud-3")).not.toBeInTheDocument();

    // Filter by AST classification
    await user.selectOptions(
      screen.getByLabelText("Filter by AST classification"),
      "SAFE_READ",
    );
    expect(screen.getByTestId("audit-entry-aud-1")).toBeInTheDocument();
    expect(screen.queryByTestId("audit-entry-aud-2")).not.toBeInTheDocument();

    // Reset class and search by edited command text
    await user.selectOptions(
      screen.getByLabelText("Filter by AST classification"),
      "ALL",
    );
    await user.type(screen.getByLabelText("Search audit log"), "reload nginx");
    expect(screen.queryByTestId("audit-entry-aud-1")).not.toBeInTheDocument();
    expect(screen.getByTestId("audit-entry-aud-2")).toBeInTheDocument();
  });

  it("requires confirmation before clearing and closes on Escape", async () => {
    const user = userEvent.setup();
    const onClear = vi.fn();
    const onClose = vi.fn();

    render(
      <AuditLogModal
        open={true}
        entries={SAMPLE_ENTRIES}
        loading={false}
        error={null}
        onRefresh={vi.fn()}
        onClear={onClear}
        onClose={onClose}
      />,
    );

    await user.click(screen.getByRole("button", { name: "Clear audit log" }));
    expect(onClear).not.toHaveBeenCalled();

    await user.click(screen.getByRole("button", { name: "Confirm Clear" }));
    expect(onClear).toHaveBeenCalledWith(undefined);

    await user.keyboard("{Escape}");
    expect(onClose).toHaveBeenCalledTimes(1);
  });

  it("clears only the filtered host or session scope and keeps serverOptions when filtered", async () => {
    const user = userEvent.setup();
    const onClear = vi.fn();

    const { rerender } = render(
      <AuditLogModal
        open={true}
        entries={SAMPLE_ENTRIES}
        loading={false}
        error={null}
        activeSessionId="sess-prod"
        onRefresh={vi.fn()}
        onClear={onClear}
        onClose={vi.fn()}
      />,
    );

    const targetSelect = screen.getByLabelText("Filter by server or session");
    await user.selectOptions(targetSelect, "host:10.0.0.10");

    // Simulate backend returning only filtered entries for 10.0.0.10
    rerender(
      <AuditLogModal
        open={true}
        entries={SAMPLE_ENTRIES.filter((e) => e.host === "10.0.0.10")}
        loading={false}
        error={null}
        activeSessionId="sess-prod"
        onRefresh={vi.fn()}
        onClear={onClear}
        onClose={vi.fn()}
      />,
    );

    // Other server (10.0.0.20) must remain selectable in the dropdown
    expect(
      screen.getByRole("option", { name: /staging-db \(10\.0\.0\.20\)/i }),
    ).toBeInTheDocument();

    // Clear while filtered by host must pass { host: "10.0.0.10" }, NOT undefined
    await user.click(screen.getByRole("button", { name: "Clear audit log" }));
    await user.click(screen.getByRole("button", { name: "Confirm Clear" }));
    expect(onClear).toHaveBeenCalledWith({ host: "10.0.0.10" });

    // Clear while filtered by session must pass { sessionId: "sess-prod" }
    await user.selectOptions(targetSelect, "session:sess-prod");
    await user.click(screen.getByRole("button", { name: "Clear audit log" }));
    await user.click(screen.getByRole("button", { name: "Confirm Clear" }));
    expect(onClear).toHaveBeenCalledWith({ sessionId: "sess-prod" });
  });
});
