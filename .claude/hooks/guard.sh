#!/usr/bin/env bash
# PreToolUse hook: blocks git writes, GitHub writes, uploads, and edits inside .git/.
# This is a safety net for the rules in ~/.claude/CLAUDE.md, not a sandbox: it matches
# command text and can be fooled. Exit 2 blocks the call and shows stderr to Claude.
set -uo pipefail

input=$(cat)
tool=$(jq -r '.tool_name // ""' <<<"$input")

block() {
    echo "Blocked by .claude/hooks/guard.sh: $1" >&2
    echo "Git is read-only and nothing may be uploaded. Leave this to the user." >&2
    exit 2
}

if [[ "$tool" != "Bash" ]]; then
    path=$(jq -r '.tool_input.file_path // .tool_input.notebook_path // ""' <<<"$input")
    [[ "$path" == */.git/* || "$path" == .git/* ]] && block "editing files inside .git/"
    exit 0
fi

cmd=$(jq -r '.tool_input.command // ""' <<<"$input")
# A word boundary that also treats ; | & ( ` and newlines as separators.
B='(^|[;&|(`[:space:]])'

git_write='(add|rm|mv|commit|commit-tree|push|pull|fetch|clone|merge|rebase|cherry-pick|revert|reset|restore|checkout|switch|stash|tag|init|remote|config|am|apply|clean|gc|prune|worktree|submodule|notes|filter-branch|filter-repo|replace|bisect|update-ref|update-index|symbolic-ref|reflog[[:space:]]+(delete|expire))'
if grep -qE "${B}git([[:space:]]+-[cC][[:space:]]+[^[:space:]]+|[[:space:]]+--[a-z-]+(=[^[:space:]]+)?)*[[:space:]]+${git_write}([[:space:]]|$)" <<<"$cmd"; then
    block "git command that changes the repository"
fi
if grep -qE "${B}git([[:space:]]+-C[[:space:]]+[^[:space:]]+)*[[:space:]]+branch[[:space:]]+(-[dDmMcCf]|--(delete|move|copy|force|set-upstream|unset-upstream|edit-description)|[^-[:space:]])" <<<"$cmd"; then
    block "git branch that creates, deletes or renames a branch"
fi
grep -qE "(>|tee[[:space:]]+(-a[[:space:]]+)?)[[:space:]]*[^[:space:]]*\.git/" <<<"$cmd" && block "writing inside .git/"

if grep -qE "${B}gh[[:space:]]+" <<<"$cmd" &&
   ! grep -qE "${B}gh[[:space:]]+(pr|issue|run|repo|release)[[:space:]]+(view|list|status|diff|checks)([[:space:]]|$)" <<<"$cmd"; then
    block "gh command that is not a read-only view/list/status/diff/checks"
fi

if grep -qE "${B}curl[[:space:]]" <<<"$cmd" &&
   grep -qE "[[:space:]](-d|--data[a-z-]*|-F|--form[a-z-]*|-T|--upload-file|--json|-X[[:space:]]*(POST|PUT|PATCH|DELETE)|--request[[:space:]=]+(POST|PUT|PATCH|DELETE))([[:space:]=]|$)" <<<"$cmd"; then
    block "curl that sends data"
fi
grep -qE "${B}wget[[:space:]].*--(post|body|method)" <<<"$cmd" && block "wget that sends data"
grep -qE "${B}(scp|sftp|ftp|nc|ncat|socat|telnet)[[:space:]]" <<<"$cmd" && block "file transfer or raw network tool"
grep -qE "${B}rsync[[:space:]].*[^[:space:]]+:" <<<"$cmd" && block "rsync to a remote host"
grep -qE "${B}(npm|pnpm|yarn)[[:space:]]+publish|${B}cargo[[:space:]]+(publish|owner|yank)|${B}twine[[:space:]]+upload|${B}gem[[:space:]]+push|${B}(docker|podman)[[:space:]]+push" <<<"$cmd" &&
    block "publishing a package or image"

exit 0
