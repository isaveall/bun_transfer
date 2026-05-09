# 文件传输 (File Transfer)

跨平台局域网文件传输工具 — Tauri v2 版。

支持多种协议，自动发现局域网设备，拖拽传输，深色/浅色主题。

## 功能特性

- **多协议传输** — 局域网 TCP、FTP、SFTP、WebDAV、SMB
- **设备自动发现** — UDP 广播扫描局域网设备，自动列出可选目标
- **拖拽传输** — 拖拽文件/文件夹到窗口即可添加
- **目标管理** — 保存和管理多个传输目标，可设为默认
- **深色/浅色主题** — 一键切换，自动记忆偏好
- **macOS Finder 扩展** — Finder 右键 → 传输，直接发送文件
- **Windows 右键菜单** — 右键文件快速传输
- **实时进度** — 传输进度实时显示，支持取消
- **断点续传** — 1MB 以上文件自动支持断点续传

## 快速开始

### 添加文件

| 方式 | 操作 |
|------|------|
| 拖拽到窗口 | 将文件拖拽到应用窗口的拖放区域 |
| 按钮添加 | 点击 "添加文件" 或 "添加文件夹" 按钮 |
| Finder 右键 (macOS) | Finder 中右键文件 → 传输(文件传输) |
| 拖拽到 Dock (macOS) | 将文件拖到 Dock 上的应用图标 |

### 发送文件

1. 从下拉列表选择局域网设备，或通过目标管理添加远程目标
2. 点击 "发送" 按钮
3. 实时查看传输进度

### 管理传输目标

点击齿轮图标打开目标管理窗口，支持添加：

- **🌐 局域网设备** — 自动扫描发现
- **📁 FTP** — 支持主动/被动模式、TLS/SSL
- **🔒 SFTP** — 支持密码和密钥认证
- **☁️ WebDAV** — WebDAV 远程传输
- **🖥️ SMB** — Windows 网络共享

## 下载

前往 [Releases](https://github.com/isaveall/file-transfer/releases) 下载对应平台的安装包。

| 平台 | 安装包 |
|------|--------|
| macOS (Apple Silicon) | `文件传输-2.0.0-arm64.dmg` |
| macOS (Intel) | `文件传输-2.0.0.dmg` |
| Windows (x64) | `文件传输_2.0.0_x64.msi` / `文件传输_2.0.0_x64_zh-CN.msi` |
| Linux (deb) | `文件传输_2.0.0_amd64.deb` |
| Linux (AppImage) | `文件传输_2.0.0_amd64.AppImage` |

## 开发

### 前置依赖

- [Bun](https://bun.sh) — 开发服务器
- [Rust](https://rustup.rs) — Tauri 后端
- Tauri v2 系统依赖 — 参见 [Tauri 文档](https://v2.tauri.app/start/prerequisites/)

### 启动开发

```bash
# 启动前端开发服务器 (http://localhost:1420)
bun run dev

# 启动 Tauri 开发模式
bunx tauri dev

# 构建生产版本
bunx tauri build
```

### macOS Finder 扩展

Finder 扩展是用 Swift 编写的，位于 `finder-extension/` 目录。

```bash
# 构建 Finder 扩展
./build-finder-extension.sh

# 构建应用（含扩展）
bunx tauri build
```

安装后在 `系统设置 → 隐私与安全性 → 扩展 → Finder 扩展` 中启用 "文件传输"。

## 技术栈

| 层 | 技术 |
|----|------|
| 桌面框架 | [Tauri v2](https://v2.tauri.app/) |
| 后端语言 | Rust |
| 前端 | 原生 HTML / CSS / JavaScript (Win11 风格) |
| 开发服务器 | Bun |
| Finder 扩展 | Swift |
| 网络传输 | TCP (自定义协议) + UDP (设备发现) |
| 远程协议 | FTP、SFTP (ssh2)、WebDAV、SMB |

## 端口说明

| 端口 | 用途 |
|------|------|
| 34567 | TCP 文件传输 |
| 34568 | UDP 设备发现 (广播) |
| 34569 | Finder 扩展 IPC (macOS) |

## 项目结构

```
├── src/                    # 前端文件
│   ├── index.html          # 主窗口
│   ├── destinations.html   # 目标管理窗口
│   ├── styles.css          # 全局样式 (Win11 风格，含主题)
│   ├── renderer.js         # 渲染进程逻辑
│   └── destinations.js     # 目标管理逻辑
├── src-tauri/              # Tauri Rust 后端
│   └── src/
│       ├── main.rs         # 入口
│       ├── lib.rs          # 应用初始化
│       ├── commands.rs     # IPC 命令处理
│       ├── tcp_server.rs   # TCP 接收服务器
│       ├── discovery.rs    # UDP 设备发现
│       ├── transfer.rs     # 文件传输核心
│       ├── protocols/      # 协议实现 (FTP/SFTP/WebDAV/SMB)
│       ├── destinations.rs # 目标存储管理
│       ├── security.rs     # 安全工具
│       └── logger.rs       # 日志
├── finder-extension/       # macOS Finder 扩展 (Swift)
├── test/                   # 测试脚本
└── dev-server.js           # Bun 开发服务器
```

## 许可证

MIT License
