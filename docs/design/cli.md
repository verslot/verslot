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
| Selected version in a list | `current` | Green |

Use sentence case and omit the final period on a heading. Put two spaces
after the symbol and indent continuation lines by three cells. Use the
default foreground for the heading. Keep ordinary success feedback to one
line. Use the tool and resolved version, such as `node@16.20.2`.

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
separate columns by four spaces. In `list`, left-align green `current` labels
under `Status`. Leave the status blank for unselected versions and display
those versions in the default color. Omit the `Status` column from `current`.
Use an informational message for empty terminal results.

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
```

The first command refreshes only the `rust-output` JSON block in the HTML.
Review the diff and reload the page. Commit the updated file with the Rust
change. Ordinary tests and CI compare the embedded snapshots without writing
files. A mismatch reports the mode and scenario.

For a new command scenario, add a matching input to
[`samples`](../../src/terminal/output/snapshots.rs). Keep the design independent
so a renderer regression cannot silently change both sides. Component samples
without a command are design-only.

Fixtures supply fixed messages, versions, error inputs and stream assignments.
The renderer produces colored and uncolored TTY output. Uncolored TTY output
can differ from redirected data. The spinner uses a single unstyled frame.
Use integration tests for command wiring, process exit codes and redirection.
