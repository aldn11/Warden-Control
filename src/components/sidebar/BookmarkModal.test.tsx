import { render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it, vi } from "vitest";
import { BookmarkModal } from "./BookmarkModal";
import { DEFAULT_PROTOCOL_CATALOG } from "./types";

describe("WC-005 BookmarkModal", () => {
  it("updates default port when switching protocols and allows manual port edit", async () => {
    const user = userEvent.setup();
    const onSave = vi.fn().mockResolvedValue(undefined);

    render(
      <BookmarkModal
        open={true}
        editingBookmark={null}
        protocols={DEFAULT_PROTOCOL_CATALOG}
        credentials={[]}
        onSave={onSave}
        onClose={vi.fn()}
      />,
    );

    // Default SSH port is 22
    expect(screen.getByLabelText("Port")).toHaveValue(22);

    // Switching to RDP updates default port to 3389 and disables save (V2+)
    await user.click(screen.getByRole("button", { name: /RDP/i }));
    expect(screen.getByLabelText("Port")).toHaveValue(3389);
    expect(
      screen.getByRole("button", { name: "Create Bookmark" }),
    ).toBeDisabled();

    // Switching back to SSH sets 22, and user can edit to 8022 (e.g. Termux)
    await user.click(screen.getByRole("button", { name: /^SSH$/i }));
    expect(screen.getByLabelText("Port")).toHaveValue(22);

    await user.type(screen.getByLabelText("Bookmark Name"), "Termux");
    await user.type(screen.getByLabelText("Host / IP"), "192.168.1.50");
    await user.clear(screen.getByLabelText("Port"));
    await user.type(screen.getByLabelText("Port"), "8022");
    await user.click(screen.getByRole("button", { name: "Create Bookmark" }));

    expect(onSave).toHaveBeenCalledWith(
      {
        name: "Termux",
        folder: undefined,
        protocol: "ssh",
        host: "192.168.1.50",
        port: 8022,
        credentialId: undefined,
      },
      null,
    );
  });

  it("supports creating an inline SSH key credential directly inside the New Session modal", async () => {
    const user = userEvent.setup();
    const onSave = vi.fn().mockResolvedValue(undefined);
    const onCreateCredential = vi.fn().mockResolvedValue({
      id: "cred-inline-1",
      label: "Prod Web",
      username: "deploy",
      authKind: "local_key_path",
      keyPath: "~/.ssh/id_ed25519",
      hasSecret: false,
      hasPassphrase: false,
      createdAt: "2026-01-01T00:00:00Z",
      updatedAt: "2026-01-01T00:00:00Z",
    });

    render(
      <BookmarkModal
        open={true}
        editingBookmark={null}
        protocols={DEFAULT_PROTOCOL_CATALOG}
        credentials={[]}
        onCreateCredential={onCreateCredential}
        onSave={onSave}
        onClose={vi.fn()}
      />,
    );

    await user.type(screen.getByLabelText("Bookmark Name"), "Prod Web");
    await user.type(screen.getByLabelText("Host / IP"), "10.0.0.42");
    await user.click(
      screen.getByRole("button", { name: /\+ New SSH Key \/ Credential/i }),
    );
    await user.type(screen.getByLabelText("Username"), "deploy");
    await user.click(screen.getByRole("button", { name: "Create Bookmark" }));

    expect(onCreateCredential).toHaveBeenCalledWith({
      label: "Prod Web",
      username: "deploy",
      authKind: "local_key_path",
      password: undefined,
      keyPath: "~/.ssh/id_ed25519",
      privateKeyPem: undefined,
      passphrase: undefined,
    });
    expect(onSave).toHaveBeenCalledWith(
      {
        name: "Prod Web",
        folder: undefined,
        protocol: "ssh",
        host: "10.0.0.42",
        port: 22,
        credentialId: "cred-inline-1",
      },
      null,
    );
  });
});
