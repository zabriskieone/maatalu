#!/usr/bin/env bash
# Builds the Apple Intelligence helper and puts it where the Mac app bundle expects it.
# Needs Xcode 26 (the macOS 26 SDK). Run once before `npm run tauri dev` or `npx tauri build` on a Mac.
set -euo pipefail
cd "$(dirname "$0")/../apple-ai"
swift build -c release --arch arm64
BIN="$(swift build -c release --arch arm64 --show-bin-path)/maatalu-apple-ai"
mkdir -p ../src-tauri/binaries
cp "$BIN" ../src-tauri/binaries/maatalu-apple-ai-aarch64-apple-darwin
"$BIN" --check || true
echo "Helper ready: src-tauri/binaries/maatalu-apple-ai-aarch64-apple-darwin"
