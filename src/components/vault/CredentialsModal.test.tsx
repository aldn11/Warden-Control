import { render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it, vi } from "vitest";
import { CredentialsModal } from "./CredentialsModal";

describe("WC-004 CredentialsModal", () => {
  it("creates an imported private key credential with optional passphrase", async () => {
    const user = userEvent.setup();
    const onCreate = vi.fn().mockResolvedValue({});
    const onUpdate = vi.fn().mockResolvedValue({});
    const onDelete = vi.fn().mockResolvedValue(undefined);

    render(
      <CredentialsModal
        open={true}
        credentials={[]}
        onCreate={onCreate}
        onUpdate={onUpdate}
        onDelete={onDelete}
        onClose={vi.fn()}
      />,
    );

    await user.type(screen.getByLabelText("Apelido"), "Infra Key");
    await user.type(screen.getByLabelText("Usuário"), "admin");
    await user.selectOptions(
      screen.getByLabelText("Autenticação"),
      "imported_key",
    );
    await user.type(
      screen.getByLabelText(/Chave Privada PEM/i),
      "-----BEGIN OPENSSH PRIVATE KEY-----",
    );
    await user.type(screen.getByLabelText(/Passphrase/i), "pass123");
    await user.click(
      screen.getByRole("button", { name: "Adicionar Credencial" }),
    );

    expect(onCreate).toHaveBeenCalledWith({
      label: "Infra Key",
      username: "admin",
      authKind: "imported_key",
      password: undefined,
      keyPath: undefined,
      privateKeyPem: "-----BEGIN OPENSSH PRIVATE KEY-----",
      passphrase: "pass123",
    });
  });

  it("allows removing an existing passphrase when editing a key credential", async () => {
    const user = userEvent.setup();
    const onUpdate = vi.fn().mockResolvedValue({});

    render(
      <CredentialsModal
        open={true}
        credentials={[
          {
            id: "cred-1",
            label: "Prod Key",
            username: "deploy",
            authKind: "imported_key",
            keyPath: null,
            hasSecret: true,
            hasPassphrase: true,
            createdAt: "2026-01-01T00:00:00Z",
            updatedAt: "2026-01-01T00:00:00Z",
          },
        ]}
        onCreate={vi.fn()}
        onUpdate={onUpdate}
        onDelete={vi.fn()}
        onClose={vi.fn()}
      />,
    );

    await user.click(screen.getByRole("button", { name: "Editar Prod Key" }));
    await user.click(screen.getByLabelText("Remover passphrase salva"));
    await user.click(
      screen.getByRole("button", { name: "Salvar Alterações" }),
    );

    expect(onUpdate).toHaveBeenCalledWith("cred-1", {
      label: "Prod Key",
      username: "deploy",
      authKind: "imported_key",
      password: undefined,
      keyPath: undefined,
      privateKeyPem: undefined,
      passphrase: "",
    });
  });

  it("blocks switching from password to imported_key without entering a new PEM", async () => {
    const user = userEvent.setup();
    const onUpdate = vi.fn().mockResolvedValue({});

    render(
      <CredentialsModal
        open={true}
        credentials={[
          {
            id: "cred-2",
            label: "Root Pass",
            username: "root",
            authKind: "password",
            keyPath: null,
            hasSecret: true,
            hasPassphrase: false,
            createdAt: "2026-01-01T00:00:00Z",
            updatedAt: "2026-01-01T00:00:00Z",
          },
        ]}
        onCreate={vi.fn()}
        onUpdate={onUpdate}
        onDelete={vi.fn()}
        onClose={vi.fn()}
      />,
    );

    await user.click(screen.getByRole("button", { name: "Editar Root Pass" }));
    await user.selectOptions(
      screen.getByLabelText("Autenticação"),
      "imported_key",
    );
    await user.click(
      screen.getByRole("button", { name: "Salvar Alterações" }),
    );

    expect(onUpdate).not.toHaveBeenCalled();
    expect(screen.getByRole("alert")).toHaveTextContent(/chave privada/i);
  });
});
