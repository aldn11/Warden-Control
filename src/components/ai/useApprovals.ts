import { useCallback, useEffect, useState } from "react";
import { invokeOrDevMock, safeListen } from "../../lib/tauri";

const APPROVAL_REQUESTED_EVENT = "ai-approval-requested";
const APPROVAL_RESOLVED_EVENT = "ai-approval-resolved";

export interface ApprovalRequest {
  requestId: string;
  sessionId: string;
  sessionShortId: string;
  sessionLabel: string;
  host: string;
  port: number;
  command: string;
  cwd?: string | null;
  reasons: string[];
  requiresSudo: boolean;
}

interface ApprovalResolutionPayload {
  requestId: string;
  sessionId: string;
  outcome: string;
}

export function useApprovals(enabled: boolean) {
  const [pendingApprovals, setPendingApprovals] = useState<ApprovalRequest[]>(
    [],
  );

  useEffect(() => {
    if (!enabled) {
      setPendingApprovals([]);
      return;
    }

    let active = true;
    let unlistenReq: (() => void) | undefined;
    let unlistenRes: (() => void) | undefined;

    void (async () => {
      try {
        const existing = await invokeOrDevMock<ApprovalRequest[]>(
          "ai_list_pending_approvals",
          {},
          () => [],
        );
        if (active) {
          setPendingApprovals(existing);
        }
      } catch {
        // Ignore initial load error if backend not ready
      }

      const stopReq = await safeListen<ApprovalRequest>(
        APPROVAL_REQUESTED_EVENT,
        (payload) => {
          if (!active) return;
          setPendingApprovals((prev) =>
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

      const stopRes = await safeListen<ApprovalResolutionPayload>(
        APPROVAL_RESOLVED_EVENT,
        (payload) => {
          if (!active) return;
          setPendingApprovals((prev) =>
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

  const resolveDecision = useCallback(
    async (
      requestId: string,
      decision:
        | { kind: "approve" }
        | { kind: "edit_and_approve"; editedCommand: string }
        | { kind: "deny"; reason: string | null },
    ) => {
      await invokeOrDevMock<void>(
        "ai_resolve_approval",
        {
          requestId,
          decision,
        },
        () => undefined,
      );
      setPendingApprovals((prev) =>
        prev.filter((item) => item.requestId !== requestId),
      );
    },
    [],
  );

  const approve = useCallback(
    (requestId: string) => resolveDecision(requestId, { kind: "approve" }),
    [resolveDecision],
  );

  const editAndApprove = useCallback(
    (requestId: string, editedCommand: string) =>
      resolveDecision(requestId, {
        kind: "edit_and_approve",
        editedCommand,
      }),
    [resolveDecision],
  );

  const deny = useCallback(
    (requestId: string, reason?: string) =>
      resolveDecision(requestId, {
        kind: "deny",
        reason: reason ?? null,
      }),
    [resolveDecision],
  );

  return {
    pendingApprovals,
    approve,
    editAndApprove,
    deny,
  };
}
