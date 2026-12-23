import { KeyRound, Pencil, Plus, Trash2, Users, X } from "lucide-react";
import { useEffect, useState, type FormEvent } from "react";
import type {
  CredentialAuthKind,
  CredentialInput,
  CredentialSummary,
} from "./types";

interface CredentialsModalProps {
  open: boolean;
  credentials: ReadonlyArray<CredentialSummary>;
  onCreate: (input: CredentialInput) => Promise<unknown>;
  onUpdate: (id: string, input: CredentialInput) => Promise<unknown>;
  onDelete: (id: string) => Promise<void>;
  onClose: () => void;
}

const AUTH_LABELS: Record<CredentialAuthKind, string> = {
  password: "Password",
  local_key_path: "Local SSH Key",
  imported_key: "Imported Private Key",
};

export function CredentialsModal({
  open,
  credentials,
  onCreate,
  onUpdate,
  onDelete,
  onClose,
}: CredentialsModalProps) {
  const [editingId, setEditingId] = useState<string | null>(null);
  const [label, setLabel] = useState("");
  const [username, setUsername] = useState("");
  const [authKind, setAuthKind] = useState<CredentialAuthKind>("password");
  const [password, setPassword] = useState("");
  const [keyPath, setKeyPath] = useState("~/.ssh/id_ed25519");
  const [privateKeyPem, setPrivateKeyPem] = useState("");
  const [passphrase, setPassphrase] = useState("");
  const [removePassphrase, setRemovePassphrase] = useState(false);
  const [formError, setFormError] = useState<string | null>(null);

  const editingCredential = editingId
    ? (credentials.find((c) => c.id === editingId) ?? null)
    : null;
  const keepingSameAuthKind = editingCredential?.authKind === authKind;

  useEffect(() => {
    if (!open) return;
    const handleKeyDown = (event: KeyboardEvent) => {
      if (event.key === "Escape") {
        event.preventDefault();
        onClose();
      }
    };
    window.addEventListener("keydown", handleKeyDown);
    return () => window.removeEventListener("keydown", handleKeyDown);
  }, [open, onClose]);

  if (!open) {
    return null;
  }

  const resetForm = () => {
    setEditingId(null);
    setLabel("");
    setUsername("");
    setAuthKind("password");
    setPassword("");
    setKeyPath("~/.ssh/id_ed25519");
    setPrivateKeyPem("");
    setPassphrase("");
    setRemovePassphrase(false);
    setFormError(null);
  };

  const startEdit = (cred: CredentialSummary) => {
    setEditingId(cred.id);
    setLabel(cred.label);
    setUsername(cred.username);
    setAuthKind(cred.authKind);
    setPassword("");
    setKeyPath(cred.keyPath ?? "~/.ssh/id_ed25519");
    setPrivateKeyPem("");
    setPassphrase("");
    setRemovePassphrase(false);
    setFormError(null);
  };

  const handleSubmit = async (event: FormEvent) => {
    event.preventDefault();
    setFormError(null);
    if (!label.trim() || !username.trim()) {
      setFormError("Alias and username are required.");
      return;
    }

    if (
      authKind === "password" &&
      !password &&
      (!editingCredential || !keepingSameAuthKind)
    ) {
      setFormError("Enter a password for password authentication.");
      return;
    }

    if (
      authKind === "imported_key" &&
      !privateKeyPem.trim() &&
      (!editingCredential || !keepingSameAuthKind)
    ) {
      setFormError("Enter the PEM private key contents.");
      return;
    }

    const resolvedPassphrase =
      authKind === "password"
        ? undefined
        : removePassphrase
          ? ""
          : passphrase
            ? passphrase
            : undefined;

    const input: CredentialInput = {
      label: label.trim(),
      username: username.trim(),
      authKind,
      password: authKind === "password" ? password || undefined : undefined,
      keyPath: authKind === "local_key_path" ? keyPath.trim() : undefined,
      privateKeyPem:
        authKind === "imported_key" ? privateKeyPem || undefined : undefined,
      passphrase: resolvedPassphrase,
    };

    try {
      if (editingId) {
        await onUpdate(editingId, input);
      } else {
        await onCreate(input);
      }
      resetForm();
    } catch (err) {
      setFormError(
        err instanceof Error ? err.message : "Failed to save credential.",
      );
    }
  };

  return (
    <div
      role="dialog"
      aria-modal="true"
      aria-label="User Credentials"
      className="fixed inset-0 z-50 flex items-center justify-center bg-black/60 p-4"
      onClick={onClose}
    >
      <div
        className="flex max-h-[85vh] w-full max-w-2xl flex-col rounded-lg border p-4 shadow-xl"
        style={{
          backgroundColor: "var(--wc-bg-elevated)",
          borderColor: "var(--wc-border)",
          color: "var(--wc-fg)",
        }}
        onClick={(e) => e.stopPropagation()}
      >
        <div
          className="mb-3 flex items-center justify-between border-b pb-2"
          style={{ borderColor: "var(--wc-border)" }}
        >
          <div className="flex items-center gap-2">
            <Users className="h-4 w-4" style={{ color: "var(--wc-accent)" }} />
            <h2 className="text-sm font-semibold">User Credentials</h2>
          </div>
          <button
            type="button"
            onClick={onClose}
            aria-label="Close user credentials"
            className="rounded p-1 hover:opacity-80"
            style={{ color: "var(--wc-fg-muted)" }}
          >
            <X className="h-4 w-4" />
          </button>
        </div>

        <div className="grid min-h-0 flex-1 grid-cols-1 gap-4 overflow-y-auto md:grid-cols-2">
          <div className="space-y-2">
            <div className="flex items-center justify-between">
              <span
                className="text-xs font-medium"
                style={{ color: "var(--wc-fg-muted)" }}
              >
                Saved Credentials ({credentials.length})
              </span>
              {editingId && (
                <button
                  type="button"
                  onClick={resetForm}
                  className="flex items-center gap-1 text-[11px]"
                  style={{ color: "var(--wc-accent)" }}
                >
                  <Plus className="h-3 w-3" />
                  New
                </button>
              )}
            </div>

            {credentials.length === 0 ? (
              <div
                className="rounded border p-4 text-center text-xs"
                style={{
                  borderColor: "var(--wc-border)",
                  color: "var(--wc-fg-muted)",
                }}
              >
                No credentials saved yet.
              </div>
            ) : (
              <ul className="space-y-1.5">
                {credentials.map((cred) => (
                  <li
                    key={cred.id}
                    className="flex items-center justify-between rounded border px-2.5 py-2 text-xs"
                    style={{
                      backgroundColor:
                        editingId === cred.id
                          ? "var(--wc-bg-surface)"
                          : "var(--wc-bg)",
                      borderColor: "var(--wc-border)",
                    }}
                  >
                    <div className="min-w-0">
                      <div className="truncate font-medium">{cred.label}</div>
                      <div
                        className="truncate text-[11px]"
                        style={{ color: "var(--wc-fg-muted)" }}
                      >
                        {cred.username} • {AUTH_LABELS[cred.authKind]}
                      </div>
                    </div>
                    <div className="flex shrink-0 items-center gap-1">
                      <button
                        type="button"
                        onClick={() => startEdit(cred)}
                        aria-label={`Edit ${cred.label}`}
                        className="rounded p-1 hover:opacity-80"
                        style={{ color: "var(--wc-fg-muted)" }}
                      >
                        <Pencil className="h-3.5 w-3.5" />
                      </button>
                      <button
                        type="button"
                        onClick={() => void onDelete(cred.id)}
                        aria-label={`Delete ${cred.label}`}
                        className="rounded p-1 hover:opacity-80"
                        style={{ color: "var(--wc-error)" }}
                      >
                        <Trash2 className="h-3.5 w-3.5" />
                      </button>
                    </div>
                  </li>
                ))}
              </ul>
            )}
          </div>

          <form
            onSubmit={(e) => void handleSubmit(e)}
            className="space-y-2.5 rounded border p-3"
            style={{
              backgroundColor: "var(--wc-bg)",
              borderColor: "var(--wc-border)",
            }}
          >
            <div className="flex items-center gap-1.5 text-xs font-semibold">
              <KeyRound
                className="h-3.5 w-3.5"
                style={{ color: "var(--wc-accent)" }}
              />
              <span>{editingId ? "Edit Credential" : "New Credential"}</span>
            </div>

            <div>
              <label htmlFor="cred-label" className="mb-1 block text-[11px]">
                Alias
              </label>
              <input
                id="cred-label"
                type="text"
                value={label}
                onChange={(e) => setLabel(e.target.value)}
                placeholder="e.g. Prod Server"
                className="w-full rounded border px-2 py-1 text-xs outline-none"
                style={{
                  backgroundColor: "var(--wc-bg-elevated)",
                  borderColor: "var(--wc-border)",
                  color: "var(--wc-fg)",
                }}
              />
            </div>

            <div>
              <label htmlFor="cred-username" className="mb-1 block text-[11px]">
                Username
              </label>
              <input
                id="cred-username"
                type="text"
                value={username}
                onChange={(e) => setUsername(e.target.value)}
                placeholder="e.g. root or deploy"
                className="w-full rounded border px-2 py-1 text-xs outline-none"
                style={{
                  backgroundColor: "var(--wc-bg-elevated)",
                  borderColor: "var(--wc-border)",
                  color: "var(--wc-fg)",
                }}
              />
            </div>

            <div>
              <label htmlFor="cred-auth-kind" className="mb-1 block text-[11px]">
                Authentication
              </label>
              <select
                id="cred-auth-kind"
                value={authKind}
                onChange={(e) =>
                  setAuthKind(e.target.value as CredentialAuthKind)
                }
                className="wc-select w-full rounded border px-2 py-1 text-xs outline-none"
                style={{
                  backgroundColor: "var(--wc-bg-surface)",
                  borderColor: "var(--wc-border)",
                  color: "var(--wc-fg)",
                }}
              >
                <option value="password">Password</option>
                <option value="local_key_path">Local SSH Key (~/.ssh/...)</option>
                <option value="imported_key">Import Private Key (Vault)</option>
              </select>
            </div>

            {authKind === "password" && (
              <div>
                <label htmlFor="cred-password" className="mb-1 block text-[11px]">
                  Password {keepingSameAuthKind ? "(leave blank to keep)" : ""}
                </label>
                <input
                  id="cred-password"
                  type="password"
                  value={password}
                  onChange={(e) => setPassword(e.target.value)}
                  className="w-full rounded border px-2 py-1 text-xs outline-none"
                  style={{
                    backgroundColor: "var(--wc-bg-elevated)",
                    borderColor: "var(--wc-border)",
                    color: "var(--wc-fg)",
                  }}
                />
              </div>
            )}

            {authKind === "local_key_path" && (
              <div>
                <label htmlFor="cred-key-path" className="mb-1 block text-[11px]">
                  SSH Key Path
                </label>
                <input
                  id="cred-key-path"
                  type="text"
                  value={keyPath}
                  onChange={(e) => setKeyPath(e.target.value)}
                  className="w-full rounded border px-2 py-1 font-mono-terminal text-xs outline-none"
                  style={{
                    backgroundColor: "var(--wc-bg-elevated)",
                    borderColor: "var(--wc-border)",
                    color: "var(--wc-fg)",
                  }}
                />
              </div>
            )}

            {authKind === "imported_key" && (
              <div>
                <label htmlFor="cred-key-pem" className="mb-1 block text-[11px]">
                  PEM Private Key{" "}
                  {keepingSameAuthKind ? "(leave blank to keep)" : ""}
                </label>
                <textarea
                  id="cred-key-pem"
                  rows={3}
                  value={privateKeyPem}
                  onChange={(e) => setPrivateKeyPem(e.target.value)}
                  placeholder="-----BEGIN OPENSSH PRIVATE KEY-----"
                  className="w-full rounded border px-2 py-1 font-mono-terminal text-[11px] outline-none"
                  style={{
                    backgroundColor: "var(--wc-bg-elevated)",
                    borderColor: "var(--wc-border)",
                    color: "var(--wc-fg)",
                  }}
                />
              </div>
            )}

            {authKind !== "password" && (
              <div className="space-y-1.5">
                <label
                  htmlFor="cred-passphrase"
                  className="mb-1 block text-[11px]"
                >
                  Passphrase{" "}
                  {editingCredential?.hasPassphrase && !removePassphrase
                    ? "(leave blank to keep)"
                    : "(optional)"}
                </label>
                <input
                  id="cred-passphrase"
                  type="password"
                  disabled={removePassphrase}
                  value={passphrase}
                  onChange={(e) => {
                    setPassphrase(e.target.value);
                    if (e.target.value) {
                      setRemovePassphrase(false);
                    }
                  }}
                  className="w-full rounded border px-2 py-1 text-xs outline-none disabled:opacity-50"
                  style={{
                    backgroundColor: "var(--wc-bg-elevated)",
                    borderColor: "var(--wc-border)",
                    color: "var(--wc-fg)",
                  }}
                />
                {editingCredential?.hasPassphrase && (
                  <label className="flex cursor-pointer items-center gap-1.5 text-[11px]">
                    <input
                      type="checkbox"
                      checked={removePassphrase}
                      onChange={(e) => {
                        setRemovePassphrase(e.target.checked);
                        if (e.target.checked) {
                          setPassphrase("");
                        }
                      }}
                    />
                    <span style={{ color: "var(--wc-fg-muted)" }}>
                      Remove saved passphrase
                    </span>
                  </label>
                )}
              </div>
            )}

            {formError && (
              <p
                role="alert"
                className="rounded px-2 py-1 text-xs"
                style={{
                  backgroundColor: "var(--wc-bg-surface)",
                  color: "var(--wc-error)",
                }}
              >
                {formError}
              </p>
            )}

            <button
              type="submit"
              className="w-full rounded py-1.5 text-xs font-semibold"
              style={{
                backgroundColor: "var(--wc-accent)",
                color: "var(--wc-accent-fg)",
              }}
            >
              {editingId ? "Save Changes" : "Add Credential"}
            </button>
          </form>
        </div>
      </div>
    </div>
  );
}
