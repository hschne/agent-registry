import { spawnSync } from "node:child_process";

import type { ExtensionAPI } from "@earendil-works/pi-coding-agent";

export default function agentRegistry(pi: ExtensionAPI): void {
  pi.on("session_start", async (_event, ctx) => {
    const sessionId = ctx.sessionManager.getSessionId();
    process.env.AGR_SESSION_ID = sessionId;

    const { code, stderr } = await pi.exec(
      "agr",
      ["register", "--harness", "pi", "--cwd", ctx.cwd, "--", sessionId],
      { timeout: 5000 },
    );
    if (code !== 0)
      console.error(stderr.trim() || `agr exited with status ${code}`);
  });

  pi.on("tool_result", (event, ctx) => {
    if (event.isError) return;

    const text = event.content
      .map((block) => (block.type === "text" ? block.text : ""))
      .join("\n");
    let result: unknown = text;
    if (event.toolName !== "bash") {
      try {
        result = JSON.parse(text);
      } catch (error) {
        if (!(error instanceof SyntaxError)) throw error;
      }
    }

    const observation = spawnSync(
      "agr",
      ["observe", "--", ctx.sessionManager.getSessionId()],
      {
        input: JSON.stringify({
          tool: event.toolName,
          input: event.input,
          result,
        }),
        encoding: "utf8",
        timeout: 5000,
      },
    );
    if (observation.status !== 0) {
      const message =
        observation.error?.message ||
        observation.stderr.trim() ||
        `observe exited with status ${observation.status}`;
      ctx.ui.notify(
        message.startsWith("agr:") ? message : `agr: ${message}`,
        "warning",
      );
      return;
    }
    const changes: { key: string; value: unknown }[] = JSON.parse(
      observation.stdout,
    );
    for (const { key, value } of changes) {
      const display = JSON.stringify(value);
      ctx.ui.notify(
        `agr: ${key} · ${typeof value === "string" ? display.slice(1, -1) : display}`,
        "info",
      );
    }
  });

  pi.on("session_shutdown", () => {
    delete process.env.AGR_SESSION_ID;
  });
}
