# Finder扩展功能实现总结

## 概述
已成功为文件传输应用添加了macOS Finder右键菜单功能。用户现在可以在Finder中选择文件或目录，右键点击并选择"Transfer (文件传输)"选项，将选中的项目添加到传输列表中。

## 实现内容

### 1. Finder扩展代码
- **文件**: `finder-extension/FinderSync.swift`
- **功能**: 
  - 在Finder右键菜单中添加"Transfer (文件传输)"选项
  - 支持选择多个文件和文件夹
  - 通过多种方式与主应用通信

### 2. 主应用IPC服务器
- **文件**: `main.js` (新增 `startIPCServer()` 函数)
- **功能**:
  - 监听端口 `34569` 接收Finder扩展发送的文件路径
  - 验证文件路径的有效性
  - 将文件信息发送给渲染进程

### 3. 构建和测试工具
- **构建脚本**: `build-finder-extension.sh`
- **测试脚本**: `test-finder-extension.sh`
- **文档**: `finder-extension/README.md`

### 4. 项目配置更新
- **package.json**: 添加了构建脚本
- **main.js**: 添加了IPC服务器启动和关闭逻辑

## 通信机制

Finder扩展通过以下方式与主应用通信（按优先级排序）：

1. **TCP Socket通信**
   - 扩展连接到 `127.0.0.1:34569`
   - 发送JSON格式的文件路径数据
   - 主应用接收并处理文件路径

2. **分布式通知中心**
   - 扩展发送 `com.xiamu.filetransfer.addFiles` 通知
   - 主应用可以监听此通知（可选实现）

3. **URL Scheme**
   - 扩展使用 `filetransfer://add-files?paths=...` URL
   - 主应用注册URL Scheme处理程序（可选实现）

4. **共享UserDefaults**
   - 扩展将文件路径保存到应用组的UserDefaults
   - 主应用读取UserDefaults中的文件路径（可选实现）

## 使用方法

### 构建和安装
```bash
# 1. 构建Finder扩展
npm run build:finder-extension

# 2. 构建包含扩展的macOS应用
npm run build:mac-with-extension

# 3. 安装应用到 /Applications 目录
```

### 启用扩展
1. 打开 **系统设置** > **隐私与安全性** > **扩展**
2. 选择 **Finder 扩展**
3. 启用 **File Transfer** 扩展

### 使用
1. 在Finder中选择文件或文件夹
2. 右键点击选中的项目
3. 选择 **Transfer (文件传输)** 菜单项
4. 主应用会自动启动并显示选中的文件

## 测试

### 自动测试
```bash
# 运行测试脚本
./test-finder-extension.sh
```

### 手动测试
1. 确保主应用正在运行
2. 在Finder中选择文件
3. 右键点击选择"Transfer (文件传输)"
4. 检查主应用是否显示了选中的文件

## 故障排除

### 右键菜单不显示
1. 检查扩展是否已启用
2. 重启Finder: `killall Finder`
3. 重新启动应用

### 扩展无法连接到主应用
1. 确保主应用正在运行
2. 检查端口 `34569` 是否被占用
3. 查看应用日志文件

## 技术细节

### 文件结构
```
finder-extension/
├── FinderSync.swift          # 扩展主代码
├── Info.plist                # 扩展配置
├── FinderSync.entitlements   # 权限配置
├── Package.swift             # Swift Package Manager配置
└── README.md                 # 安装说明
```

### 端口配置
- **主应用TCP服务器**: 端口 `34567` (用于文件传输)
- **UDP广播**: 端口 `34568` (用于设备发现)
- **IPC服务器**: 端口 `34569` (用于Finder扩展通信)

### 权限要求
- **com.apple.security.app-sandbox**: 应用沙盒
- **com.apple.security.files.user-selected.read-write**: 用户选择文件的读写权限
- **com.apple.security.network.client**: 网络客户端权限
- **com.apple.security.network.server**: 网络服务器权限

## 后续改进建议

1. **URL Scheme处理**: 在主应用中注册URL Scheme处理程序
2. **分布式通知监听**: 在主应用中监听分布式通知
3. **应用组配置**: 配置应用组以使用共享UserDefaults
4. **错误处理**: 增强错误处理和用户反馈
5. **多语言支持**: 添加更多语言的菜单项翻译

## 总结

Finder扩展功能已成功实现，用户可以通过右键菜单将文件和文件夹添加到传输列表中。该功能通过TCP Socket与主应用通信，确保了可靠性和实时性。构建和测试工具也已准备就绪，方便后续开发和维护。