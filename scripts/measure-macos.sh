#!/usr/bin/env bash
set -euo pipefail

cd "$(dirname "$0")/.."
cargo build --release

target/release/corner-pet &
pet_pid=$!
trap 'kill "$pet_pid" 2>/dev/null || true' EXIT

sleep 60
rss_kb="$(ps -o rss= -p "$pet_pid" | tr -d ' ')"
cpu_percent="$(ps -o %cpu= -p "$pet_pid" | tr -d ' ')"

echo "RSS: $((rss_kb / 1024)) MB"
echo "CPU: ${cpu_percent}%"

