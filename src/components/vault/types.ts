export interface VaultStatus {
  initialized: boolean;
  unlocked: boolean;
  autoLockMinutes: number | null;
  vaultPath: string;
}

export type CredentialAuthKind = "password" | "local_key_path" | "imported_key";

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
