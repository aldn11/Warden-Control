import { render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it, vi } from "vitest";
import { VaultUnlockModal } from "./VaultUnlockModal";

describe("WC-003 VaultUnlockModal", () => {
  it("validates matching passwords when creating a new vault", async () => {
    const user = userEvent.setup();
    const onCreate = vi.fn().mockResolvedValue(true);
    const onUnlock = vi.fn().mockResolvedValue(true);

    render(
      <VaultUnlockModal
        initialized={false}
        error={null}
        onCreateVault={onCreate}
        onUnlockVault={onUnlock}
        onImportBackup={vi.fn().mockResolvedValue(true)}
      />,
    );

    await user.type(screen.getByLabelText("Senha Mestra"), "secret123");
    await user.type(screen.getByLabelText("Confirmar Senha Mestra"), "different");
    await user.click(screen.getByRole("button", { name: "Criar Cofre" }));

    expect(screen.getByRole("alert")).toHaveTextContent(
      "As senhas informadas não coincidem",
    );
    expect(onCreate).not.toHaveBeenCalled();

    await user.clear(screen.getByLabelText("Confirmar Senha Mestra"));
    await user.type(screen.getByLabelText("Confirmar Senha Mestra"), "secret123");
    await user.click(screen.getByRole("button", { name: "Criar Cofre" }));

    expect(onCreate).toHaveBeenCalledWith("secret123");
  });

  it("unlocks an existing vault on Enter", async () => {
    const user = userEvent.setup();
    const onCreate = vi.fn().mockResolvedValue(true);
    const onUnlock = vi.fn().mockResolvedValue(true);

    render(
      <VaultUnlockModal
        initialized={true}
        error={null}
        onCreateVault={onCreate}
        onUnlockVault={onUnlock}
        onImportBackup={vi.fn().mockResolvedValue(true)}
      />,
    );

    await user.type(screen.getByLabelText("Senha Mestra"), "my-master-key{Enter}");
    expect(onUnlock).toHaveBeenCalledWith("my-master-key");
  });

  it("allows restoring a vault backup directly from the initial creation/unlock modal", async () => {
    const user = userEvent.setup();
    const onImportBackup = vi.fn().mockResolvedValue(true);

    render(
      <VaultUnlockModal
        initialized={false}
        error={null}
        onCreateVault={vi.fn().mockResolvedValue(true)}
        onUnlockVault={vi.fn().mockResolvedValue(true)}
        onImportBackup={onImportBackup}
      />,
    );

    await user.click(screen.getByRole("button", { name: "Restaurar backup" }));
    await user.type(
      screen.getByLabelText("Caminho do arquivo de backup (.db)"),
      "/home/user/warden-backup.db",
    );
    await user.click(screen.getByRole("button", { name: "Importar Cofre" }));

    expect(onImportBackup).toHaveBeenCalledWith("/home/user/warden-backup.db");
    expect(screen.getByRole("status")).toHaveTextContent(
      /Backup restaurado com sucesso/i,
    );
  });
});
