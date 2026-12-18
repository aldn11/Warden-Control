import {
  Folder,
  Pencil,
  Plus,
  Server,
  Terminal,
  Trash2,
  Users,
} from "lucide-react";
import type { SessionBookmark } from "./types";

interface SessionsPanelProps {
  bookmarks: ReadonlyArray<SessionBookmark>;
  onNewBookmark: () => void;
  onEditBookmark: (bookmark: SessionBookmark) => void;
  onDeleteBookmark: (id: string) => void;
  onConnectBookmark: (bookmark: SessionBookmark) => void;
  onOpenLocalShell: () => void;
  onOpenCredentials: () => void;
}

export function SessionsPanel({
  bookmarks,
  onNewBookmark,
  onEditBookmark,
  onDeleteBookmark,
  onConnectBookmark,
  onOpenLocalShell,
  onOpenCredentials,
}: SessionsPanelProps) {
  return (
    <div className="flex h-full flex-col gap-2">
      <div className="flex items-center gap-1">
        <button
          type="button"
          onClick={onNewBookmark}
          className="flex flex-1 items-center justify-center gap-1 rounded px-2 py-1 text-xs font-medium"
          style={{
            backgroundColor: "var(--wc-accent)",
            color: "var(--wc-accent-fg)",
          }}
        >
          <Plus className="h-3.5 w-3.5" />
          <span>Sessão</span>
        </button>
        <button
          type="button"
          onClick={onOpenLocalShell}
          title="Abrir Shell Local"
          aria-label="Abrir Shell Local"
          className="rounded p-1.5"
          style={{
            backgroundColor: "var(--wc-bg-surface)",
            color: "var(--wc-fg)",
          }}
        >
          <Terminal className="h-3.5 w-3.5" />
        </button>
        <button
          type="button"
          onClick={onOpenCredentials}
          title="Lista de Usuários"
          aria-label="Lista de Usuários"
          className="rounded p-1.5"
          style={{
            backgroundColor: "var(--wc-bg-surface)",
            color: "var(--wc-fg)",
          }}
        >
          <Users className="h-3.5 w-3.5" />
        </button>
      </div>

      {bookmarks.length === 0 ? (
        <div
          className="flex flex-1 flex-col items-center justify-center gap-2 text-center text-xs"
          style={{ color: "var(--wc-fg-muted)" }}
        >
          <Server className="h-6 w-6 opacity-50" />
          <p>Nenhum bookmark cadastrado.</p>
          <p className="text-[11px]">Clique em + Sessão para começar.</p>
        </div>
      ) : (
        <ul className="space-y-1">
          {bookmarks.map((bm) => (
            <li
              key={bm.id}
              tabIndex={0}
              onDoubleClick={() => onConnectBookmark(bm)}
              onKeyDown={(e) => {
                if (e.key === "Enter") {
                  e.preventDefault();
                  onConnectBookmark(bm);
                }
              }}
              className="group flex cursor-pointer items-center justify-between rounded border px-2 py-1.5 text-xs outline-none transition-colors"
              style={{
                backgroundColor: "var(--wc-bg)",
                borderColor: "var(--wc-border)",
              }}
            >
              <div className="min-w-0 flex-1">
                <div className="flex items-center gap-1.5">
                  {bm.protocol === "shell" ? (
                    <Terminal
                      className="h-3.5 w-3.5 shrink-0"
                      style={{ color: "var(--wc-success)" }}
                    />
                  ) : (
                    <Server
                      className="h-3.5 w-3.5 shrink-0"
                      style={{ color: "var(--wc-accent)" }}
                    />
                  )}
                  <span className="truncate font-medium">{bm.name}</span>
                </div>
                <div
                  className="flex items-center gap-1.5 truncate text-[10px]"
                  style={{ color: "var(--wc-fg-muted)" }}
                >
                  <span className="uppercase">{bm.protocol}</span>
                  {bm.protocol !== "shell" && (
                    <span className="truncate font-mono-terminal">
                      {bm.host}:{bm.port}
                    </span>
                  )}
                  {bm.folder && (
                    <span className="inline-flex items-center gap-0.5">
                      <Folder className="h-2.5 w-2.5" />
                      {bm.folder}
                    </span>
                  )}
                </div>
              </div>
              <div className="ml-1 flex shrink-0 items-center gap-0.5 opacity-0 transition-opacity group-hover:opacity-100 group-focus:opacity-100">
                <button
                  type="button"
                  onClick={(e) => {
                    e.stopPropagation();
                    onEditBookmark(bm);
                  }}
                  aria-label={`Editar ${bm.name}`}
                  className="rounded p-1 hover:opacity-80"
                  style={{ color: "var(--wc-fg-muted)" }}
                >
                  <Pencil className="h-3 w-3" />
                </button>
                <button
                  type="button"
                  onClick={(e) => {
                    e.stopPropagation();
                    onDeleteBookmark(bm.id);
                  }}
                  aria-label={`Excluir ${bm.name}`}
                  className="rounded p-1 hover:opacity-80"
                  style={{ color: "var(--wc-error)" }}
                >
                  <Trash2 className="h-3 w-3" />
                </button>
              </div>
            </li>
          ))}
        </ul>
      )}
    </div>
  );
}
