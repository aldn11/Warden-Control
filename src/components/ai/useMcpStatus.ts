import { useEffect, useState } from "react";
import { invokeOrDevMock } from "../../lib/tauri";

export interface McpServerStatus {
  running: boolean;
  endpoint: string;
}

export function useMcpStatus(enabled: boolean): McpServerStatus {
  const [status, setStatus] = useState<McpServerStatus>({
    running: false,
    endpoint: "",
  });

  useEffect(() => {
    if (!enabled) return;
    let active = true;
    const poll = async () => {
      try {
        const res = await invokeOrDevMock<McpServerStatus>(
          "mcp_get_status",
          {},
          () => ({
            running: true,
            endpoint: "http://127.0.0.1:0/mcp",
          }),
        );
        if (active) {
          setStatus(res);
        }
      } catch {
        // Ignore transient startup status check errors
      }
    };
    void poll();
    return () => {
      active = false;
    };
  }, [enabled]);

  return status;
}
