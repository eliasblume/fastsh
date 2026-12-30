# AI Agent Setup Guide

`fastsh install --with-rules` sets up the binary, MCP server configs, usage rules, `PreToolUse` enforcement hooks, and a Windows Start Menu shortcut in one step.

---

## 1. Auto-Install & Uninstall

```powershell
# Preview detected agents, config paths, and Start Menu shortcut without editing disk
.\fastsh-windows-x86_64.exe install --dry-run

# Install to %LOCALAPPDATA%\fastsh\fastsh.exe, add Start Menu shortcut, patch MCP configs (.fastsh.bak backups), and enable rules + hooks
.\fastsh-windows-x86_64.exe install --with-rules

# Optional variants: rules without PreToolUse hooks, only specific agents, or built-ins fenced to one repo
.\fastsh-windows-x86_64.exe install --with-rules --no-hooks
.\fastsh-windows-x86_64.exe install --only claude-code,devin --with-rules
.\fastsh-windows-x86_64.exe install --root C:\my\repo --with-rules
.\fastsh-windows-x86_64.exe install --no-copy --with-rules          # keep current exe in place (auto-enabled for Scoop/winget)
.\fastsh-windows-x86_64.exe install --binary C:\tools\fastsh.exe    # register an explicit fastsh binary path
```

Restart your client (or reload MCP servers), then run `fastsh doctor`.

- **Enforced by `--with-rules`:** Writes task-based usage rules for Antigravity (`trigger: always_on`), Claude Code, Codex CLI, ZCode, DSH, Grok, Hermes (`SOUL.md`), OpenCode, Oh-My-Pi, Pi, OpenClaw (`workspace/AGENTS.md`), MiniMax Code, Kimi Code, Copilot CLI (`copilot-instructions.md`), CodeBuddy / WorkBuddy Code (`CODEBUDDY.md`), Qoder CLI, Strata (`data/agent/home/AGENTS.md`), AtomCode (`ATOMCODE.md`), and Crush (`CRUSH.md`), plus `PreToolUse` hooks/guards (`hooks.json`, `settings.json`, `.zcode/cli/config.json`, `fastsh-guard.mjs` + `cordis.patch.yml` for DSH/Strata, `opencode/plugins/fastsh-guard.js` for OpenCode v2, or `extensions/fastsh-guard.ts` for Oh-My-Pi/Pi) calling `fastsh hook <antigravity|claude-code|zcode|atomcode|opencode>` (or in-process guards for DSH/Strata/Oh-My-Pi/Pi) to prevent accidental PowerShell/Bash fallbacks. Rules and hooks are installed only when `fastsh` MCP is detected and configured for that host (`# allow-shell` guidance is emitted only when hooks are enabled), and hooks fail open (`ask` / `{}` / `{"action":"allow"}` / `{"decision":"allow"}`) if `fastsh` MCP is unconfigured, on missing binary, daemons, `FASTSH_DISABLE_HOOK=1`, or commands containing `# allow-shell`.
- **Explicit self-update:** Run `fastsh update --check` to check for a newer GitHub release or `fastsh update` to download, verify against `SHA256SUMS.txt`, and swap in place (never runs automatically; refuses dev/Scoop/winget-managed paths).
- **Clean uninstall:** Removes `fastsh` MCP entries, installed rules, `fastsh` hook entries, and the Start Menu shortcut (`%APPDATA%\Microsoft\Windows\Start Menu\Programs\fastsh.lnk`):
  ```powershell
  fastsh uninstall
  Remove-Item -Recurse -Force -ErrorAction SilentlyContinue "$env:LOCALAPPDATA\fastsh"
  ```

---

## 2. Universal Drop-In Agent Rule

Paste into rules/instructions for Cursor, Windsurf, Codex CLI, Claude Desktop, or Muse so the model uses `run_batch` and zero-spawn built-ins immediately:

```markdown
# Prefer `fastsh` MCP for Local Commands, Parallel Batches & Web Docs

- Default to `fastsh` MCP (`run`, `run_batch`, `session`) over PowerShell/Bash for searches, file counts, log/JSON inspection, multi-step checks, and web docs.
- Batch independent commands in `run_batch` with top-level `cwd` + `cmds: [...]` (or `jobs: [{id, cmd, after: ["prev"]}]` via `$OUT_prev` / `$FILE_prev`). Keep the default `8,800 B` cap unless you need more.
- Use zero-spawn built-ins instead of `python -c`: `rg` (`--counts`, `-N -I`), `fd -H --no-ignore -t f`, `fd ... | xargs wc -l | grep -v ' total$' | sort -rn`, `outline`, `slice a:1-80 b:20-90`, `awk`, `jq`, `sed`, `diff`, `stat`, `du`, `compact`.
- Keep payloads under context budgets: pass `compact: true` for builds/tests/logs/diffs, set explicit `max_output_bytes` (e.g. `4000`–`8000`) on large reads, and narrow reads with `outline --match`, `slice file:a-b`, or `rg --counts`.
- Read web pages in 2 steps: `fetch <url>` for the `L...` map (1-hour cache), then `--query`, `--section`, `--find`, or `--lines A-B` (< 10 ms; `--fresh` bypasses cache).
- Write normal Bash, multi-line if needed (loops, functions, `[[ ]]`, heredocs). What fastsh cannot run itself goes whole to Git Bash, PowerShell (`Get-ChildItem ...`) or cmd before anything executes, or is refused with `shell parse error`. Built-in `ls` omits `total` header lines.
- `rg` numbers lines for you, but prints them plain into a pipe, a variable or a file, so `rg -o x | sort | uniq -c` counts correctly. Add `-n` to keep the numbers.
- Run servers, watchers and any job that may pass 2 minutes via `session(action="start", cmd="...", wait_for="READY"|"port:3000")`, then `read`, `write`, `kill`. To wait for a job to finish: `session(action="read", id="...", wait_for="@exit", timeout_ms=170000)`. "exited <code>" means the process and every helper it started are gone.
- If `fastsh` reports `unsupported flag` for a built-in, use the Windows program of that name with `FASTSH_NO_BUILTIN=<tool>`.
```

---

## 3. Manual Config Locations

Print `<FASTSH_EXE>` first (`$env:LOCALAPPDATA\fastsh\fastsh.exe` — clients do not expand `%LOCALAPPDATA%` inside JSON/TOML):

| Client | MCP Config | Rule Placement |
| --- | --- | --- |
| **Antigravity** | `%USERPROFILE%\.gemini\config\mcp_config.json` *(primary; also updates legacy `.gemini\antigravity\mcp_config.json` when present)* | `%USERPROFILE%\.gemini\config\rules\fastsh.md` + `%USERPROFILE%\.gemini\config\skills\fastsh\SKILL.md` |
| **Claude Code** | `%USERPROFILE%\.claude.json` (`claude mcp add fastsh -- "<FASTSH_EXE>" mcp`) | `%USERPROFILE%\.claude\rules\fastsh.md` or `CLAUDE.md` (`CLAUDE_CONFIG_DIR` moves all of these) |
| **Claude Desktop** | `%APPDATA%\Claude\claude_desktop_config.json` | Project / Custom Instructions |
| **Cursor** | `%USERPROFILE%\.cursor\mcp.json` or `.cursor/mcp.json` | `.cursor/rules/fastsh.mdc` or `AGENTS.md` |
| **Devin** | `%APPDATA%\devin\mcp_config.json` *(Desktop & Devin - Next)* | Project / Custom Instructions |
| **Windsurf** | `%USERPROFILE%\.codeium\windsurf\mcp_config.json` | `.windsurfrules` or `AGENTS.md` |
| **Codex CLI** | `%USERPROFILE%\.codex\config.toml` *(TOML below)* | `%USERPROFILE%\.codex\AGENTS.md` *(written by `--with-rules`)* or workspace `AGENTS.md` |
| **ZCode** | `%USERPROFILE%\.zcode\cli\config.json` *(ZCode JSON below)* | `%USERPROFILE%\.zcode\AGENTS.md` |
| **DSH** | `%USERPROFILE%\.dsh\profiles\{web,tui,headless}\cordis.patch.yml` *(Cordis YAML below)* | `%USERPROFILE%\.dsh\AGENTS.md` |
| **Grok** | `%USERPROFILE%\.grok\config.toml` *(TOML below)* | `%USERPROFILE%\.grok\AGENTS.md` |
| **Hermes** | `%HERMES_HOME%\config.yaml` *(default `%LOCALAPPDATA%\hermes\config.yaml`; YAML below)* | `%HERMES_HOME%\SOUL.md` |
| **OpenCode** | `%XDG_CONFIG_HOME%\opencode\opencode.json` or `opencode.jsonc` *(default `%USERPROFILE%\.config\opencode\...`; JSON below; v2 guard plugin written to `opencode\plugins\fastsh-guard.js`)* | `%XDG_CONFIG_HOME%\opencode\AGENTS.md` |
| **Muse** | `%XDG_CONFIG_HOME%\muse\settings.json` *(default `%USERPROFILE%\.config\muse\settings.json`; typed `stdio` + `schema_version: 1`)* | Project / Custom Instructions |
| **Oh-My-Pi** | `%USERPROFILE%\.omp\agent\mcp.json` *(or `profiles\<OMP_PROFILE>\agent\mcp.json`; typed `stdio` JSON shape)* | `%USERPROFILE%\.omp\agent\AGENTS.md` |
| **Pi** | `%PI_CODING_AGENT_DIR%\mcp.json` *(default `%USERPROFILE%\.pi\agent\mcp.json`; standard JSON shape below)* | `%PI_CODING_AGENT_DIR%\AGENTS.md` |
| **OpenClaw** | `%OPENCLAW_CONFIG_PATH%`, else `%OPENCLAW_STATE_DIR%\openclaw.json` *(default `%USERPROFILE%\.openclaw\openclaw.json`, or `.openclaw-<OPENCLAW_PROFILE>` for a named profile; nested `mcp.servers` JSON below; install clears `"enabled": false`)* | `%OPENCLAW_WORKSPACE_DIR%\AGENTS.md`, else `<state dir>\workspace\AGENTS.md` *(written only when the workspace exists; a custom `agents.defaults.workspace` in `openclaw.json` is not followed)* |
| **MiniMax Code** | `%MINIMAX_DATA_DIR%\mcp.json` *(else `%MAVIS_DATA_DIR%`, else `%USERPROFILE%\.minimax-<MINIMAX_PROFILE>` for a named profile, default `%USERPROFILE%\.minimax\mcp.json`; standard JSON shape below)* | `<data dir>\AGENTS.md` |
| **Kimi Code** | `%KIMI_CODE_HOME%\mcp.json` *(default `%USERPROFILE%\.kimi-code\mcp.json`; standard JSON shape below)* | `%KIMI_CODE_HOME%\AGENTS.md` |
| **Copilot CLI** | `%COPILOT_HOME%\mcp-config.json` *(default `%USERPROFILE%\.copilot\mcp-config.json`; Copilot local JSON below)* | `%COPILOT_HOME%\copilot-instructions.md` |
| **CodeBuddy** *(incl. WorkBuddy Code)* | `%CODEBUDDY_CONFIG_DIR%\.mcp.json` *(default `%USERPROFILE%\.codebuddy\.mcp.json`; an existing deprecated `mcp.json` is updated in place when `.mcp.json` is absent, so it is never shadowed; standard JSON shape below)* | `%CODEBUDDY_CONFIG_DIR%\CODEBUDDY.md` |
| **Qoder CLI** | `%QODER_CONFIG_DIR%\settings.json` *(default `%USERPROFILE%\.qoder\settings.json`; standard JSON shape below)* | `%QODER_CONFIG_DIR%\AGENTS.md` |
| **Strata** | `%STRATA_HOME%\data\agent\home\profiles\web\cordis.patch.yml` *(default `%USERPROFILE%\.strata\...`; embedded DSH `web` profile, Cordis YAML below)* | `%STRATA_HOME%\data\agent\home\AGENTS.md` |
| **AtomCode** | `%ATOMCODE_HOME%\mcp.json` *(default `%USERPROFILE%\.atomcode\mcp.json`; standard JSON shape below; map-based `PreToolUse` hook written to `hooks.json`)* | `%ATOMCODE_HOME%\ATOMCODE.md` |
| **Crush** | `%CRUSH_GLOBAL_CONFIG%\crushrc` *(default `%XDG_CONFIG_HOME%\crush\crushrc`, else `%USERPROFILE%\.config\crush\crushrc`; Bash below)* | `CRUSH.md` in the same directory |

Standard JSON clients (`Antigravity`, `Claude Code`, `Claude Desktop`, `Cursor`, `Devin`, `Windsurf`, `Pi`, `MiniMax Code`, `Kimi Code`, `CodeBuddy`, `Qoder CLI`, `AtomCode`; add `"--root", "C:\\my\\repo"` to `args` to fence built-ins):

```json
{
  "mcpServers": {
    "fastsh": { "command": "<FASTSH_EXE>", "args": ["mcp"] }
  }
}
```

**Antigravity.** fastsh 1.5.0 and 1.6.0 added `"tools": { "run": { "eager": true }, ... }` to this entry. Antigravity App 2.42.0 then hides every fastsh tool. Run `fastsh install` again to remove those flags; other settings in `tools` are kept.

**When the hook blocks a shell command** (Antigravity, Claude Code, ZCode, OpenCode, AtomCode with `--with-rules`):

- The message names the fastsh call that does the same work, including the working directory.
- Adding `# allow-shell` to a command always lets it through.
- The hook blocks nothing while fastsh is out of reach: missing, disabled, its program deleted, the config unreadable, `run` turned off by `disabledTools` / `enabledTools`, any `tools` block in the Antigravity entry, or fastsh switched off or denied in the Claude Code project or settings.

**Files fastsh edits.** Order, comments and formatting outside fastsh's own part stay as they are, and the first change saves `<file>.fastsh.bak`. A reinstall keeps your fastsh arguments, such as `--root`. If a YAML or TOML entry writes them in a way fastsh cannot read completely (anchors, folded text, nested lists), it leaves the file alone and says which line. A file that is not valid JSON is left alone, and `--dry-run` reports the same error with the line to fix.

**Upgrading while agents are running.** `fastsh install` moves the old program aside, so open sessions keep using it until you reload them. If the swap fails, the old program is put back.

**AtomCode on Windows.** Run `fastsh install --only atomcode --with-rules` again to upgrade an older hook. The installer uses Windows PowerShell for executable paths with spaces or special characters. To verify enforcement, run `atomcode hooks test PreToolUse` and check the hook's status and JSON output. AtomCode 5.2.10 can exit successfully even when the hook fails to start.

The installer preserves a user-defined `hooks.fastsh-enforce` and reports the conflict. If `mcpServers.fastsh.disabled` is `true`, installation skips the AtomCode configuration, rules and hooks. An existing fastsh hook lets bash through while MCP is disabled.

Oh-My-Pi (`%USERPROFILE%\.omp\agent\mcp.json`):

```json
{
  "mcpServers": {
    "fastsh": { "type": "stdio", "command": "<FASTSH_EXE>", "args": ["mcp"], "enabled": true }
  }
}
```

Copilot CLI (`%COPILOT_HOME%\mcp-config.json`; `tools` defaults to `["*"]`, and an existing custom `tools` allowlist is kept on re-install):

```json
{
  "mcpServers": {
    "fastsh": { "type": "local", "command": "<FASTSH_EXE>", "args": ["mcp"], "tools": ["*"] }
  }
}
```

OpenClaw (`%OPENCLAW_CONFIG_PATH%` or `%OPENCLAW_STATE_DIR%\openclaw.json`; JSONC comments and trailing commas are preserved, while configs using unquoted keys or single-quoted strings are reported as invalid and left untouched):

```json
{
  "mcp": {
    "servers": {
      "fastsh": { "command": "<FASTSH_EXE>", "args": ["mcp"] }
    }
  }
}
```

Muse (`%XDG_CONFIG_HOME%\muse\settings.json`):

```json
{
  "schema_version": 1,
  "mcpServers": {
    "fastsh": { "type": "stdio", "command": "<FASTSH_EXE>", "args": ["mcp"], "enabled": true }
  }
}
```

OpenCode (`%XDG_CONFIG_HOME%\opencode\opencode.json` / `opencode.jsonc`):

```json
{
  "mcp": {
    "servers": {
      "fastsh": { "type": "local", "command": ["<FASTSH_EXE>", "mcp"] }
    }
  }
}
```

Codex CLI (`~/.codex/config.toml`) & Grok (`~/.grok/config.toml`):

```toml
[mcp_servers.fastsh]
command = '<FASTSH_EXE>'
args = ['mcp']
```

Hermes (`%HERMES_HOME%\config.yaml`):

```yaml
mcp_servers:
  fastsh:
    command: '<FASTSH_EXE>'
    args: ['mcp']
```

ZCode (`~/.zcode/cli/config.json`):

```json
{
  "mcp": {
    "servers": {
      "fastsh": { "type": "stdio", "command": "<FASTSH_EXE>", "args": ["mcp"], "enabled": true }
    }
  }
}
```

DSH (`~/.dsh/profiles/web/cordis.patch.yml`) & Strata (`%STRATA_HOME%\data\agent\home\profiles\web\cordis.patch.yml`):

```yaml
- insert:
    - id: mcp-fastsh
      name: '@deepseek-ai/dsh-mcp-client'
      config:
        serverName: fastsh
        transport: stdio
        command: '<FASTSH_EXE>'
        args:
          - 'mcp'
```

Crush (`%USERPROFILE%\.config\crush\crushrc`; keep the single quotes, because Crush runs this file as Bash):

```bash
mcp add fastsh --command '<FASTSH_EXE>' --args 'mcp'
```

`fastsh install` writes that line between `# fastsh:start` and `# fastsh:end` and changes nothing else in the file. Options of your own go below the block, for example `mcp add fastsh --timeout 60`. Crush joins the arguments of repeated entries, so the installer stops with a message if fastsh is already in `crush.json` or in a `crushrc` line outside the block.

---

## 4. Environment Overrides

### Command preferences

The CLI and MCP server read `%LOCALAPPDATA%\fastsh\config.json` once at startup. All settings are optional. Without a file, timings stay visible, operation names stay unchanged and fastsh closes background helpers after a command. Set `FASTSH_CONFIG` to an absolute path for another profile. An invalid file, unknown key or file over 64 KiB produces a warning on stderr and defaults apply. Restart the MCP server after editing.

```json
{
  "show_timings": false,
  "metric_labels": [
    { "prefix": ["spec-tool"], "label": "suite" },
    { "prefix": ["node", "check.cjs"], "label": "suite" },
    { "prefix": ["pnpm", "exec", "spec-tool"], "label": "suite" },
    { "prefix": ["pnpm", "lint"], "label": "lint" },
    { "prefix": ["oxlint"], "label": "oxlint" },
    { "prefix": ["oxfmt"], "label": "oxfmt" }
  ]
}
```

- `show_timings` controls human-readable run, batch and session timings. Exit codes, timeouts, hints, session status and truncation notices remain visible. JSON output, diagnostics and metrics keep their durations.
- A prefix matches consecutive tokens from the command name after recognized shell wrappers and assignments. Use basenames, with no directory separators. Matching ignores ASCII case, surrounding quotes and common Windows launcher extensions on the executable. The longest prefix wins, then file order. A rule for `node check.cjs` also matches `node ./tools/check.cjs --fast`.
- With labels configured, package managers (pnpm, npm, Yarn and Bun) can use the same rules for `exec` and the command printed at script startup. In this example, `pnpm lint` gets the `oxlint` label when pnpm prints `$ oxlint .`. If output is missing or a wrapper hides the tool, it keeps `lint`. Detection checks only the start of the output available at call time. It never opens project files or records the script text.
- Use a non-sensitive label of 1–20 characters matching `[a-z][a-z0-9._-]*`. Rules add only fixed names to the existing local metrics. They never copy command arguments into labels. Use `FASTSH_NO_METRICS=1` to turn recording off.
- Metrics describe each call. The first matching command in a chain supplies its label. Batches retain up to four operations and attribute the slowest job separately. A session start records the launch, including any initial wait. Later reads keep their own operation name.

### Keeping a local daemon warm

Some tools start a server for later commands. Closing it after the first command can disconnect a concurrent client. To keep a trusted server alive across MCP calls, add `managed_daemons` to your own preferences file.

```json
{
  "managed_daemons": [
    {
      "program": "C:/Projects/*/tools/server.exe",
      "workers": ["C:/Tools/runtime/v*/worker.exe", "C:/Windows/System32/conhost.exe"]
    }
  ]
}
```

Use absolute paths to trusted executables. Choose a dedicated server with its own idle timeout. Avoid listing a general shell or interpreter as the server. Windows sometimes starts a console host for a worker. Include its system path only if needed.

Both `program` and `workers` accept exact paths or a single `*` per directory name. Here `*` matches one project directory and `v*` matches directories such as `v1.2`. Keep at least one fixed directory under a local drive and spell out the executable name. Recursive `**`, `?`, and `..` are unsupported in patterns. Only use a wildcard if you trust every matching installation, including future ones.

Fastsh resolves exact files and fixed parent directories at startup. If any are missing, the rule stays disabled until restart. It checks wildcard directories against running processes without scanning the drive. New projects and tool versions can match immediately. Package links in the remaining path can resolve to a versioned location inside the matching directory.

By default the rule applies only to successful external commands in `run` and `run_batch` after both output pipes close. Exactly one server must remain, with only listed worker images alongside it. The entire job stays under fastsh's control. It ends when the server exits or fastsh closes. Up to eight jobs can stay warm per MCP process.

Some tools start a healthy server even when the command fails, for example when a test assertion fails. Add `"keep_on_exit_codes": [1]` to that server's rule to keep it warm on exit 1 as well. This optional list accepts integers from 0 to 255. Exit 0 is always allowed. The command still reports its original failure. A launcher that stops its own server before returning must also support keeping it alive.

Timeouts, cancellations, unrecognized helpers, CLI invocations, sessions and servers with `--root` or `FASTSH_ROOT` retain their usual cleanup behavior.

### Environment variables

| Env Var | Purpose | Example |
| --- | --- | --- |
| `FASTSH_CONFIG` | Absolute path to user preferences | `C:\config\fastsh.json` |
| `FASTSH_ROOT` | Workspace root fence for built-in FS ops + `cwd` (same as `--root`; not an OS sandbox) | `C:\my\repo` |
| `FASTSH_NO_BUILTIN` | Bypass named built-ins (`awk,jq`) or all (`1`/`*`) to external `PATH` binaries | `awk,jq` |
| `FASTSH_MAX_OUTPUT_BYTES` | Override caps (`16384` `run` / `8800` `run_batch`, `0` disables) | `12000` |
| `FASTSH_FALLBACK_ENCODING` | Fallback encoding for non-UTF-8 files (`rg` / `iconv`, e.g. `cp932`, `utf-16le`) | `cp932` |
| `FASTSH_NO_CACHE` | Disable the 64 MB RAM workspace cache (`1`/`true`/`yes`) | `1` |
| `FASTSH_QUIET` | Suppress interactive CLI `fastsh run` timing footnote on stderr (`1`/`true`/`yes`; pipes/redirects are always clean) | `1` |
| `FASTSH_NO_METRICS` | Disable `%LOCALAPPDATA%\fastsh\metrics.jsonl` recording (any value except `0`/`false`/`no`/`off`) | `1` |
| `FASTSH_METRICS_PATH` | Override local telemetry ledger path | `C:\path\to\metrics.jsonl` |
| `FASTSH_LOCALES_DIR` | Override custom `fastsh ui` JSON locale pack directory (default `%LOCALAPPDATA%\fastsh\locales`) | `C:\path\to\locales` |
| `FASTSH_NO_DOUBLE_CLICK_UI` | Disable 0-arg Explorer double-click `fastsh ui` launch (`1`/`true`/`yes`/`on`) | `1` |
| `FASTSH_DISABLE_HOOK` | Bypass `fastsh hook` / guard enforcement (any value except `0`/`false`/`no`/`off`; or use `# allow-shell`) | `1` |
| `FASTSH_SSRF_ALLOW_CIDRS` | Comma-separated IPv4/IPv6 CIDRs explicitly permitted on direct `fetch` (for corporate intranets; never bypasses `Strict` cross-origin redirects or `websearch --fetch`) | `10.20.0.0/16` |
| `CODEX_HOME` | Override Codex CLI config & `AGENTS.md` directory (supports `~`; default `%USERPROFILE%\.codex`) | `~/.codex` |
| `CLAUDE_CONFIG_DIR` | Override Claude Code config directory for `.claude.json`, `rules\fastsh.md`, and `settings.json` (supports `~`; default `.claude.json` in `%USERPROFILE%`, rules & settings in `%USERPROFILE%\.claude`) | `D:\claude-config` |
| `HERMES_HOME` | Override Hermes agent config directory (supports `~`; default `%LOCALAPPDATA%\hermes`) | `~/.hermes` |
| `XDG_CONFIG_HOME` | Override XDG config root for OpenCode, Muse & Crush (supports `~`; default `%USERPROFILE%\.config`) | `~/.config` |
| `PI_CODING_AGENT_DIR` | Override Pi agent config directory (supports `~`; default `%USERPROFILE%\.pi\agent`) | `~/.pi/agent` |
| `PI_CONFIG_DIR` / `OMP_PROFILE` | Override Oh-My-Pi root dir name (default `.omp`) and active profile (`~/.omp/profiles/<name>/agent`) | `work` |
| `OPENCLAW_STATE_DIR` / `OPENCLAW_HOME` / `OPENCLAW_PROFILE` | OpenClaw state directory: `OPENCLAW_STATE_DIR` wins; otherwise `<OPENCLAW_HOME or %USERPROFILE%>\.openclaw[-<profile>]` (supports `~`) | `~/.openclaw` |
| `OPENCLAW_CONFIG_PATH` / `OPENCLAW_WORKSPACE_DIR` | Override the OpenClaw config file and the workspace holding `AGENTS.md` (config path supports `~`; workspace is used verbatim, like OpenClaw) | `~/.openclaw/openclaw.json` |
| `MINIMAX_DATA_DIR` / `MAVIS_DATA_DIR` / `MINIMAX_PROFILE` | MiniMax Code data directory: `MINIMAX_DATA_DIR` > `MAVIS_DATA_DIR` > `%USERPROFILE%\.minimax-<profile>` > `%USERPROFILE%\.minimax` (supports `~`) | `~/.minimax` |
| `KIMI_CODE_HOME` | Override Kimi Code config & `AGENTS.md` directory (supports `~`; default `%USERPROFILE%\.kimi-code`) | `~/.kimi-code` |
| `COPILOT_HOME` | Override Copilot CLI config & instructions directory (supports `~`; default `%USERPROFILE%\.copilot`) | `~/.copilot` |
| `CODEBUDDY_CONFIG_DIR` | Override CodeBuddy config directory (supports `~`; default `%USERPROFILE%\.codebuddy`) | `~/.codebuddy` |
| `QODER_CONFIG_DIR` | Override Qoder CLI config directory (supports `~`; default `%USERPROFILE%\.qoder`) | `~/.qoder` |
| `STRATA_HOME` | Override Strata data root for embedded DSH config & `AGENTS.md` (supports `~`; default `%USERPROFILE%\.strata`) | `~/.strata` |
| `ATOMCODE_HOME` | Override AtomCode config, `ATOMCODE.md`, and `hooks.json` directory (supports `~`; default `%USERPROFILE%\.atomcode`) | `~/.atomcode` |
| `CRUSH_GLOBAL_CONFIG` | Override the Crush directory holding `crushrc` and `CRUSH.md` (used verbatim, like Crush; default `%USERPROFILE%\.config\crush`) | `D:\crush-config` |
| `BRAVE_API_KEY` / `TAVILY_API_KEY` / `EXA_API_KEY` / `SEARXNG_URL` / `KEENABLE_API_KEY` | Enable `websearch` (first configured wins, in that order; Keenable is last) | `your-api-key` |
| `KEENABLE_KEYLESS` | Explicit opt-in (`1`/`true`) for Keenable's keyless `/v1/search/public` when no key above is set (never a fallback; default Keenable data policy logs queries/results: <https://docs.keenable.ai/data-privacy>) | `1` |

---

## 5. Security Boundaries (`--root`, `fetch` SSRF Policy & Opt-Outs)

1. **`--root` / `FASTSH_ROOT` is a built-in FS fence + `cwd` guardrail, NOT an OS sandbox:**
   - Covers `fastsh` built-in reads, writes, unlinks, shell redirects, globs, recursive `cp`/`rm`, `fetch -o`, and `cwd` (canonicalizing symlinks and NTFS junctions eagerly).
   - External binaries (`git`, `cargo`, `node`, `python`, `powershell`, etc.) still execute under your normal Windows user token with normal process and network access. Do not expose `fastsh mcp` to untrusted prompts or repositories without OS-level isolation (VM, container, or Windows Sandbox).
2. **`fetch` SSRF policy (`LoopbackOnly` vs `Strict`):**
   - **Direct `fetch` (initial hop):** Uses route-first proxy/WinINET resolution (`HTTPS_PROXY`/`HTTP_PROXY`/`NO_PROXY` + Windows WinINET system proxy) and enforces `LoopbackOnly` (`127.0.0.1`, `localhost`, `[::1]`) plus explicit `FASTSH_SSRF_ALLOW_CIDRS` entries while blocking cloud IMDS (`169.254.169.254`), RFC1918 (`10.0.0.0/8`, `172.16.0.0/12`, `192.168.0.0/16`), CGNAT (`100.64.0.0/10`), link-local, multicast/reserved IPv4 & IPv6 (`::ffff:0:0/96`, NAT64, Teredo, 6to4, ULA, site-local, `2001:2::/48`), `.local`/`.internal`/`metadata*` hostnames, and DNS failures (fail-closed in `SsrfSafeResolver`).
   - **Cross-origin redirects & `websearch --fetch`:** Enforce `Strict` mode, blocking loopback (`127.0.0.1`, `localhost`, `[::1]`) as well as all private/IMDS/reserved ranges above.
3. **Built-in opt-outs (`FASTSH_NO_BUILTIN`):**
   - Set `FASTSH_NO_BUILTIN=awk,jq` (comma-separated) or `FASTSH_NO_BUILTIN=1` / `*` to bypass built-in interception and run external `PATH` executables directly when a command requires full GNU/external behavior.
4. **Known differences from Git Bash:**
   - `du` adds up file contents, not the disk blocks they take.
   - `rg` replaces invalid bytes in its output with `U+FFFD`, and `$` matches before `\r\n`.
   - `sed -i` keeps the `\r\n` line endings of a file.
   - `grep -m N -A M` prints `M` lines after the last match even if they match too, as GNU grep does since 3.5. Git for Windows ships 3.0, which stops before them.
   - Shell variables hold text: bytes that are not UTF-8 are replaced, with a warning.
   - `printf` starts with text such as `---` where Bash asks for `--` first. `%a`, `%n` and `%(...)T` need the real Bash.
   - A file that another program rewrites in place at the same size, and still holds open, can be read from the cache until that program flushes or closes it. Appended logs are always read fresh.
