import { spawnSync } from "node:child_process";
import { appendFileSync, readFileSync } from "node:fs";

const register = ({ session_id: sessionId, cwd }) => {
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
};

const observe = ({
  session_id: sessionId,
  tool_name: name,
  tool_input: input,
  tool_response: response,
}) => {
  if (response?.isError) return;

  const tool = name === "Bash" ? "bash" : name;
  let result = response;
  if (tool === "bash") {
    result = typeof response === "string" ? response : (response?.stdout ?? "");
  } else {
    const blocks = response?.content ?? response;
    if (Array.isArray(blocks)) {
      result = blocks
        .map((block) => (block.type === "text" ? block.text : ""))
        .join("\n");
    }
    if (typeof result === "string") {
      try {
        result = JSON.parse(result);
      } catch (error) {
        if (!(error instanceof SyntaxError)) throw error;
      }
    }
  }

  const observation = spawnSync("agr", ["observe", "--", sessionId], {
    input: JSON.stringify({ tool, input, result: result ?? null }),
    encoding: "utf8",
    timeout: 5000,
  });
  if (observation.status !== 0) {
    const message =
      observation.error?.message ||
      observation.stderr.trim() ||
      `observe exited with status ${observation.status}`;
    throw new Error(message);
  }
  const messages = JSON.parse(observation.stdout).map(({ key, value }) => {
    const display = JSON.stringify(value);
    return `agr: ${key} · ${typeof value === "string" ? display.slice(1, -1) : display}`;
  });
  if (messages.length)
    console.log(JSON.stringify({ systemMessage: messages.join("\n") }));
};

const event = JSON.parse(readFileSync(0, "utf8"));
try {
  if (event.hook_event_name === "SessionStart") register(event);
  if (event.hook_event_name === "PostToolUse") observe(event);
} catch (error) {
  const message = error.message.startsWith("agr:")
    ? error.message
    : `agr: ${error.message}`;
  if (event.hook_event_name === "PostToolUse") {
    console.log(JSON.stringify({ systemMessage: message }));
  } else {
    console.error(message);
  }
}
