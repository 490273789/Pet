#!/usr/bin/env bash
set -euo pipefail

cd "$(dirname "$0")/.."

if [[ "$(uname -s)" != "Darwin" ]]; then
  echo "build-all.sh 必须在 macOS 上运行（DMG 需要 macOS 系统打包工具）。" >&2
  exit 1
fi

missing=()
command -v cargo-packager >/dev/null 2>&1 || missing+=("cargo-packager")
command -v cargo-xwin >/dev/null 2>&1 || missing+=("cargo-xwin")
command -v makensis >/dev/null 2>&1 || missing+=("makensis")

if (( ${#missing[@]} > 0 )); then
  echo "缺少构建工具：${missing[*]}" >&2
  echo "请先执行：" >&2
  echo "  cargo install --locked cargo-packager cargo-xwin" >&2
  echo "  brew install makensis" >&2
  exit 1
fi

echo "==> 构建 macOS Universal DMG"
./scripts/build-macos.sh

echo "==> 交叉编译 Windows x64"
rustup target add x86_64-pc-windows-msvc
cargo xwin build --release --target x86_64-pc-windows-msvc

echo "==> 生成 Windows NSIS 安装包"
cargo packager \
  --release \
  --formats nsis \
  --target x86_64-pc-windows-msvc

macos_package="$(find dist -maxdepth 1 -type f -name '*_universal.dmg' -print -quit)"
windows_package="$(find dist -maxdepth 1 -type f -name '*.exe' -print -quit)"

if [[ -z "$macos_package" || -z "$windows_package" ]]; then
  echo "打包完成，但没有找到预期的 DMG 或 EXE。" >&2
  exit 1
fi

mkdir -p installers
cp "$macos_package" installers/Corner-Pet-macOS.dmg
cp "$windows_package" installers/Corner-Pet-Windows.exe

echo
echo "打包完成，只需分发以下两个文件："
echo "  installers/Corner-Pet-macOS.dmg"
echo "  installers/Corner-Pet-Windows.exe"
