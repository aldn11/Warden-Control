import type { ProtocolKind } from "../sidebar/types";

export type AiAccessPolicy = "OFF" | "READ_ONLY" | "READ_WRITE_GATED";
export type SessionStatus = "connecting" | "connected" | "disconnected";

export interface ActiveSessionInfo {
  id: string;
  shortId: string;
  bookmarkId: string | null;
  label: string;
  protocol: ProtocolKind;
  host: string;
  port: number;
  status: SessionStatus;
  aiPolicy: AiAccessPolicy;
  aiAllowedRoot?: string | null;
}

export interface SessionTab extends ActiveSessionInfo {
  disconnectReason?: string;
}

export interface TerminalOutputPayload {
  sessionId: string;
  bytes: number[];
}

export interface SessionStatusPayload {
  sessionId: string;
  status: SessionStatus;
  reason?: string | null;
}

export interface SessionPolicyPayload {
  sessionId: string;
  aiPolicy: AiAccessPolicy;
  aiAllowedRoot?: string | null;
}
