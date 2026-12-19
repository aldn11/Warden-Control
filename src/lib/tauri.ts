import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import { getCurrentWebview, type DragDropEvent } from "@tauri-apps/api/webview";

export type { DragDropEvent };

export function isTauriRuntime(): boolean {
  return (
    typeof window !== "undefined" &&
    ("__TAURI_INTERNALS__" in window || "__TAURI__" in window)
  );
}

export function isDevBrowserMockEnabled(): boolean {
  return import.meta.env.DEV && !isTauriRuntime();
}

export async function invokeOrDevMock<T>(
  command: string,
  args: Record<string, unknown> | undefined,
  devMock: () => T | Promise<T>,
): Promise<T> {
  if (isTauriRuntime()) {
    return invoke<T>(command, args);
  }
  if (isDevBrowserMockEnabled()) {
    return await devMock();
  }
  throw new Error(
    `Tauri IPC bridge unavailable for command "${command}". Run Warden Control as a desktop application.`,
  );
}

export async function safeInvoke<T>(
  command: string,
  args?: Record<string, unknown>,
): Promise<T | null> {
  if (isTauriRuntime()) {
    return invoke<T>(command, args);
  }
  if (isDevBrowserMockEnabled()) {
    return null;
  }
  throw new Error(
    `Tauri IPC bridge unavailable for command "${command}". Run Warden Control as a desktop application.`,
  );
}

export async function safeListen<T>(
  event: string,
  handler: (payload: T) => void,
): Promise<UnlistenFn> {
  if (!isTauriRuntime()) {
    return () => {};
  }
  return listen<T>(event, (ev) => handler(ev.payload));
}

export function subscribeTauriEvent<T>(
  event: string,
  handler: (payload: T) => void,
): () => void {
  let cancelled = false;
  let unlisten: UnlistenFn | null = null;

  void safeListen<T>(event, (payload) => {
    if (!cancelled) {
      handler(payload);
    }
  }).then((fn) => {
    if (cancelled) {
      fn();
    } else {
      unlisten = fn;
    }
  });

  return () => {
    cancelled = true;
    if (unlisten) {
      unlisten();
      unlisten = null;
    }
  };
}

export async function safeOnDragDropEvent(
  handler: (event: DragDropEvent) => void,
): Promise<UnlistenFn> {
  if (!isTauriRuntime()) {
    return () => {};
  }
  return getCurrentWebview().onDragDropEvent((ev) => handler(ev.payload));
}
