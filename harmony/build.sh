#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")"
: "${DEVECO_SDK_HOME:?Set the HarmonyOS SDK directory}"
node ../scripts/package/fonts.mjs --harmony
node prepare-brotli.mjs
out=entry/libs/arm64-v8a
mkdir -p "$out" entry/src/main/resources/rawfile
cargo build --locked --manifest-path core/Cargo.toml --target aarch64-unknown-linux-ohos --release
cp "${CARGO_TARGET_DIR:-core/target}/aarch64-unknown-linux-ohos/release/libappcore.a" "$out/"
cp ../plugins/catalog.tsv ../LICENSE core/THIRD-PARTY.txt entry/src/main/resources/rawfile/
ohpm install
hvigorw --mode module -p product=default -p module=entry@default -p buildMode=release assembleHap --no-daemon
