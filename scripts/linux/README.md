# Jasmine 的 Linux 运行环境

Android 通过 PRoot 直接运行 Alpine 的 `/bin/sh`。Rust 只为已启用 Linux 的聊天轮次注册 `linux_shell`，沿用现有工具调度、逐条确认和取消流程。手动执行和 AI 调用共用一个文件系统，同一时间只能运行一条命令。

模型调用示例为 `{"command":"pwd","purpose":"确认当前工作目录。"}`。两个字段均为必填项。`purpose` 用用户的语言简述目的和可能的改动或联网行为，限单行、最多 200 个字符。底部授权面板和聊天卡片显示同一次调用的用途。只有 `command` 会交给 shell 执行。

## 重建 APK 内的资源

在仓库根目录执行 `python scripts/linux/package_runtime.py`，需要 Python 3.14 和 curl。脚本读取 `build/linux-research` 缓存或下载固定版本的 Alpine 与 Termux 包，核对 SHA-256 后生成以下文件。

- `data/src/main/assets/linux/<ABI>.zip` 包含目录、普通文件、可执行文件和单独的符号链接表。只解压签名 APK 中的资源。安装完成前先在临时目录校验，最后通过实际运行命令标记环境就绪。
- `data/src/main/jniLibs/<ABI>/` 中的 PRoot、加载器和动态库由 Android 安装器提取。PRoot 和 talloc 的 ELF 依赖名及 SONAME 从 `libtalloc.so.2` 改为 `libtalloc.so`，适配 Android 的原生库文件名规则。
- 许可证、版本和源代码位置见 [第三方说明](../../data/src/main/assets/third_party/linux/NOTICE.txt)。更换版本时同步复核许可证、各 ABI 的 APK 内容、安装器版本检查和设置页文案。分发二进制前应准备相应版本的完整对应源码和构建材料。

修改 Rust 接口时，按项目 [README](../../README.md#重新生成-rust-与绑定) 重建两种 ABI 的 Agent 原生库和 UniFFI 绑定。

## 真机测试

在已连接的中文 Android 设备上运行。测试构建使用独立包名 `com.lhzkml.ja.linuxcheck`，在手机回环地址启动模拟模型，使用测试配置，不需要真实模型密钥。测试覆盖本地安装、手动写入、拒绝命令、批准后读取同一文件、输出回传和关闭工具。

```powershell
.\gradlew.bat --no-configuration-cache --init-script scripts/linux/device.gradle :app:assembleDebug :app:assembleDebugAndroidTest
adb install -r -t app/build/outputs/apk/debug/app-debug.apk
adb install -r -t app/build/outputs/apk/androidTest/debug/app-debug-androidTest.apk
adb shell am instrument -w -r -e class com.lhzkml.ja.LinuxDeviceSmoke com.lhzkml.ja.linuxcheck.test/com.lhzkml.ja.JasmineTestRunner
```

若 MIUI 阻止测试程序从后台打开页面，在测试等待时从另一个终端运行 `adb shell am start -a android.intent.action.MAIN -c android.intent.category.LAUNCHER -f 0x10008000 -n com.lhzkml.ja.linuxcheck/com.lhzkml.ja.MainActivity`。

测试 APK 和常规 APK 使用相同的输出路径。交付常规调试包时重新运行 `.\gradlew.bat :app:assembleDebug`，确认包名是 `com.lhzkml.ja`。
