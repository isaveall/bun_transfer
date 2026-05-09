# 📦 文件传输 v1.0.1 - 安装指南

## 🎉 已生成的DMG文件

- `文件传输-1.0.1.dmg` - Intel Mac (x64)
- `文件传输-1.0.1-arm64.dmg` - Apple Silicon (M1/M2)

## 📋 安装步骤

### 第一步：安装应用

1. 双击下载的 `.dmg` 文件
2. 将"文件传输"应用拖拽到"Applications"文件夹
3. 等待复制完成

### 第二步：安装右键菜单功能

安装应用后，运行以下命令来安装右键菜单：

```bash
# 方法1：直接运行安装脚本
/Applications/文件传输.app/Contents/Resources/QuickAction/install.sh

# 方法2：手动复制脚本并运行
cp /Applications/文件传输.app/Contents/Resources/QuickAction/install-quick-action.sh ~/
chmod +x ~/install-quick-action.sh
~/install-quick-action.sh
```

或者，您可以手动运行我们提供的安装脚本：

```bash
# 下载并运行安装脚本
curl -O https://your-server.com/install-quick-action.sh
chmod +x install-quick-action.sh
./install-quick-action.sh
```

### 第三步：验证安装

1. 在Finder中选择任意文件
2. 右键点击
3. 查看是否有 **"快速操作" → "Transfer to 文件传输"** 菜单项

## 🖱️ 使用方法

### 通过右键菜单发送文件

1. 在Finder中选择一个或多个文件/文件夹
2. 右键点击选中的项目
3. 选择 **"快速操作" → "Transfer to 文件传输"**
4. 主应用会自动启动并显示选中的文件

### 其他添加文件的方法

**方法2：拖拽**
- 打开"文件传输"应用
- 将文件/文件夹拖拽到应用窗口

**方法3：按钮添加**
- 打开"文件传输"应用
- 点击"添加文件"或"添加文件夹"按钮

## 🔧 故障排除

### 右键菜单不显示

**解决方案1：重启Finder**
```bash
killall Finder
```

**解决方案2：刷新服务缓存**
```bash
/System/Library/CoreServices/pbs -flush
```

**解决方案3：在系统设置中启用**
1. 打开 **系统设置**
2. 选择 **键盘**
3. 选择 **键盘快捷键**
4. 选择 **服务**
5. 在"文件和文件夹"类别中找到"Transfer to 文件传输"
6. 确保已勾选

**解决方案4：重新安装Quick Action**
```bash
# 删除旧版本
rm -rf ~/Library/Services/"Transfer to 文件传输.workflow"

# 重新运行安装脚本
/Applications/文件传输.app/Contents/Resources/QuickAction/install-quick-action.sh
```

### 应用无法启动

**解决方案：**
1. 右键点击应用图标，选择"打开"
2. 在弹出的对话框中点击"打开"
3. 或者在系统设置 → 隐私与安全性中允许应用运行

### 传输失败

**解决方案：**
1. 确保主应用正在运行
2. 检查网络连接
3. 确认目标设备在线
4. 检查防火墙设置

## 📁 文件结构

```
文件传输.app/
├── Contents/
│   ├── MacOS/
│   │   └── 文件传输 (主程序)
│   ├── Resources/
│   │   └── QuickAction/
│   │       └── install-quick-action.sh (安装脚本)
│   └── PlugIns/
│       └── FileTransferFinderExtension.appex (Finder扩展)
```

## 🔌 端口使用

应用使用以下本地端口：
- **34567** - TCP文件传输服务器
- **34568** - UDP设备发现
- **34569** - Quick Action IPC通信
- **34570+** - TCP设备发现

## 📝 系统要求

- macOS 12.0 (Monterey) 或更高版本
- Intel Mac 或 Apple Silicon Mac

## 🆘 获取帮助

如有问题，请查看：
1. 应用内帮助文档
2. 日志文件：`~/Library/Application Support/file-transfer/debug.log`

## 📄 许可证

Copyright © 2026 File Transfer. All rights reserved.