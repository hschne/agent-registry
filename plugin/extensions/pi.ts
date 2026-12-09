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

  pi.on("session_shutdown", () => {
    delete process.env.AGR_SESSION_ID;
  });
}
