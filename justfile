[private]
default:
    @just --list --unsorted

# Build the debug executable
build:
    cargo build

# Build the optimized executable
build-release:
    cargo build --release --locked

# Run the CLI, e.g. just run --help
[positional-arguments]
[unix]
run *args:
    cargo run -- "$@"

# Run the CLI, e.g. just run --help
[positional-arguments]
[windows]
run *args:
    @param($recipe) cargo run -- @args  # Like "$@", @args preserves argument boundaries.

# Format Rust sources in place
fmt:
    cargo fmt

# Run all four required Rust checks
check: fmt-check typecheck clippy test

# Check Rust formatting without writing files
fmt-check:
    cargo fmt --check

# Check all Rust targets
typecheck:
    cargo check --all-targets

# Treat Clippy warnings as errors
clippy:
    cargo clippy --all-targets --all-features -- -D warnings

# Run the Rust tests
test:
    cargo test --all

# Run maintenance and CI script unit tests
test-scripts:
    uv run python -B -m unittest discover -s scripts/tests
    uv run python -B -m unittest discover -s .github/scripts

# Test the installer offline in Windows PowerShell 5.1 and PowerShell 7
[windows]
test-installer: build
    powershell -NoProfile -File .github/scripts/test_windows_installer.ps1 -Executable target/debug/verslot.exe
    pwsh -NoProfile -File .github/scripts/test_windows_installer.ps1 -Executable target/debug/verslot.exe

# Verify installation progress in a native PTY and with redirected stderr
[unix]
test-terminal:
    uv run python -B .github/scripts/check_terminal_progress.py

# Preview the next version and changelog without writing files
release-preview:
    uv run scripts/main.py pre-release --dry-run

# Update Cargo.toml, Cargo.lock and CHANGELOG.md locally
pre-release:
    uv run scripts/main.py pre-release

# Keep this after the recipes so Zed doesn't highlight every command as PowerShell.
[windows]
set shell := ["pwsh", "-NoProfile", "-CommandWithArgs"]
