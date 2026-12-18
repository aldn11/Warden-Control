import {
  Circle,
  Pencil,
  Play,
  Plus,
  Square,
  Trash2,
  X,
} from "lucide-react";
import type { MacroRecord } from "./macroTypes";

interface MacrosPanelProps {
  macros: ReadonlyArray<MacroRecord>;
  isRecording: boolean;
  recordedLength: number;
  hasActiveSession: boolean;
  notice: string | null;
  onNewMacro: () => void;
  onEditMacro: (macro: MacroRecord) => void;
  onDeleteMacro: (id: string) => void;
  onExecuteMacro: (macro: MacroRecord) => void;
  onStartRecording: () => void;
  onStopRecording: () => void;
  onClearNotice: () => void;
}

export function MacrosPanel({
  macros,
  isRecording,
  recordedLength,
  hasActiveSession,
  notice,
  onNewMacro,
  onEditMacro,
  onDeleteMacro,
  onExecuteMacro,
  onStartRecording,
  onStopRecording,
  onClearNotice,
}: MacrosPanelProps) {
  return (
    <div className="flex h-full flex-col gap-2">
      <div className="flex items-center justify-between gap-1">
        <button
          type="button"
          onClick={onNewMacro}
          className="flex items-center gap-1 rounded px-2 py-1 text-xs font-semibold"
          style={{
            backgroundColor: "var(--wc-accent)",
            color: "var(--wc-accent-fg)",
          }}
        >
          <Plus className="h-3.5 w-3.5" />
          <span>New Macro</span>
        </button>

        {isRecording ? (
          <button
            type="button"
            onClick={onStopRecording}
            aria-label="Stop recording macro"
            className="flex items-center gap-1 rounded px-2 py-1 text-xs font-semibold"
            style={{
              backgroundColor: "var(--wc-error)",
              color: "var(--wc-accent-fg)",
            }}
          >
            <Square className="h-3 w-3" />
            <span>Stop ({recordedLength})</span>
          </button>
        ) : (
          <button
            type="button"
            onClick={onStartRecording}
            disabled={!hasActiveSession}
            title={
              hasActiveSession
                ? "Record keystrokes typed in the active terminal"
                : "Open a terminal tab to record a macro"
            }
            aria-label="Record macro"
            className="flex items-center gap-1 rounded border px-2 py-1 text-xs disabled:opacity-40"
            style={{
              borderColor: "var(--wc-border)",
              color: "var(--wc-fg)",
            }}
          >
            <Circle
              className="h-3 w-3 fill-current"
              style={{ color: "var(--wc-error)" }}
            />
            <span>Record</span>
          </button>
        )}
      </div>

      {isRecording && (
        <div
          role="status"
          className="rounded border px-2 py-1.5 text-[11px]"
          style={{
            backgroundColor: "var(--wc-bg-surface)",
            borderColor: "var(--wc-error)",
            color: "var(--wc-fg)",
          }}
        >
          Recording active terminal input... Type commands and click{" "}
          <strong>Stop</strong> to save.
        </div>
      )}

      {notice && (
        <div
          role="status"
          className="flex items-center justify-between rounded border px-2 py-1 text-[11px]"
          style={{
            backgroundColor: "var(--wc-bg-surface)",
            borderColor: "var(--wc-border)",
            color: "var(--wc-success)",
          }}
        >
          <span className="truncate">{notice}</span>
          <button
            type="button"
            onClick={onClearNotice}
            aria-label="Dismiss macro notice"
          >
            <X className="h-3 w-3" />
          </button>
        </div>
      )}

      {macros.length === 0 ? (
        <div
          className="flex flex-1 flex-col items-center justify-center gap-2 p-4 text-center text-xs"
          style={{ color: "var(--wc-fg-muted)" }}
        >
          <Play className="h-6 w-6 opacity-50" />
          <p>No macros saved yet. Create one manually or record from a terminal.</p>
        </div>
      ) : (
        <ul className="min-h-0 flex-1 space-y-1 overflow-y-auto">
          {macros.map((macro) => (
            <li
              key={macro.id}
              onDoubleClick={() => onExecuteMacro(macro)}
              title="Double-click to run in active terminal"
              className="group flex cursor-pointer items-center justify-between gap-1 rounded border px-2 py-1.5 text-xs transition-colors"
              style={{
                backgroundColor: "var(--wc-bg)",
                borderColor: "var(--wc-border)",
              }}
            >
              <div className="min-w-0 flex-1">
                <div className="flex items-center gap-1.5">
                  <span className="truncate font-medium">{macro.name}</span>
                  {macro.shortcut && (
                    <kbd
                      className="shrink-0 rounded px-1 py-0.5 font-mono text-[10px]"
                      style={{
                        backgroundColor: "var(--wc-bg-surface)",
                        color: "var(--wc-accent)",
                      }}
                    >
                      {macro.shortcut}
                    </kbd>
                  )}
                </div>
                <div
                  className="truncate font-mono text-[10px]"
                  style={{ color: "var(--wc-fg-muted)" }}
                >
                  {macro.sequence.replace(/\r?\n/g, " ↵ ")}
                </div>
              </div>

              <div className="flex shrink-0 items-center gap-0.5 opacity-80 group-hover:opacity-100">
                <button
                  type="button"
                  onClick={(e) => {
                    e.stopPropagation();
                    onExecuteMacro(macro);
                  }}
                  title={`Run ${macro.name}`}
                  aria-label={`Run ${macro.name}`}
                  className="rounded p-1 hover:opacity-80"
                  style={{ color: "var(--wc-success)" }}
                >
                  <Play className="h-3 w-3" />
                </button>
                <button
                  type="button"
                  onClick={(e) => {
                    e.stopPropagation();
                    onEditMacro(macro);
                  }}
                  title={`Edit ${macro.name}`}
                  aria-label={`Edit ${macro.name}`}
                  className="rounded p-1 hover:opacity-80"
                  style={{ color: "var(--wc-fg-muted)" }}
                >
                  <Pencil className="h-3 w-3" />
                </button>
                <button
                  type="button"
                  onClick={(e) => {
                    e.stopPropagation();
                    onDeleteMacro(macro.id);
                  }}
                  title={`Delete ${macro.name}`}
                  aria-label={`Delete ${macro.name}`}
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
