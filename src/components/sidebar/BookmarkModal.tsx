import { KeyRound, Server, Upload, X } from "lucide-react";
import { useEffect, useRef, useState, type ChangeEvent, type FormEvent } from "react";
import { safeInvoke } from "../../lib/tauri";
import { useModalDialog } from "../../lib/useModalDialog";
import {
  CREDENTIAL_AUTH_LABELS,
  type CredentialAuthKind,
  type CredentialInput,
  type CredentialSummary,
  type LocalSshKeyInfo,
} from "../vault/types";
import type {
  BookmarkInput,
  ProtocolKind,
  ProtocolMetadata,
  SessionBookmark,
} from "./types";

interface BookmarkModalProps {
  open: boolean;
  editingBookmark: SessionBookmark | null;
  protocols: ReadonlyArray<ProtocolMetadata>;
  credentials: ReadonlyArray<CredentialSummary>;
  onCreateCredential?: (input: CredentialInput) => Promise<CredentialSummary>;
  onSave: (input: BookmarkInput, editingId: string | null) => Promise<void>;
  onClose: () => void;
}

export function BookmarkModal({
  open,
  editingBookmark,
  protocols,
  credentials,
  onCreateCredential,
  onSave,
  onClose,
}: BookmarkModalProps) {
  const [name, setName] = useState("");
  const [folder, setFolder] = useState("");
  const [protocol, setProtocol] = useState<ProtocolKind>("ssh");
  const [host, setHost] = useState("");
  const [port, setPort] = useState("22");
  const [credentialId, setCredentialId] = useState("");
  const [inlineCredOpen, setInlineCredOpen] = useState(false);
  const [inlineUsername, setInlineUsername] = useState("");
  const [inlineAuthKind, setInlineAuthKind] =
    useState<CredentialAuthKind>("local_key_path");
  const [inlinePassword, setInlinePassword] = useState("");
  const [inlineKeyPath, setInlineKeyPath] = useState("~/.ssh/id_ed25519");
  const [inlineKeyPem, setInlineKeyPem] = useState("");
  const [inlinePassphrase, setInlinePassphrase] = useState("");
  const [localKeys, setLocalKeys] = useState<LocalSshKeyInfo[]>([]);
  const [error, setError] = useState<string | null>(null);
  const nameInputRef = useRef<HTMLInputElement | null>(null);
  const keyFileInputRef = useRef<HTMLInputElement | null>(null);

  useModalDialog({
    open,
    onEscape: onClose,
    initialFocusRef: nameInputRef,
  });

  useEffect(() => {
    if (!open) return;
    if (editingBookmark) {
      setName(editingBookmark.name);
      setFolder(editingBookmark.folder ?? "");
      setProtocol(editingBookmark.protocol);
      setHost(editingBookmark.host);
      setPort(String(editingBookmark.port));
      setCredentialId(editingBookmark.credentialId ?? "");
    } else {
      setName("");
      setFolder("");
      setProtocol("ssh");
      setHost("");
      setPort("22");
      setCredentialId("");
    }
    setInlineCredOpen(false);
    setInlineUsername("");
    setInlineAuthKind("local_key_path");
    setInlinePassword("");
    setInlineKeyPath("~/.ssh/id_ed25519");
    setInlineKeyPem("");
    setInlinePassphrase("");
    setError(null);
  }, [open, editingBookmark]);

  useEffect(() => {
    if (!open) return;
    let active = true;
    void safeInvoke<LocalSshKeyInfo[]>("ssh_list_local_keys")
      .then((keys) => {
        if (active && keys) {
          setLocalKeys(keys);
          const firstKey = keys[0];
          if (firstKey) {
            setInlineKeyPath(firstKey.path);
          }
        }
      })
      .catch(() => {
        // Non-fatal
      });
    return () => {
      active = false;
    };
  }, [open]);

  if (!open) {
    return null;
  }

  const handleLoadInlineKeyFile = async (
    event: ChangeEvent<HTMLInputElement>,
  ) => {
    const file = event.target.files?.[0];
    event.target.value = "";
    if (!file) return;
    try {
      const text = await file.text();
      setInlineKeyPem(text);
      setError(null);
    } catch {
      setError("Failed to read private key file.");
    }
  };

  const selectedMeta =
    protocols.find((p) => p.id === protocol) ?? protocols[0];

  const handleProtocolChange = (nextProtocol: ProtocolKind) => {
    setProtocol(nextProtocol);
    const meta = protocols.find((p) => p.id === nextProtocol);
    if (meta) {
      setPort(meta.defaultPort !== null ? String(meta.defaultPort) : "0");
    }
    setError(null);
  };

  const handleSubmit = async (event: FormEvent) => {
    event.preventDefault();
    setError(null);

    if (!selectedMeta?.availableInV1) {
      setError("This protocol will be available in V2+.");
      return;
    }
    if (!name.trim()) {
      setError("Enter a name for the bookmark.");
      return;
    }

    const numericPort = selectedMeta.requiresHost ? Number(port) : 0;
    if (selectedMeta.requiresHost) {
      if (!host.trim()) {
        setError("Enter the server host or IP address.");
        return;
      }
      if (
        !Number.isInteger(numericPort) ||
        numericPort < 1 ||
        numericPort > 65535
      ) {
        setError("Port must be between 1 and 65535.");
        return;
      }
    }

    try {
      let resolvedCredentialId = credentialId || undefined;
      if (selectedMeta.requiresHost && inlineCredOpen && onCreateCredential) {
        if (!inlineUsername.trim()) {
          setError("Enter a username for the new SSH credential.");
          return;
        }
        if (inlineAuthKind === "password" && !inlinePassword) {
          setError("Enter a password for password authentication.");
          return;
        }
        if (inlineAuthKind === "local_key_path" && !inlineKeyPath.trim()) {
          setError("Enter the local SSH key path.");
          return;
        }
        if (inlineAuthKind === "imported_key" && !inlineKeyPem.trim()) {
          setError("Paste or load a PEM private key.");
          return;
        }
        const created = await onCreateCredential({
          label: name.trim() || `${inlineUsername.trim()}@${host.trim()}`,
          username: inlineUsername.trim(),
          authKind: inlineAuthKind,
          password: inlineAuthKind === "password" ? inlinePassword : undefined,
          keyPath:
            inlineAuthKind === "local_key_path"
              ? inlineKeyPath.trim()
              : undefined,
          privateKeyPem:
            inlineAuthKind === "imported_key" ? inlineKeyPem : undefined,
          passphrase:
            inlineAuthKind === "local_key_path" ||
            inlineAuthKind === "imported_key"
              ? inlinePassphrase || undefined
              : undefined,
        });
        resolvedCredentialId = created.id;
      }

      await onSave(
        {
          name: name.trim(),
          folder: folder.trim() || undefined,
          protocol,
          host: selectedMeta.requiresHost ? host.trim() : "localhost",
          port: numericPort,
          credentialId: resolvedCredentialId,
        },
        editingBookmark?.id ?? null,
      );
      onClose();
    } catch (err) {
      setError(
        err instanceof Error ? err.message : "Failed to save bookmark.",
      );
    }
  };

  return (
    <div
      role="dialog"
      aria-modal="true"
      aria-label={editingBookmark ? "Edit Session" : "New Session"}
      className="fixed inset-0 z-50 flex items-center justify-center bg-black/60 p-4"
      onClick={onClose}
    >
      <form
        onSubmit={(e) => void handleSubmit(e)}
        className="w-full max-w-lg space-y-3 rounded-lg border p-4 shadow-xl"
        style={{
          backgroundColor: "var(--wc-bg-elevated)",
          borderColor: "var(--wc-border)",
          color: "var(--wc-fg)",
        }}
        onClick={(e) => e.stopPropagation()}
      >
        <div
          className="flex items-center justify-between border-b pb-2"
          style={{ borderColor: "var(--wc-border)" }}
        >
          <div className="flex items-center gap-2">
            <Server className="h-4 w-4" style={{ color: "var(--wc-accent)" }} />
            <h2 className="text-sm font-semibold">
              {editingBookmark ? "Edit Session Bookmark" : "New Session"}
            </h2>
          </div>
          <button
            type="button"
            onClick={onClose}
            aria-label="Close session modal"
            className="rounded p-1 hover:opacity-80"
            style={{ color: "var(--wc-fg-muted)" }}
          >
            <X className="h-4 w-4" />
          </button>
        </div>

        <div>
          <span
            className="mb-1.5 block text-[11px] font-medium"
            style={{ color: "var(--wc-fg-muted)" }}
          >
            Protocol
          </span>
          <div className="grid grid-cols-5 gap-1.5">
            {protocols.map((meta) => {
              const isSelected = protocol === meta.id;
              return (
                <button
                  key={meta.id}
                  type="button"
                  onClick={() => handleProtocolChange(meta.id)}
                  className="flex flex-col items-center rounded border px-1.5 py-1.5 text-[11px] transition-colors"
                  style={{
                    backgroundColor: isSelected
                      ? "var(--wc-bg-surface)"
                      : "var(--wc-bg)",
                    borderColor: isSelected
                      ? "var(--wc-accent)"
                      : "var(--wc-border)",
                    opacity: meta.availableInV1 ? 1 : 0.6,
                  }}
                >
                  <span className="font-semibold">{meta.name}</span>
                  {!meta.availableInV1 && (
                    <span
                      className="text-[9px]"
                      style={{ color: "var(--wc-warning)" }}
                    >
                      Coming soon
                    </span>
                  )}
                </button>
              );
            })}
          </div>
          {selectedMeta && (
            <p className="mt-1 text-[11px]" style={{ color: "var(--wc-fg-muted)" }}>
              {selectedMeta.description}
            </p>
          )}
        </div>

        <div className="grid grid-cols-2 gap-2.5">
          <div>
            <label htmlFor="bm-name" className="mb-1 block text-[11px]">
              Bookmark Name
            </label>
            <input
              ref={nameInputRef}
              id="bm-name"
              type="text"
              value={name}
              onChange={(e) => setName(e.target.value)}
              placeholder="e.g. Prod API 01"
              className="w-full rounded border px-2 py-1 text-xs outline-none"
              style={{
                backgroundColor: "var(--wc-bg)",
                borderColor: "var(--wc-border)",
                color: "var(--wc-fg)",
              }}
            />
          </div>
          <div>
            <label htmlFor="bm-folder" className="mb-1 block text-[11px]">
              Folder (optional)
            </label>
            <input
              id="bm-folder"
              type="text"
              value={folder}
              onChange={(e) => setFolder(e.target.value)}
              placeholder="e.g. Production"
              className="w-full rounded border px-2 py-1 text-xs outline-none"
              style={{
                backgroundColor: "var(--wc-bg)",
                borderColor: "var(--wc-border)",
                color: "var(--wc-fg)",
              }}
            />
          </div>
        </div>

        {selectedMeta?.requiresHost && (
          <div className="grid grid-cols-3 gap-2.5">
            <div className="col-span-2">
              <label htmlFor="bm-host" className="mb-1 block text-[11px]">
                Host / IP
              </label>
              <input
                id="bm-host"
                type="text"
                value={host}
                onChange={(e) => setHost(e.target.value)}
                placeholder="192.168.1.10 or server.example.com"
                className="w-full rounded border px-2 py-1 font-mono-terminal text-xs outline-none"
                style={{
                  backgroundColor: "var(--wc-bg)",
                  borderColor: "var(--wc-border)",
                  color: "var(--wc-fg)",
                }}
              />
            </div>
            <div>
              <label htmlFor="bm-port" className="mb-1 block text-[11px]">
                Port
              </label>
              <input
                id="bm-port"
                type="number"
                min={1}
                max={65535}
                value={port}
                onChange={(e) => setPort(e.target.value)}
                className="w-full rounded border px-2 py-1 font-mono-terminal text-xs outline-none"
                style={{
                  backgroundColor: "var(--wc-bg)",
                  borderColor: "var(--wc-border)",
                  color: "var(--wc-fg)",
                }}
              />
            </div>
          </div>
        )}

        {selectedMeta?.requiresHost && (
          <div className="space-y-2">
            <div className="flex items-center justify-between">
              <label htmlFor="bm-credential" className="block text-[11px]">
                Credential (User Credentials)
              </label>
              {onCreateCredential && (
                <button
                  type="button"
                  onClick={() => {
                    setInlineCredOpen((prev) => !prev);
                    setError(null);
                  }}
                  className="inline-flex items-center gap-1 text-[11px] font-medium hover:opacity-85"
                  style={{ color: "var(--wc-accent)" }}
                >
                  <KeyRound className="h-3 w-3" />
                  <span>
                    {inlineCredOpen
                      ? "Use saved credential"
                      : "+ New SSH Key / Credential"}
                  </span>
                </button>
              )}
            </div>

            {!inlineCredOpen ? (
              <select
                id="bm-credential"
                value={credentialId}
                onChange={(e) => setCredentialId(e.target.value)}
                className="wc-select w-full rounded border px-2 py-1 text-xs outline-none"
                style={{
                  backgroundColor: "var(--wc-bg-surface)",
                  borderColor: "var(--wc-border)",
                  color: "var(--wc-fg)",
                }}
              >
                <option value="">No linked credential</option>
                {credentials.map((cred) => (
                  <option key={cred.id} value={cred.id}>
                    {cred.label} ({cred.username} •{" "}
                    {CREDENTIAL_AUTH_LABELS[cred.authKind]})
                  </option>
                ))}
              </select>
            ) : (
              <div
                className="space-y-2 rounded border p-2.5"
                style={{
                  backgroundColor: "var(--wc-bg)",
                  borderColor: "var(--wc-border)",
                }}
              >
                <div className="grid grid-cols-2 gap-2">
                  <div>
                    <label
                      htmlFor="bm-inline-username"
                      className="mb-1 block text-[11px]"
                    >
                      Username
                    </label>
                    <input
                      id="bm-inline-username"
                      type="text"
                      value={inlineUsername}
                      onChange={(e) => setInlineUsername(e.target.value)}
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
                    <label
                      htmlFor="bm-inline-auth"
                      className="mb-1 block text-[11px]"
                    >
                      Authentication
                    </label>
                    <select
                      id="bm-inline-auth"
                      value={inlineAuthKind}
                      onChange={(e) =>
                        setInlineAuthKind(e.target.value as CredentialAuthKind)
                      }
                      className="wc-select w-full rounded border px-2 py-1 text-xs outline-none"
                      style={{
                        backgroundColor: "var(--wc-bg-surface)",
                        borderColor: "var(--wc-border)",
                        color: "var(--wc-fg)",
                      }}
                    >
                      <option value="local_key_path">
                        Local SSH Key (~/.ssh/...)
                      </option>
                      <option value="imported_key">
                        Import Private Key (Vault)
                      </option>
                      <option value="ssh_agent">
                        SSH Agent (SSH_AUTH_SOCK)
                      </option>
                      <option value="password">Password</option>
                    </select>
                  </div>
                </div>

                {inlineAuthKind === "password" && (
                  <div>
                    <label
                      htmlFor="bm-inline-password"
                      className="mb-1 block text-[11px]"
                    >
                      Password
                    </label>
                    <input
                      id="bm-inline-password"
                      type="password"
                      value={inlinePassword}
                      onChange={(e) => setInlinePassword(e.target.value)}
                      className="w-full rounded border px-2 py-1 text-xs outline-none"
                      style={{
                        backgroundColor: "var(--wc-bg-elevated)",
                        borderColor: "var(--wc-border)",
                        color: "var(--wc-fg)",
                      }}
                    />
                  </div>
                )}

                {inlineAuthKind === "local_key_path" && (
                  <div className="space-y-1.5">
                    <label
                      htmlFor="bm-inline-key-path"
                      className="block text-[11px]"
                    >
                      SSH Key Path
                    </label>
                    <input
                      id="bm-inline-key-path"
                      type="text"
                      value={inlineKeyPath}
                      onChange={(e) => setInlineKeyPath(e.target.value)}
                      className="w-full rounded border px-2 py-1 font-mono-terminal text-xs outline-none"
                      style={{
                        backgroundColor: "var(--wc-bg-elevated)",
                        borderColor: "var(--wc-border)",
                        color: "var(--wc-fg)",
                      }}
                    />
                    {localKeys.length > 0 && (
                      <div className="flex flex-wrap items-center gap-1">
                        <span
                          className="text-[10px]"
                          style={{ color: "var(--wc-fg-muted)" }}
                        >
                          Found in ~/.ssh:
                        </span>
                        {localKeys.map((k) => (
                          <button
                            key={k.path}
                            type="button"
                            onClick={() => setInlineKeyPath(k.path)}
                            className="rounded border px-1.5 py-0.5 font-mono-terminal text-[10px] hover:opacity-85"
                            style={{
                              backgroundColor:
                                inlineKeyPath === k.path
                                  ? "var(--wc-bg-surface)"
                                  : "var(--wc-bg-elevated)",
                              borderColor:
                                inlineKeyPath === k.path
                                  ? "var(--wc-accent)"
                                  : "var(--wc-border)",
                              color: "var(--wc-fg)",
                            }}
                          >
                            {k.filename}
                          </button>
                        ))}
                      </div>
                    )}
                  </div>
                )}

                {inlineAuthKind === "imported_key" && (
                  <div className="space-y-1.5">
                    <div className="flex items-center justify-between">
                      <label
                        htmlFor="bm-inline-key-pem"
                        className="block text-[11px]"
                      >
                        PEM Private Key
                      </label>
                      <button
                        type="button"
                        onClick={() => keyFileInputRef.current?.click()}
                        className="inline-flex items-center gap-1 rounded border px-1.5 py-0.5 text-[10px] hover:opacity-85"
                        style={{
                          backgroundColor: "var(--wc-bg-surface)",
                          borderColor: "var(--wc-border)",
                          color: "var(--wc-fg)",
                        }}
                      >
                        <Upload className="h-2.5 w-2.5" />
                        <span>Load file</span>
                      </button>
                      <input
                        ref={keyFileInputRef}
                        type="file"
                        aria-label="Load private key file"
                        className="hidden"
                        onChange={(e) => void handleLoadInlineKeyFile(e)}
                      />
                    </div>
                    <textarea
                      id="bm-inline-key-pem"
                      rows={3}
                      value={inlineKeyPem}
                      onChange={(e) => setInlineKeyPem(e.target.value)}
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

                {inlineAuthKind === "ssh_agent" && (
                  <p
                    className="text-[11px]"
                    style={{ color: "var(--wc-fg-muted)" }}
                  >
                    Uses keys loaded in your running{" "}
                    <code className="font-mono">ssh-agent</code> (
                    <code className="font-mono">SSH_AUTH_SOCK</code>).
                  </p>
                )}

                {(inlineAuthKind === "local_key_path" ||
                  inlineAuthKind === "imported_key") && (
                  <div>
                    <label
                      htmlFor="bm-inline-passphrase"
                      className="mb-1 block text-[11px]"
                    >
                      Passphrase (optional)
                    </label>
                    <input
                      id="bm-inline-passphrase"
                      type="password"
                      value={inlinePassphrase}
                      onChange={(e) => setInlinePassphrase(e.target.value)}
                      className="w-full rounded border px-2 py-1 text-xs outline-none"
                      style={{
                        backgroundColor: "var(--wc-bg-elevated)",
                        borderColor: "var(--wc-border)",
                        color: "var(--wc-fg)",
                      }}
                    />
                  </div>
                )}
              </div>
            )}
          </div>
        )}

        {error && (
          <p
            role="alert"
            className="rounded px-2.5 py-1.5 text-xs"
            style={{
              backgroundColor: "var(--wc-bg-surface)",
              color: "var(--wc-error)",
            }}
          >
            {error}
          </p>
        )}

        <div className="flex justify-end gap-2 pt-1">
          <button
            type="button"
            onClick={onClose}
            className="rounded px-3 py-1.5 text-xs"
            style={{
              backgroundColor: "var(--wc-bg-surface)",
              color: "var(--wc-fg)",
            }}
          >
            Cancel
          </button>
          <button
            type="submit"
            disabled={!selectedMeta?.availableInV1}
            className="rounded px-3 py-1.5 text-xs font-semibold disabled:opacity-40"
            style={{
              backgroundColor: "var(--wc-accent)",
              color: "var(--wc-accent-fg)",
            }}
          >
            {editingBookmark ? "Save Changes" : "Create Bookmark"}
          </button>
        </div>
      </form>
    </div>
  );
}
