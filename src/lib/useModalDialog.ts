import { useEffect, useRef, type RefObject } from "react";

interface UseModalDialogOptions {
  open: boolean;
  onEscape: () => void;
  escapeEnabled?: boolean;
  initialFocusRef?: RefObject<HTMLElement | null>;
}

/**
 * Shared modal keyboard and focus lifecycle hook for Hyprland/WebKitGTK.
 *
 * - Captures `document.activeElement` on open and restores focus on close.
 * - Moves initial focus to `initialFocusRef` when opened.
 * - Binds `Escape` globally on `window` so dismissal works reliably even when
 *   focus is outside form inputs or on WebKitGTK/xterm surfaces.
 */
export function useModalDialog({
  open,
  onEscape,
  escapeEnabled = true,
  initialFocusRef,
}: UseModalDialogOptions): void {
  const previousFocusRef = useRef<HTMLElement | null>(null);
  const onEscapeRef = useRef(onEscape);

  useEffect(() => {
    onEscapeRef.current = onEscape;
  }, [onEscape]);

  useEffect(() => {
    if (!open) {
      if (previousFocusRef.current) {
        previousFocusRef.current.focus();
        previousFocusRef.current = null;
      }
      return;
    }

    if (
      !previousFocusRef.current &&
      document.activeElement instanceof HTMLElement
    ) {
      previousFocusRef.current = document.activeElement;
    }

    initialFocusRef?.current?.focus();

    return () => {
      if (previousFocusRef.current) {
        previousFocusRef.current.focus();
        previousFocusRef.current = null;
      }
    };
  }, [open, initialFocusRef]);

  useEffect(() => {
    if (!open || !escapeEnabled) {
      return;
    }

    const handleKeyDown = (event: KeyboardEvent) => {
      if (event.key === "Escape") {
        event.preventDefault();
        onEscapeRef.current();
      }
    };

    window.addEventListener("keydown", handleKeyDown);
    return () => window.removeEventListener("keydown", handleKeyDown);
  }, [open, escapeEnabled]);
}
