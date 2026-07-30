#!/usr/bin/env bash
set -euo pipefail

cd "$(dirname "$0")/.."

rustup target add aarch64-apple-darwin x86_64-apple-darwin
cargo build --release --target aarch64-apple-darwin
cargo build --release --target x86_64-apple-darwin

mkdir -p target/release target/universal-apple-darwin/release dist
lipo -create \
  target/aarch64-apple-darwin/release/corner-pet \
  target/x86_64-apple-darwin/release/corner-pet \
  -output target/universal-apple-darwin/release/corner-pet
cp target/universal-apple-darwin/release/corner-pet target/release/corner-pet

cargo packager \
  --release \
  --formats app,dmg \
  --target universal-apple-darwin

echo "macOS packages are in dist/"
