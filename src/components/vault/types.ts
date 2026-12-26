export interface VaultStatus {
  initialized: boolean;
  unlocked: boolean;
  autoLockMinutes: number | null;
  vaultPath: string;
}

export type CredentialAuthKind =
  | "password"
  | "local_key_path"
  | "imported_key"
  | "ssh_agent";

export const CREDENTIAL_AUTH_LABELS: Record<CredentialAuthKind, string> = {
  password: "Password",
  local_key_path: "Local SSH Key",
  imported_key: "Imported Private Key",
  ssh_agent: "SSH Agent",
};

export interface LocalSshKeyInfo {
  path: string;
  filename: string;
  hasPubKey: boolean;
}

export interface CredentialSummary {
  id: string;
  label: string;
  username: string;
  authKind: CredentialAuthKind;
  keyPath: string | null;
  hasSecret: boolean;
  hasPassphrase: boolean;
  createdAt: string;
  updatedAt: string;
}

export interface CredentialInput {
  label: string;
  username: string;
  authKind: CredentialAuthKind;
  password?: string;
  keyPath?: string;
  privateKeyPem?: string;
  passphrase?: string;
}
