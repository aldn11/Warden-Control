import { KeyRound, Lock, ShieldCheck, Upload } from "lucide-react";
import { useState, type FormEvent } from "react";

interface VaultUnlockModalProps {
  initialized: boolean;
  error: string | null;
  onCreateVault: (masterPassword: string) => Promise<boolean>;
  onUnlockVault: (masterPassword: string) => Promise<boolean>;
  onImportBackup: (source: string) => Promise<boolean>;
}

export function VaultUnlockModal({
  initialized,
  error,
  onCreateVault,
  onUnlockVault,
  onImportBackup,
}: VaultUnlockModalProps) {
  const [password, setPassword] = useState("");
  const [confirmPassword, setConfirmPassword] = useState("");
  const [localError, setLocalError] = useState<string | null>(null);
  const [submitting, setSubmitting] = useState(false);
  const [restoreOpen, setRestoreOpen] = useState(false);
  const [backupPath, setBackupPath] = useState("");
  const [restoreFeedback, setRestoreFeedback] = useState<string | null>(null);

  const handleSubmit = async (event: FormEvent) => {
    event.preventDefault();
    setLocalError(null);

    if (password.length < 4) {
      setLocalError("A Senha Mestra deve ter pelo menos 4 caracteres.");
      return;
    }
    if (!initialized && password !== confirmPassword) {
      setLocalError("As senhas informadas não coincidem.");
      return;
    }

    setSubmitting(true);
    try {
      const ok = initialized
        ? await onUnlockVault(password)
        : await onCreateVault(password);
      if (ok) {
        setPassword("");
        setConfirmPassword("");
      }
    } finally {
      setSubmitting(false);
    }
  };

  const handleRestoreBackup = async () => {
    setLocalError(null);
    setRestoreFeedback(null);
    const trimmed = backupPath.trim();
    if (!trimmed) {
      setLocalError("Informe o caminho do arquivo de backup (.db).");
      return;
    }
    setSubmitting(true);
    try {
      const ok = await onImportBackup(trimmed);
      if (ok) {
        setBackupPath("");
        setRestoreOpen(false);
        setRestoreFeedback(
          "Backup restaurado com sucesso. Digite a Senha Mestra para desbloquear.",
        );
      }
    } finally {
      setSubmitting(false);
    }
  };

  const displayError = localError ?? error;

  return (
    <div
      role="dialog"
      aria-modal="true"
      aria-label={initialized ? "Desbloquear Cofre" : "Criar Cofre"}
      className="fixed inset-0 z-50 flex items-center justify-center p-4"
      style={{ backgroundColor: "var(--wc-bg)" }}
    >
      <form
        onSubmit={(e) => void handleSubmit(e)}
        className="w-full max-w-sm rounded-lg border p-6 shadow-2xl"
        style={{
          backgroundColor: "var(--wc-bg-elevated)",
          borderColor: "var(--wc-border)",
          color: "var(--wc-fg)",
        }}
      >
        <div className="mb-4 flex items-center gap-2.5">
          {initialized ? (
            <Lock className="h-5 w-5" style={{ color: "var(--wc-accent)" }} />
          ) : (
            <ShieldCheck
              className="h-5 w-5"
              style={{ color: "var(--wc-success)" }}
            />
          )}
          <div>
            <h1 className="text-sm font-semibold">
              {initialized ? "Desbloquear Cofre" : "Criar Novo Cofre"}
            </h1>
            <p className="text-[11px]" style={{ color: "var(--wc-fg-muted)" }}>
              {initialized
                ? "Digite sua Senha Mestra para acessar credenciais e sessões."
                : "Defina uma Senha Mestra para proteger suas credenciais com AES-256-GCM."}
            </p>
          </div>
        </div>

        <div className="space-y-3">
          <div>
            <label
              htmlFor="vault-master-password"
              className="mb-1 block text-xs font-medium"
            >
              Senha Mestra
            </label>
            <div className="relative">
              <KeyRound
                className="pointer-events-none absolute left-2.5 top-2.5 h-3.5 w-3.5"
                style={{ color: "var(--wc-fg-muted)" }}
              />
              <input
                id="vault-master-password"
                type="password"
                autoFocus
                required
                value={password}
                onChange={(e) => setPassword(e.target.value)}
                placeholder="Digite a Senha Mestra"
                className="w-full rounded border py-1.5 pl-8 pr-3 text-xs outline-none"
                style={{
                  backgroundColor: "var(--wc-bg)",
                  borderColor: "var(--wc-border)",
                  color: "var(--wc-fg)",
                }}
              />
            </div>
          </div>

          {!initialized && (
            <div>
              <label
                htmlFor="vault-confirm-password"
                className="mb-1 block text-xs font-medium"
              >
                Confirmar Senha Mestra
              </label>
              <input
                id="vault-confirm-password"
                type="password"
                required
                value={confirmPassword}
                onChange={(e) => setConfirmPassword(e.target.value)}
                placeholder="Repita a Senha Mestra"
                className="w-full rounded border px-3 py-1.5 text-xs outline-none"
                style={{
                  backgroundColor: "var(--wc-bg)",
                  borderColor: "var(--wc-border)",
                  color: "var(--wc-fg)",
                }}
              />
            </div>
          )}

          {restoreFeedback && (
            <p
              role="status"
              className="rounded px-2.5 py-1.5 text-xs"
              style={{
                backgroundColor: "var(--wc-bg-surface)",
                color: "var(--wc-success)",
              }}
            >
              {restoreFeedback}
            </p>
          )}

          {displayError && (
            <p
              role="alert"
              className="rounded px-2.5 py-1.5 text-xs"
              style={{
                backgroundColor: "var(--wc-bg-surface)",
                color: "var(--wc-error)",
              }}
            >
              {displayError}
            </p>
          )}

          <button
            type="submit"
            disabled={submitting}
            className="w-full rounded py-2 text-xs font-semibold transition-opacity disabled:opacity-50"
            style={{
              backgroundColor: "var(--wc-accent)",
              color: "var(--wc-accent-fg)",
            }}
          >
            {submitting
              ? "Processando..."
              : initialized
                ? "Desbloquear"
                : "Criar Cofre"}
          </button>

          <div
            className="border-t pt-3"
            style={{ borderColor: "var(--wc-border)" }}
          >
            {!restoreOpen ? (
              <button
                type="button"
                onClick={() => {
                  setRestoreOpen(true);
                  setLocalError(null);
                  setRestoreFeedback(null);
                }}
                className="flex w-full items-center justify-center gap-1.5 rounded border py-1.5 text-xs font-medium transition-opacity hover:opacity-90"
                style={{
                  borderColor: "var(--wc-border)",
                  backgroundColor: "var(--wc-bg)",
                  color: "var(--wc-fg-muted)",
                }}
              >
                <Upload className="h-3.5 w-3.5" />
                <span>Restaurar backup</span>
              </button>
            ) : (
              <div className="space-y-2">
                <label
                  htmlFor="vault-restore-backup-path"
                  className="block text-[11px] font-medium"
                >
                  Caminho do arquivo de backup (.db)
                </label>
                <input
                  id="vault-restore-backup-path"
                  type="text"
                  value={backupPath}
                  onChange={(e) => setBackupPath(e.target.value)}
                  placeholder="/caminho/para/warden-backup.db"
                  className="w-full rounded border px-2.5 py-1.5 font-mono-terminal text-xs outline-none"
                  style={{
                    backgroundColor: "var(--wc-bg)",
                    borderColor: "var(--wc-border)",
                    color: "var(--wc-fg)",
                  }}
                />
                <div className="flex gap-2">
                  <button
                    type="button"
                    disabled={submitting}
                    onClick={() => void handleRestoreBackup()}
                    className="flex flex-1 items-center justify-center gap-1 rounded py-1.5 text-xs font-medium disabled:opacity-50"
                    style={{
                      backgroundColor: "var(--wc-bg-surface)",
                      color: "var(--wc-fg)",
                    }}
                  >
                    <Upload className="h-3.5 w-3.5" />
                    <span>Importar Cofre</span>
                  </button>
                  <button
                    type="button"
                    onClick={() => {
                      setRestoreOpen(false);
                      setBackupPath("");
                      setLocalError(null);
                    }}
                    className="rounded border px-3 py-1.5 text-xs"
                    style={{
                      borderColor: "var(--wc-border)",
                      color: "var(--wc-fg-muted)",
                    }}
                  >
                    Cancelar
                  </button>
                </div>
              </div>
            )}
          </div>
        </div>
      </form>
    </div>
  );
}
