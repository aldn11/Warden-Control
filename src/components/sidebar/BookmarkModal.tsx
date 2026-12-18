import { Server, X } from "lucide-react";
import { useEffect, useState, type FormEvent } from "react";
import type { CredentialSummary } from "../vault/types";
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
  onSave: (input: BookmarkInput, editingId: string | null) => Promise<void>;
  onClose: () => void;
}

export function BookmarkModal({
  open,
  editingBookmark,
  protocols,
  credentials,
  onSave,
  onClose,
}: BookmarkModalProps) {
  const [name, setName] = useState("");
  const [folder, setFolder] = useState("");
  const [protocol, setProtocol] = useState<ProtocolKind>("ssh");
  const [host, setHost] = useState("");
  const [port, setPort] = useState("22");
  const [credentialId, setCredentialId] = useState("");
  const [error, setError] = useState<string | null>(null);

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
    setError(null);
  }, [open, editingBookmark]);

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
      setError("Este protocolo estará disponível na V2+.");
      return;
    }
    if (!name.trim()) {
      setError("Informe um nome para o bookmark.");
      return;
    }

    const numericPort = selectedMeta.requiresHost ? Number(port) : 0;
    if (selectedMeta.requiresHost) {
      if (!host.trim()) {
        setError("Informe o host ou IP do servidor.");
        return;
      }
      if (
        !Number.isInteger(numericPort) ||
        numericPort < 1 ||
        numericPort > 65535
      ) {
        setError("A porta deve estar entre 1 e 65535.");
        return;
      }
    }

    try {
      await onSave(
        {
          name: name.trim(),
          folder: folder.trim() || undefined,
          protocol,
          host: selectedMeta.requiresHost ? host.trim() : "localhost",
          port: numericPort,
          credentialId: credentialId || undefined,
        },
        editingBookmark?.id ?? null,
      );
      onClose();
    } catch (err) {
      setError(
        err instanceof Error ? err.message : "Erro ao salvar bookmark.",
      );
    }
  };

  return (
    <div
      role="dialog"
      aria-modal="true"
      aria-label={editingBookmark ? "Editar Sessão" : "Nova Sessão"}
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
              {editingBookmark ? "Editar Bookmark de Sessão" : "Nova Sessão"}
            </h2>
          </div>
          <button
            type="button"
            onClick={onClose}
            aria-label="Fechar modal de sessão"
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
            Protocolo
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
                      Em breve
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
              Nome do Bookmark
            </label>
            <input
              id="bm-name"
              type="text"
              autoFocus
              value={name}
              onChange={(e) => setName(e.target.value)}
              placeholder="Ex: Prod API 01"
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
              Pasta (opcional)
            </label>
            <input
              id="bm-folder"
              type="text"
              value={folder}
              onChange={(e) => setFolder(e.target.value)}
              placeholder="Ex: Produção"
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
                placeholder="192.168.1.10 ou servidor.exemplo.com"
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
                Porta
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
          <div>
            <label htmlFor="bm-credential" className="mb-1 block text-[11px]">
              Credencial (Lista de Usuários)
            </label>
            <select
              id="bm-credential"
              value={credentialId}
              onChange={(e) => setCredentialId(e.target.value)}
              className="w-full rounded border px-2 py-1 text-xs outline-none"
              style={{
                backgroundColor: "var(--wc-bg)",
                borderColor: "var(--wc-border)",
                color: "var(--wc-fg)",
              }}
            >
              <option value="">Sem credencial vinculada</option>
              {credentials.map((cred) => (
                <option key={cred.id} value={cred.id}>
                  {cred.label} ({cred.username})
                </option>
              ))}
            </select>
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
            Cancelar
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
            {editingBookmark ? "Salvar Alterações" : "Criar Bookmark"}
          </button>
        </div>
      </form>
    </div>
  );
}
