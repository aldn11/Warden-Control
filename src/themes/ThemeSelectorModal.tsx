import { Check, Palette, X } from "lucide-react";
import { useEffect } from "react";
import type { ThemeDefinition } from "./tokens";

interface ThemeSelectorModalProps {
  open: boolean;
  selectedThemeId: string;
  omarchyAvailable: boolean;
  builtinThemes: ReadonlyArray<ThemeDefinition>;
  onSelect: (themeId: string) => void;
  onClose: () => void;
}

export function ThemeSelectorModal({
  open,
  selectedThemeId,
  omarchyAvailable,
  builtinThemes,
  onSelect,
  onClose,
}: ThemeSelectorModalProps) {
  useEffect(() => {
    if (!open) {
      return;
    }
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

  return (
    <div
      role="dialog"
      aria-modal="true"
      aria-label="Selecionar tema"
      className="fixed inset-0 z-50 flex items-center justify-center bg-black/60 p-4"
      onClick={onClose}
    >
      <div
        className="w-full max-w-md rounded-lg border p-4 shadow-xl"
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
            <Palette
              className="h-4 w-4"
              style={{ color: "var(--wc-accent)" }}
            />
            <h2 className="text-sm font-semibold">Aparência e Temas</h2>
          </div>
          <button
            type="button"
            onClick={onClose}
            aria-label="Fechar seletor de temas"
            className="rounded p-1 hover:opacity-80"
            style={{ color: "var(--wc-fg-muted)" }}
          >
            <X className="h-4 w-4" />
          </button>
        </div>

        <div className="space-y-1.5">
          <button
            type="button"
            onClick={() => onSelect("omarchy")}
            className="flex w-full items-center justify-between rounded border px-3 py-2 text-left text-xs transition-colors"
            style={{
              backgroundColor:
                selectedThemeId === "omarchy"
                  ? "var(--wc-bg-surface)"
                  : "transparent",
              borderColor:
                selectedThemeId === "omarchy"
                  ? "var(--wc-accent)"
                  : "var(--wc-border)",
            }}
          >
            <div>
              <div className="font-medium">Omarchy Sync</div>
              <div className="text-[11px]" style={{ color: "var(--wc-fg-muted)" }}>
                {omarchyAvailable
                  ? "Sincronizado com ~/.config/omarchy/current/theme/"
                  : "Diretório Omarchy ausente (fallback: Tokyo Night)"}
              </div>
            </div>
            {selectedThemeId === "omarchy" && (
              <Check
                className="h-4 w-4 shrink-0"
                style={{ color: "var(--wc-accent)" }}
              />
            )}
          </button>

          <div
            className="pt-2 text-[11px] font-medium uppercase tracking-wider"
            style={{ color: "var(--wc-fg-muted)" }}
          >
            Temas Embutidos
          </div>

          {builtinThemes.map((theme) => {
            const isSelected = selectedThemeId === theme.id;
            return (
              <button
                key={theme.id}
                type="button"
                onClick={() => onSelect(theme.id)}
                className="flex w-full items-center justify-between rounded border px-3 py-2 text-left text-xs transition-colors"
                style={{
                  backgroundColor: isSelected
                    ? "var(--wc-bg-surface)"
                    : "transparent",
                  borderColor: isSelected
                    ? "var(--wc-accent)"
                    : "var(--wc-border)",
                }}
              >
                <div className="flex items-center gap-2.5">
                  <span className="flex items-center gap-1">
                    <span
                      className="h-3 w-3 rounded-full border"
                      style={{
                        backgroundColor: theme.ui.bg,
                        borderColor: theme.ui.border,
                      }}
                    />
                    <span
                      className="h-3 w-3 rounded-full"
                      style={{ backgroundColor: theme.ui.accent }}
                    />
                    <span
                      className="h-3 w-3 rounded-full"
                      style={{ backgroundColor: theme.ui.success }}
                    />
                  </span>
                  <span className="font-medium">{theme.name}</span>
                </div>
                {isSelected && (
                  <Check
                    className="h-4 w-4 shrink-0"
                    style={{ color: "var(--wc-accent)" }}
                  />
                )}
              </button>
            );
          })}
        </div>
      </div>
    </div>
  );
}
