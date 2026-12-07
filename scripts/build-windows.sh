#!/usr/bin/env bash
set -euo pipefail

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$ROOT_DIR"

mkdir -p dist

if command -v cargo-xwin >/dev/null 2>&1; then
    echo "Building Windows release binary via cargo-xwin (x86_64-pc-windows-msvc)..."
    cargo xwin build --release --target x86_64-pc-windows-msvc -p tk-ui
    cp target/x86_64-pc-windows-msvc/release/telekinesis.exe dist/telekinesis-windows-x86_64.exe
    echo "Built: dist/telekinesis-windows-x86_64.exe"
elif command -v x86_64-w64-mingw32-gcc >/dev/null 2>&1; then
    echo "cargo-xwin not found; falling back to x86_64-pc-windows-gnu..."
    cargo build --release --target x86_64-pc-windows-gnu -p tk-ui
    cp target/x86_64-pc-windows-gnu/release/telekinesis.exe dist/telekinesis-windows-x86_64.exe
    echo "Built: dist/telekinesis-windows-x86_64.exe"
else
    echo "Error: neither cargo-xwin nor x86_64-w64-mingw32-gcc was found in PATH." >&2
    exit 1
fi
