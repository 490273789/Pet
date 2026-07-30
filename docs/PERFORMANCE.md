# 性能记录

## 2026-07-30 macOS 基准

测试环境：

- MacBook Pro `Mac14,10`
- Apple M2 Pro，12 核，16 GB 内存
- macOS 26.6（arm64）
- Release 模式 Universal Binary（arm64 + x86_64）
- 默认帅哥组 5 个角色，设置窗口关闭，连续运行 60 秒

结果：

| 状态 | 指标 | 结果 | v1 目标 |
| --- | --- | ---: | ---: |
| 宠物可见 | `ps` RSS | 85,632 KB（83.6 MiB） | ≤ 80 MiB |
| 宠物可见 | `ps` 生命周期平均 CPU | 8.8% | ≤ 2% |
| 宠物隐藏 | `top` 即时 CPU | 0.0% | — |
| 宠物隐藏 | `top` 物理内存 | 52 MiB | — |
| 进程采样 | physical footprint / peak | 53.8 / 73.3 MiB | — |

因此本机的物理内存占用在目标内，`ps` RSS 口径高出目标约 3.6 MiB；可见状态
CPU 尚未达标。Windows 已完成 x64 MSVC 交叉编译检查，但本仓库当前没有可用的
Windows 10/11 实机，因此不填写推测数据。

## 已完成的优化

- 所有宠物窗口共享同一个 `wgpu` 设备和队列。
- 物理状态以 30 Hz 更新，原生窗口提交和精灵切帧以 12 fps 同步。
- 只有物理像素位置变化时才提交窗口坐标。
- 宠物窗口不再把移动/重绘事件交给 egui，消除了 macOS 上的重绘反馈循环。
- 使用线性 framebuffer，关闭不必要的 dithering。
- 中文系统字体按需加载；宠物未呼叫时不加载 CJK 字体。
- 隐藏后事件循环降至 250 ms 唤醒，不执行物理或渲染。

## 后续优化方向

剩余 CPU 主要来自 5 个独立 Metal surface 各自以 12 fps 获取、渲染并呈现。若
正式发布必须严格满足 2%，下一步应共享宠物渲染器和角色包纹理，或在平台层改用
CALayer / Windows layered window 直接切换预上传位图；这会保留每只宠物独立窗口，
同时移除每帧 egui + wgpu 命令编码成本。

## 复测

macOS：

```bash
./scripts/measure-macos.sh
```

Windows PowerShell：

```powershell
./scripts/measure-windows.ps1
```
