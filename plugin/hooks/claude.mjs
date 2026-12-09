import { spawnSync } from "node:child_process";
import { appendFileSync, readFileSync } from "node:fs";

try {
  const { session_id: sessionId, cwd } = JSON.parse(readFileSync(0, "utf8"));
  if (typeof sessionId !== "string" || typeof cwd !== "string") {
    throw new Error("SessionStart requires session_id and cwd");
  }

  const envFile = process.env.CLAUDE_ENV_FILE;
  if (envFile) {
    const quotedId = `'${sessionId.replaceAll("'", "'\\''")}'`;
    appendFileSync(envFile, `export AGR_SESSION_ID=${quotedId}\n`);
  }

  const { error } = spawnSync(
    "agr",
    ["register", "--harness", "claude", "--cwd", cwd, "--", sessionId],
    { timeout: 5000, stdio: ["ignore", "ignore", "inherit"] },
  );
  if (error) throw error;
} catch (error) {
  console.error(`agr: ${error.message}`);
}
