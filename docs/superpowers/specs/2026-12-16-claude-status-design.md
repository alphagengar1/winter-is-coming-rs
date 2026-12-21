# Claude session status in WinterIsComing: design

The full design, with the diagram and review comments, is the Claude Doc
"Claude session status in WinterIsComing: design"
(https://claude.ai/artifact/RamdbqFTppZQGxDqGJBgrg). This file keeps the decisions in the repository.

The cards and the still pet were replaced on 2026-12-19: see `2026-12-19-corner-pet-design.md`.

## Intent

WinterIsComing shows the state of every local Claude Code session, lets the user approve or deny
tool requests from a card, and takes the user to the session that needs attention. It replaces the
parts of Clawd on Desk that the user needs. Sessions run in the Claude desktop app (Code tab) and in
Ghostty. Later seasons replace the look; the status core stays.

## Decisions

- Approach 1 (chosen 2026-12-16): Claude Code `type: "http"` hooks post to a server inside the app
  on `127.0.0.1`. Approach 2 (a helper command) is the fallback if header detection fails.
- Hooks (`SessionStart` dropped in the build: it takes only command hooks): `UserPromptSubmit`, `PermissionRequest`, `PostToolUse`, `Notification`,
  `Stop`, `StopFailure`, `SessionEnd`. Each sends a token header and `TERM_PROGRAM` and
  `CLAUDE_CODE_ENTRYPOINT` through `allowedEnvVars`.
- Connect / Disconnect in Preferences merge into and remove from `~/.claude/settings.json`, with a
  backup first. Only entries whose URL starts with the app's prefix are touched.
- A `PermissionRequest` holds its connection open until a card answer, the connection closing, or
  540 s; then an empty body (Claude Code shows its own prompt).
- Done, question and error cards stay until the user dismisses them, opens the session, or the
  session goes back to work or ends (user ask 2026-12-16). Four cards show at most; the rest wait.
- One card per open permission connection. A card closes on answer, connection close, timeout, or
  `Stop` / `SessionEnd` of its session.
- Ghostty cards get "Answer in terminal": it returns an empty body at once (user choice 2026-12-16).
- Cards off: permission requests get an empty body at once.
- Always allow echoes Claude Code's own `permission_suggestions` entry as `updatedPermissions`.
- Open: Ghostty 1.3+ AppleScript `focus` on the terminal whose `working directory` is the session
  `cwd`; the Claude app is brought to the front (no deep link to one Code session exists).
- Winter look, kept calm (user feedback 2026-12-16): the menu-bar light strand takes the colour of
  the event, also when Christmas Lights are Off: green and gold for done and red for an error (4 s,
  then a fade back), a slow amber breath while a permission request waits, a slow blue breath while
  a question waits. Working shows nothing. Cards are small and still: a dark card, a coloured dot
  and label, the text and plain buttons. The pet is Clawd, Anthropic's character, rendered at
  start from the SVG files of the user's own Clawd on Desk install (no Clawd art in this repo), with
  the app's own pixel Santa cap. Without Clawd on Desk there is no pet. A count beside the menu-bar icon; a "Claude Sessions" menu section; a
  system sound on request and on done; Mute All Sound mutes it.
- Status, cards and the server keep working while snow is paused.
- No code or art from Clawd on Desk (AGPL-3.0 / all rights reserved) in this repo. The app reads
  the Clawd SVGs from the installed app at run time. The app stays MIT.

## Risks to test on the Mac first

1. Do the env headers arrive for desktop and Ghostty sessions?
2. Does an Allow from the hook clear the prompt in the Claude desktop app?
3. When answered in Ghostty first, does Claude Code close the hook connection?
4. Does Ghostty's `working directory` match the hook `cwd`?
5. Does a terminal session wait for the hook before it shows its prompt?

## Future work (not built yet)

Asked for by the user on 2026-12-16, for a later version:

- Expand a card to see what Claude did: its last message in full, and the tools it ran.
- Send a follow-up prompt from the card, without going to the terminal or the Claude app. Hooks
  cannot send a prompt, so this needs a different path (for example the Claude Agent SDK, or
  typing into the Ghostty terminal through AppleScript). Needs its own design.
