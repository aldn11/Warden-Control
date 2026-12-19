import { useCallback, useEffect, useState } from "react";
import { invokeOrDevMock, safeListen } from "../../lib/tauri";

const SUDO_PROMPT_REQUESTED_EVENT = "ai-sudo-prompt-requested";
const SUDO_PROMPT_RESOLVED_EVENT = "ai-sudo-prompt-resolved";

export interface SudoPromptRequest {
  requestId: string;
  sessionId: string;
  sessionShortId: string;
  sessionLabel: string;
  host: string;
  port: number;
  command: string;
}

interface SudoPromptResolutionPayload {
  requestId: string;
  sessionId: string;
  outcome: string;
}

export function useSudoPrompts(enabled: boolean) {
  const [pendingPrompts, setPendingPrompts] = useState<SudoPromptRequest[]>([]);

  useEffect(() => {
    if (!enabled) {
      setPendingPrompts([]);
      return;
    }

    let active = true;
    let unlistenReq: (() => void) | undefined;
    let unlistenRes: (() => void) | undefined;

    void (async () => {
      try {
        const existing = await invokeOrDevMock<SudoPromptRequest[]>(
          "ai_list_pending_sudo_prompts",
          {},
          () => [],
        );
        if (active) {
          setPendingPrompts(existing);
        }
      } catch {
        // Ignore transient initial load error
      }

      const stopReq = await safeListen<SudoPromptRequest>(
        SUDO_PROMPT_REQUESTED_EVENT,
        (payload) => {
          if (!active) return;
          setPendingPrompts((prev) =>
            prev.some((item) => item.requestId === payload.requestId)
              ? prev
              : [...prev, payload],
          );
        },
      );
      if (!active) {
        stopReq();
        return;
      }
      unlistenReq = stopReq;

      const stopRes = await safeListen<SudoPromptResolutionPayload>(
        SUDO_PROMPT_RESOLVED_EVENT,
        (payload) => {
          if (!active) return;
          setPendingPrompts((prev) =>
            prev.filter((item) => item.requestId !== payload.requestId),
          );
        },
      );
      if (!active) {
        stopRes();
        return;
      }
      unlistenRes = stopRes;
    })();

    return () => {
      active = false;
      unlistenReq?.();
      unlistenRes?.();
    };
  }, [enabled]);

  const submitPassword = useCallback(
    async (requestId: string, password: string) => {
      await invokeOrDevMock<void>(
        "ai_resolve_sudo_prompt",
        {
          input: {
            requestId,
            cancelled: false,
            password,
          },
        },
        () => undefined,
      );
      setPendingPrompts((prev) =>
        prev.filter((item) => item.requestId !== requestId),
      );
    },
    [],
  );

  const cancelPrompt = useCallback(async (requestId: string) => {
    await invokeOrDevMock<void>(
      "ai_resolve_sudo_prompt",
      {
        input: {
          requestId,
          cancelled: true,
          password: null,
        },
      },
      () => undefined,
    );
    setPendingPrompts((prev) =>
      prev.filter((item) => item.requestId !== requestId),
    );
  }, []);

  return {
    pendingPrompts,
    submitPassword,
    cancelPrompt,
  };
}
