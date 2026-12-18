export type ProtocolKind =
  | "ssh"
  | "sftp"
  | "shell"
  | "mosh"
  | "serial"
  | "rdp"
  | "vnc"
  | "xdmcp"
  | "file"
  | "browser";

export interface ProtocolMetadata {
  id: ProtocolKind;
  name: string;
  defaultPort: number | null;
  requiresHost: boolean;
  availableInV1: boolean;
  description: string;
}

export interface SessionBookmark {
  id: string;
  name: string;
  folder: string | null;
  protocol: ProtocolKind;
  host: string;
  port: number;
  credentialId: string | null;
  createdAt: string;
  updatedAt: string;
}

export interface BookmarkInput {
  name: string;
  folder?: string;
  protocol: ProtocolKind;
  host: string;
  port: number;
  credentialId?: string;
}

export const DEFAULT_PROTOCOL_CATALOG: ReadonlyArray<ProtocolMetadata> = [
  {
    id: "ssh",
    name: "SSH",
    defaultPort: 22,
    requiresHost: true,
    availableInV1: true,
    description: "Terminal remoto seguro via SSH",
  },
  {
    id: "sftp",
    name: "SFTP",
    defaultPort: 22,
    requiresHost: true,
    availableInV1: true,
    description: "Transferência segura de arquivos remotos",
  },
  {
    id: "shell",
    name: "Shell",
    defaultPort: null,
    requiresHost: false,
    availableInV1: true,
    description: "Terminal local embutido do sistema",
  },
  {
    id: "mosh",
    name: "Mosh",
    defaultPort: 60000,
    requiresHost: true,
    availableInV1: false,
    description: "Mobile Shell (V2)",
  },
  {
    id: "serial",
    name: "Serial",
    defaultPort: null,
    requiresHost: false,
    availableInV1: false,
    description: "Console serial UART/USB (V2)",
  },
  {
    id: "rdp",
    name: "RDP",
    defaultPort: 3389,
    requiresHost: true,
    availableInV1: false,
    description: "Remote Desktop Protocol (V2)",
  },
  {
    id: "vnc",
    name: "VNC",
    defaultPort: 5900,
    requiresHost: true,
    availableInV1: false,
    description: "Virtual Network Computing (V2)",
  },
  {
    id: "xdmcp",
    name: "XDMCP",
    defaultPort: 177,
    requiresHost: true,
    availableInV1: false,
    description: "X Display Manager Control Protocol (V2)",
  },
  {
    id: "file",
    name: "File",
    defaultPort: null,
    requiresHost: false,
    availableInV1: false,
    description: "Explorador de arquivos local (V2)",
  },
  {
    id: "browser",
    name: "Browser",
    defaultPort: 443,
    requiresHost: true,
    availableInV1: false,
    description: "Sessão Web embutida (V2)",
  },
];
