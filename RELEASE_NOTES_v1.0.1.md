# 🎉 DMG发布包已更新 - 包含一键安装按钮

## ✨ 新增功能

### 📦 主界面安装按钮

在应用主界面底部添加了**一键安装右键菜单功能**按钮。

**按钮特性：**
- 🎨 紫色渐变背景，视觉突出
- ✨ 悬停动画效果
- 🔄 安装中显示动画
- ✅ 安装完成后变为绿色
- 💡 自动检测安装状态

**使用方法：**
1. 打开"文件传输"应用
2. 点击底部的**📦 安装右键功能**按钮
3. 等待安装完成
4. 在Finder中右键选择文件即可使用

## 🎯 功能说明

### 按钮状态

| 状态 | 颜色 | 说明 |
|------|------|------|
| 未安装 | 紫色渐变 | 可点击安装 |
| 安装中 | 橙色+动画 | 正在安装 |
| 已安装 | 绿色渐变 | 功能已就绪 |

### 点击已安装按钮

如果功能已安装，点击按钮会显示使用说明：
```
右键菜单功能已安装！

使用方法：
1. 在Finder中选择文件
2. 右键点击
3. 选择"快速操作" → "Transfer to 文件传输"
```

## 🔧 技术实现

### 1. 前端（renderer.js）
```javascript
// 检查安装状态
const isInstalled = await window.api.checkContextMenuInstalled();

// 安装功能
const result = await window.api.installContextMenu();
```

### 2. 后端（main.js）
```javascript
// 检查是否已安装
ipcMain.handle('check-context-menu-installed', async () => {
  const workflowPath = path.join(os.homedir(), 'Library', 'Services', 'Transfer to 文件传输.workflow');
  return fs.existsSync(workflowPath);
});

// 安装右键菜单
ipcMain.handle('install-context-menu', async () => {
  // 创建Quick Action文件
  // 刷新服务缓存
  // 返回结果
});
```

### 3. UI样式（styles.css）
```css
.install-btn {
  background: linear-gradient(135deg, #667eea 0%, #764ba2 100%);
  /* 动画效果 */
}

.install-btn.installed {
  background: linear-gradient(135deg, #10b981 0%, #059669 100%);
}
```

## 📋 安装流程

### 用户操作

```
1. 下载DMG文件
2. 安装应用到Applications
3. 打开应用
4. 点击"安装右键功能"按钮
5. 完成！
```

### 自动执行

```
按钮点击
  → 创建 ~/Library/Services/Transfer to 文件传输.workflow
  → 写入Info.plist
  → 写入document.wflow
  → 刷新macOS服务缓存
  → 更新按钮状态
```

## 🖱️ 使用方法

### Finder右键菜单

1. 在Finder中选择一个或多个文件/文件夹
2. 右键点击
3. 选择 **"快速操作" → "Transfer to 文件传输"**
4. 主应用会自动启动并显示选中的文件

### 其他添加文件的方法

- **拖拽** - 直接拖拽文件到应用窗口
- **按钮** - 点击"添加文件"或"添加文件夹"按钮

## 🔧 故障排除

### 按钮显示为"未安装"但功能可用

**解决方案：**
1. 重启应用
2. 或者手动刷新服务缓存：
```bash
/System/Library/CoreServices/pbs -flush
```

### 安装失败

**解决方案：**
1. 检查权限：确保应用有写入`~/Library/Services/`的权限
2. 手动运行安装脚本：
```bash
/Applications/文件传输.app/Contents/Resources/QuickAction/install-quick-action.sh
```

### 右键菜单不显示

**解决方案：**
1. 重启Finder：`killall Finder`
2. 在系统设置中启用：
   - 系统设置 → 键盘 → 快捷键 → 服务
   - 找到"Transfer to 文件传输"并启用

## 📦 生成的文件

### DMG文件
- `文件传输-1.0.1.dmg` - Intel Mac (101 MB)
- `文件传输-1.0.1-arm64.dmg` - Apple Silicon (97 MB)

### 应用包内容
```
文件传输.app/
├── Contents/
│   ├── Resources/
│   │   └── (应用资源)
│   └── PlugIns/
│       └── FileTransferFinderExtension.appex
```

## 📝 系统要求

- macOS 12.0 (Monterey) 或更高版本
- Intel Mac 或 Apple Silicon Mac

## 🎯 总结

新版本的DMG包已经包含了完整的右键菜单安装功能：

1. ✅ **一键安装** - 点击按钮即可安装
2. ✅ **状态检测** - 自动检测是否已安装
3. ✅ **视觉反馈** - 清晰的状态显示
4. ✅ **无需命令行** - 完全图形化操作

用户只需下载DMG、安装应用、点击按钮三步即可使用右键菜单功能！