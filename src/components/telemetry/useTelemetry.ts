import { useEffect, useState } from "react";
import { safeInvoke, safeListen } from "../../lib/tauri";
import type { SessionTab } from "../terminal/types";
import type { TelemetrySnapshot } from "./types";

export const TELEMETRY_UPDATE_EVENT = "telemetry-update";

export function useTelemetry(activeSession: SessionTab | null) {
  const [snapshots, setSnapshots] = useState<Record<string, TelemetrySnapshot>>(
    {},
  );

  useEffect(() => {
    let active = true;
    let unlisten: (() => void) | undefined;

    void safeListen<TelemetrySnapshot>(TELEMETRY_UPDATE_EVENT, (payload) => {
      if (!active) return;
      setSnapshots((prev) => ({
        ...prev,
        [payload.sessionId]: payload,
      }));
    }).then((fn) => {
      if (!active) {
        fn();
      } else {
        unlisten = fn;
      }
    });

    return () => {
      active = false;
      unlisten?.();
    };
  }, []);

  const sessionId = activeSession?.id ?? null;
  const isSsh =
    activeSession !== null &&
    activeSession.protocol === "ssh" &&
    activeSession.status === "connected";

  useEffect(() => {
    if (!sessionId || !isSsh) {
      return;
    }
    let active = true;
    void safeInvoke<TelemetrySnapshot | null>("telemetry_get_snapshot", {
      sessionId,
    })
      .then((snap) => {
        if (!active || !snap) return;
        setSnapshots((prev) => ({ ...prev, [snap.sessionId]: snap }));
      })
      .catch(() => {
        // Ignore if session closed before snapshot fetch
      });

    return () => {
      active = false;
    };
  }, [sessionId, isSsh]);

  if (!sessionId || !isSsh) {
    return null;
  }

  return snapshots[sessionId] ?? null;
}
