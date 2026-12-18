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
    expect(screen.getByLabelText("Porta")).toHaveValue(22);

    // Switching to RDP updates default port to 3389 and disables save (V2+)
    await user.click(screen.getByRole("button", { name: /RDP/i }));
    expect(screen.getByLabelText("Porta")).toHaveValue(3389);
    expect(
      screen.getByRole("button", { name: "Criar Bookmark" }),
    ).toBeDisabled();

    // Switching back to SSH sets 22, and user can edit to 8022 (e.g. Termux)
    await user.click(screen.getByRole("button", { name: /^SSH$/i }));
    expect(screen.getByLabelText("Porta")).toHaveValue(22);

    await user.type(screen.getByLabelText("Nome do Bookmark"), "Termux");
    await user.type(screen.getByLabelText("Host / IP"), "192.168.1.50");
    await user.clear(screen.getByLabelText("Porta"));
    await user.type(screen.getByLabelText("Porta"), "8022");
    await user.click(screen.getByRole("button", { name: "Criar Bookmark" }));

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
});
