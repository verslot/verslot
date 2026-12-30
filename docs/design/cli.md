# Verslot CLI output

Open [the offline preview](cli-preview.html) in a browser. The design view
shows the agreed terminal style. Current CLI uses embedded snapshots from
the Rust terminal renderer. Compare shows both for the same scenario.
Opening the page runs no commands and requires no server.

## Messages

| Meaning | Marker | Color |
| --- | --- | --- |
| Completed change | ✔ | Green |
| Information or unchanged state | ○ | Cyan |
| Nonfatal warning | ⚠ | Yellow |
| Failed operation | ✘ | Red |
| Effective installed version | Version number | Green |

Use sentence case and omit the final period on a heading. Put two spaces
after the symbol and indent continuation lines by three cells. Use the
default foreground for the heading. Keep ordinary success feedback to one
line. Use the tool and resolved version, such as `node@16.20.2`.

For [project selection](cli-preview.html#use) and [global selection](cli-preview.html#use-global),
show the resolved version and scope, such as `Using node@16.20.2 (project)`.
Use the info symbol when the selection is unchanged.
After removal, report the effective version and source or an empty selection.
If resolution fails, keep the success message and warn on stderr.

For [partial success](cli-preview.html#install-warning), show what succeeded
before describing the outstanding work. Give the known reason, OS error
code and full path on separate, muted lines where available. Avoid guessing
which process holds a file. Leave one blank line before recovery steps.
Write complete sentences without bullets or arrows. Highlight commands in
cyan and keep them readable without color.

## Tables

[List](cli-preview.html#list) and [current](cli-preview.html#current) share
an italic magenta header, cyan tool names and green selected versions.
Indent by three cells, align columns to the widest value or header and
separate columns by four spaces. Both queries are offline and read-only.

`current` shows Tool and Version. Each tool uses its nearest `verslot.toml`
declaration and the highest matching installation, falling back to its global
selection only when undeclared. `current -g` / `--global` skips project lookup.
Unselected tools are omitted. Missing matches fail the query.

`list` / `ls` shows Tool, Version, Source and Requested. Only effective rows
show the absolute declaring file path and original request, or `global` and
the exact version. Show missing requests such as `11 (missing)` in the default
color. Missing requests and unknown tools alone succeed.

Redirected output contains only `tool@version` records for installed versions
(`list`) or resolved selections (`current`). Empty results produce no records.
Use an informational message for successful empty terminal results. In both
modes, preserve successful rows on configuration errors, leaving unresolved
metadata blank. Report failures on stderr and exit 1, including integrity errors.

## Reviewing a change

1. Add or update a fixed example in `scenes` in `cli-preview.html`. Keep its
   fragment stable so links in reviews still work. Add the nearest failure
   or empty state when relevant. Use fictional paths and fixed versions.
2. Compare the design and implementation at 40 and 80 columns in both
   themes and without color. Check long paths, command wrapping and the
   selected marker. For mixed output inspect stdout and stderr separately.
3. When changing Rust, test message text, styling, streams and exit status.
   Preserve redirected output, including plain list and current records.
   A combined preview illustrates intended ordering. Independent streams
   can be interleaved by the caller.
4. Check glyph widths and [progress](cli-preview.html#progress) in a real
   terminal. Browser fonts and static frames cannot verify cursor behavior.

## Refreshing snapshots

Run these commands from the repository root after an intentional change.

```sh
cargo test --lib update_cli_preview -- --ignored
git diff -- docs/design/cli-preview.html
cargo test --lib cli_preview_matches_rust
node --test .github/scripts/test_cli_preview.mjs
```

The first command refreshes only the `rust-output` JSON block in the HTML.
Review the diff and reload the page. Commit the updated file with the Rust
change. Ordinary tests and CI compare the embedded snapshots without writing
files.

The Cargo test compares the Rust renderer with the stored snapshots. The
`cli-preview` CI job runs the page's design and snapshot renderers with Node.js
24, using only built-in modules. It compares text, spacing, style classes and
output streams for Windows and Unix paths at 40 and 80 columns. It also catches
duplicate scenario IDs, missing samples and snapshots the page cannot reach.
Browser layout, fonts and real terminal behavior still need separate checks.

For example, `ansi/download-40/Windows/40/all` identifies the colored compact
download frame with combined output. Open [Install timeline](cli-preview.html#download),
select 40 columns and choose Compare. Fix the side that differs from the
intended behavior before refreshing snapshots.

For a new command scenario, add a matching input to
[`samples`](../../src/terminal/output/snapshots.rs). Keep the design independent
so a renderer regression cannot silently change both sides. Component samples
without a command are design-only.

Fixtures supply fixed messages, versions, error inputs and stream assignments.
The renderer produces colored and uncolored TTY output. Uncolored TTY output
can differ from redirected data. Compare uses fixed progress frames at
14.40 MB of a 24.00 MB sample download. Design supports full playback.
Use integration tests for command wiring, process exit codes and redirection.
