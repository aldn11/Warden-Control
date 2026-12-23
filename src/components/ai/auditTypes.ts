export type AuditClassification =
  | "SAFE_READ"
  | "REQUIRES_APPROVAL"
  | "PARSE_ERROR";

export type AuditDecision =
  | "AUTO_ALLOWED"
  | "APPROVED"
  | "EDITED_AND_APPROVED"
  | "DENIED"
  | "POLICY_BLOCKED"
  | "CANCELLED"
  | "SUDO_CANCELLED"
  | "ERROR";

export interface AuditLogEntry {
  id: string;
  timestamp: string;
  sessionId: string;
  sessionShortId: string;
  sessionLabel: string;
  host: string;
  port: number;
  command: string;
  executedCommand: string | null;
  cwd: string | null;
  classification: AuditClassification;
  decision: AuditDecision;
  exitCode: number | null;
  detail: string | null;
}

export interface AuditLogFilter {
  sessionId?: string;
  host?: string;
  decision?: AuditDecision;
  classification?: AuditClassification;
  search?: string;
  limit?: number;
}

export interface AuditClearScope {
  sessionId?: string;
  host?: string;
}

export type AuditTargetFilter =
  | { kind: "all" }
  | { kind: "session"; sessionId: string }
  | { kind: "host"; host: string };
