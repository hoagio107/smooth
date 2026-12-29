<!-- REM_GRAPH_START -->
## RemGraph

In an indexed repository, use RemGraph MCP tools first — their `initialize` instructions cover daily lookup, flows, and batch reading (start directly with your lookup; do not spend Turn 1 on status). Use `rg -F -- 'OldName'` for exact literal text, strings, comments, or unindexed files (such as `.prisma`/`.sql`).

If an MCP tool is deferred, load it by name via tool search. When MCP is unavailable, use the CLI (`-p .` for research commands, positional `.` for lifecycle):
- Research: `rem-graph search "<symbol>" -p .`, `rem-graph explore "<question>" -p .`, `rem-graph node "fileA#SymA" "fileB#SymB" -p .` (`--symbols-only` for Markdown/large-file maps).
- Health/recovery (CLI-only sessions, errors, or stale banners only): `rem-graph status .` (run `rem-graph <command> --help` on flag errors).

Do not create, rebuild, or drop `.rem-graph/` unless the user asks or `status` explicitly requires it.
<!-- REM_GRAPH_END -->
