# 角落宠物 / Corner Pet

一个轻量、离线、原生的 macOS / Windows 桌面宠物。角色会在所选显示器的角落区域随机爬行或走动。

![原创角色母版](assets/character-pack.png)

## 功能

- 四个角色包：5 个帅哥、5 个美女、3 只猫、3 条狗
- 支持主/副显示器、四个角落以及活动区域宽高
- 右键宠物或系统托盘：叫、隐藏/显示、设置、退出
- 叫声文字气泡和系统 TTS，默认内容为“爸爸”；点击“叫”时所有宠物同时呼叫
- 配置自动保存，损坏配置会备份后恢复默认值
- 无账号、网络、遥测、自动更新和开机自启

## 技术结构

- Rust 2024，最低 Rust 1.92
- `winit 0.30` 管理多原生窗口和显示器
- `wgpu 29` 使用 Metal / D3D12 渲染透明窗口
- `egui 0.35` 绘制精灵、气泡和设置界面
- `tray-icon 0.24` + `muda 0.19` 提供原生托盘及右键菜单
- `tts-rs 0.26` 调用 macOS / Windows 系统语音

每只宠物使用一个 128×152 逻辑像素的小透明窗口，所有窗口共享同一个 GPU
设备。设置窗口关闭时不再持有窗口表面。

## 开发运行

macOS 需要 12 或更高版本；Windows 需要 Windows 10/11 x64。

```bash
cargo run
```

可用 `RUST_LOG=corner_pet=debug cargo run` 查看诊断日志。

配置文件位置：

- macOS：`~/Library/Application Support/com.cornerpet.Corner-Pet/settings.json`
- Windows：`%APPDATA%\cornerpet\Corner Pet\config\settings.json`（实际路径由系统应用数据目录决定）

## 测试

```bash
cargo fmt --all -- --check
cargo clippy --all-targets --all-features -- -D warnings
cargo test
cargo check --release
cargo check --target x86_64-pc-windows-msvc
```

测试覆盖配置校验和恢复、四角与负坐标换算、DPI 缩放、角色数量、活动边界、
随机移动、全体呼叫以及连续呼叫计时重置。

## 生成角色图集

项目已提交可直接使用的 16 个透明 PNG 图集。若修改了
`assets/character-pack.png`，可用带 Pillow 的 Python 重新生成：

```bash
python3 tools/generate_sprites.py
```

每个角色图集为 4×3 帧、每帧 96×96：移动 8 帧、待机 2 帧、呼叫 2 帧。

## 打包

先安装打包器：

```bash
cargo install cargo-packager --locked
```

### 一条命令同时生成 macOS 和 Windows 安装包

在 macOS 上首次使用时安装交叉编译及 NSIS 工具：

```bash
cargo install --locked cargo-xwin
brew install makensis
```

之后只需执行：

```bash
./scripts/build-all.sh
```

最终只需分发：

- `installers/Corner-Pet-macOS.dmg`
- `installers/Corner-Pet-Windows.exe`

脚本在 macOS 上原生构建 Universal DMG，并通过 `cargo-xwin` 交叉编译 Windows
MSVC x64 程序，再使用 `makensis` 生成 NSIS 安装器。

### 分平台打包

macOS：

```bash
./scripts/build-macos.sh
```

Windows PowerShell：

```powershell
./scripts/build-windows.ps1
```

输出位于 `dist/`。macOS 脚本生成 Intel + Apple Silicon 通用二进制，并打包
`.app`/`.dmg`；Windows 脚本生成 NSIS `.exe`。

当前配置不包含代码签名。macOS Gatekeeper 或 Windows SmartScreen 可能提示未知开发者；
正式分发前需添加 Apple Developer ID、notarization 和 Windows 代码签名证书。

## 性能验收

以 Release 构建、帅哥组 5 个角色、设置窗口关闭、运行 60 秒为基准：

- 目标 RSS ≤ 80 MB
- 目标平均 CPU ≤ 2%

可在 macOS 执行 `./scripts/measure-macos.sh`，Windows 执行
`./scripts/measure-windows.ps1`。GPU 驱动的独立显存统计不计入进程 RSS。

2026-07-30 在 Apple M2 Pro（16 GB）上的 60 秒实测为：可见状态 RSS
83.6 MiB、平均 CPU 8.8%；隐藏状态即时 CPU 0.0%、物理内存约 52 MiB。
RSS 已接近目标，但可见状态 CPU 尚未达到 2% 目标。完整环境、测量口径、已完成
优化和后续方向见 [docs/PERFORMANCE.md](docs/PERFORMANCE.md)。

## 素材

角色为本项目生成的原创卡通素材。完整说明见
[assets/LICENSE-ASSETS.md](assets/LICENSE-ASSETS.md)。
