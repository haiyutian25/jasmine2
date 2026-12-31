# Jasmine · Android 模块化 Agent 聊天应用

基于 Jetpack Compose 的多模块 Android 应用，聊天能力由仓库内的 Rust Agent 引擎通过 UniFFI 提供。模型回复以流式方式渲染：支持正文、思考过程（reasoning）、工具调用结果、复制与停止生成；模型供应商在设置页中配置，不写死在代码或装配产物里。

- 远程仓库：<https://github.com/haiyutian25/jasmine2>

## 功能概览

- **聊天页**：参考聊天输入框演示重做——空态花朵与逐字标题、用户气泡、模型无气泡回复、思考过程（原子图标旋转/流光、完成后自动折叠并可展开）、工具调用结果、流式正文与脉冲打字点、复制按钮与底部提示、停止生成；底部圆角输入框支持附件标签、自动增高多行输入、圆形发送/停止按钮（生成中带旋转环）。
- **附件面板**：点击输入框左侧 `+` 弹出 Material 3 原生 `ModalBottomSheet`，提供「照片 / 拍照 / 文件」三宫格，选择后生成可移除的附件标签（当前为标签模拟，未接系统选图/选文件）。
- **模型配置**：设置 → 模型配置，可填写协议（`openai` / `anthropic` / `gemini`）、Base URL、模型名与 API Key；配置保存在本机 SharedPreferences，由数据层通过 UniFFI 传给 Rust 会话。
- **悬浮交互**：右上角悬浮设置按钮、右下角可拖动悬浮导航（聊天 / 设置，支持圆形指示器与液体凸起两种样式）；设置页、主题、语言、导航样式、检查更新、关于页保持原样。
- **上下文管理**：在「设置 → 上下文管理」中为当前模型设置自动压缩阈值、回合结束后的压缩规则和摘要提示词。也可点聊天输入框旁的用量百分比进入设置或立即压缩。
- **压缩前固定消息**：手动和自动压缩前，如果有可选消息，应用会先询问。勾选历史消息并确认后，压缩会保留这些消息的原文。选「跳过，继续压缩」会保留现有固定状态。下次压缩前可以取消勾选并确认解除固定。
- **模拟预览**：设置 → 模拟预览，可重播查看思考、普通工具、MCP、联网搜索、终端命令、diff 修改等交互卡片的模拟效果（卡片完成后自动折叠、点击展开/收起，无卡片边框与点击阴影）。
- **应用更新**：检查更新与安装包下载指向本仓库（`haiyutian25/jasmine2`）的 GitHub Releases。
- **Linux 环境**：内置 ARM64 和 x86_64 版 Alpine Linux 3.25.1，使用 PRoot 在应用内运行。可独立运行本机命令，也可以选择让模型请求执行命令。每次请求都需要单独确认。

### 在手机上使用 Linux

1. 打开 **设置 → Linux 环境 → 安装并检查**。初次安装从 APK 解压，检查成功后会显示 Alpine 版本、apk 版本和工作目录。
2. 在「本机命令」输入 `cat /etc/alpine-release && uname -m`，点「运行命令」。每条命令用新的 `/bin/sh` 从 `/root` 开始。文件和已安装的软件包会保留，临时环境变量和工作目录的更改不会延续。本机命令的输出不会自动发给模型。
3. 如需模型协助，打开默认关闭的「允许 AI 请求执行命令」，回到聊天页使用支持工具调用的模型。例如可以问「请用 Linux 查看系统版本和当前目录」。每次调用都需要 AI 说明用途。请在底部授权面板核对用途和完整命令，选择「仅允许这次」或「拒绝」。滑动、轻触面板外部或按返回键都不会关闭面板。获准执行后，当前模型会收到退出码和输出，结果也保存在聊天记录里。关闭开关后，下一轮不再提供 `linux_shell`。
4. 聊天中的「运行命令」卡片会显示 AI 说明的用途。命令结束后详情默认折叠，点击卡片可以查看完整用途、命令和输出。旧记录没有用途时仍显示命令摘要。

PRoot 无需手机 Root，也不提供安全沙箱。命令能修改文件、联网，可能访问应用内的数据。只运行你信任的命令，尤其要检查通过管道执行的下载内容。联网安装软件使用 Alpine 的 `apk`，需要能访问对应软件源。命令不支持交互式输入，最长 4096 字节，限时 45 秒，标准输出和错误输出合并后保留前 32 KiB。Linux 文件存放在应用私有的 `noBackupFilesDir/linux`，清除应用数据或卸载会一并删除。

运行包来源、重建方法和独立真机测试见 [scripts/linux](scripts/linux/README.md)。

## 技术基线

| 项目 | 版本 |
|---|---|
| AGP | 9.5.3 |
| Gradle | 9.9.3（Wrapper 内置 SHA-256 校验） |
| Kotlin / KSP | 2.4.21 / 2.3.13 |
| compileSdk / targetSdk / minSdk | 37（minor 2） / 37 / 26 |
| JVM target | 17 |
| Compose BOM | 2026.11.01 |
| Hilt | 2.60.1 |
| Room / WorkManager / DataStore | 2.8.5 / 2.12.0 / 1.3.0 |
| JNA（UniFFI Kotlin 绑定依赖） | 5.19.1 |
| Robolectric（仅测试） | 4.18.1（`@Config(sdk = [36])`） |
| Rust Agent（工作区 `rust/`） | UniFFI 0.33、reqwest 0.12（rustls）、tokio、serde_json |

## 模块

```
:app                 组合根、AppViewModel、AppNavigation、MainActivity、深链与启动动画
:feature:home        聊天页（输入框/附件 BottomSheet/消息与思考/工具卡片）、设置（外观/语言/导航样式/模拟预览/模型配置/上下文管理/检查更新/关于）
:domain              纯 Kotlin：聊天模型与 AgentChatRepository 接口、会话/偏好/更新等接口与 UseCase
:data                仓库实现：AgentChatRepositoryImpl（UniFFI 调 Rust）、Room、DataStore、outbox、Worker、更新检查
:core:common         AppResult / AppError / safeCall / asAppResult / 重订阅策略 / 限定符
:core:network        OkHttp、令牌刷新 single-flight、网络监测
:core:database       Room 构建辅助
:core:datastore      DataStore 构建辅助
:core:designsystem   主题、悬浮导航/悬浮按钮、粒子动画与基础组件
:core:ui             UiText、PendingEffect 队列、HandlePendingEffects
:core:logger         脱敏日志
:core:workmanager    WorkManager / HiltWorkerFactory 装配
:core:testing        MainDispatcherRule
:docs-test           公开契约参考代码编译（ARCH-033）
```

Rust 侧位于仓库内 `rust/` 工作区（crates：`agent-protocol`、`agent-transport`、`agent-protocols`、`agent-core`、`agent-assembler`、`agent-models`、`agent-history`、`agent-usage`、`agent-runtime`、`agent-ffi`，以及 `loop-react`、`model-chat`、`tool-echo`、`ui-openui` 模块）。Android 侧已内置编译产物：

- `data/src/main/jniLibs/arm64-v8a/libagent_ffi.so`
- `data/src/main/jniLibs/x86_64/libagent_ffi.so`
- `data/src/main/kotlin/uniffi/agent_ffi/agent_ffi.kt`（从原生库生成的 UniFFI Kotlin 绑定）
- `app/src/main/assets/*.svg`（聊天与预览使用的图标资产，运行时由 `SvgAssets.kt` 解析为 Compose `ImageVector`）

## 构建与测试

需要 JDK 21 与 Android SDK（platform 37）。若需重新交叉编译 Rust 库，还需 Android NDK、`cargo-ndk` 与对应 rust target。

```bash
./gradlew :app:assembleDebug          # 构建 debug APK（app/build/outputs/apk/debug/app-debug.apk）
./gradlew test                        # JVM 单元测试、Android 本地单元测试与 UI 断言
./gradlew architectureCheck           # ARCH-001..033 + Detekt + 公开示例编译
./gradlew publicApiCheck              # REV-014 公开 API 兼容快照
./gradlew prCheck                     # PR 门禁
./gradlew releaseCheck                # Release 门禁（含公开 API 与示例编译）
```

### 重新生成 Rust 与绑定

完整工作区需要 Rust 1.88 或更高版本。请在仓库内 `rust/` 目录运行下列命令，以便 UniFFI 读取 [Android 兼容配置](rust/crates/agent-ffi/uniffi.toml)。两种架构共用同一份 Kotlin 绑定。

```bash
cd rust
rustup target add aarch64-linux-android x86_64-linux-android
cargo ndk -t arm64-v8a -t x86_64 -P 26 -o ../data/src/main/jniLibs build -p agent-ffi --release --locked
cargo run --locked -p uniffi-bindgen -- generate --metadata-no-deps --no-format \
  ../data/src/main/jniLibs/arm64-v8a/libagent_ffi.so \
  --language kotlin --out-dir ../data/src/main/kotlin
```

## 使用说明

1. 启动后进入聊天页；首次使用请到 **设置 → 模型配置** 填写协议、Base URL、模型名与 API Key 并保存（例如 OpenAI 兼容端点）。
2. 回到聊天页输入内容发送；回复会流式展示正文、可折叠的思考过程与工具调用卡片，可随时停止或复制结果。
3. 直接描述需求，例如“帮我做一份能勾选的旅行清单”，无需输入命令、切换模式或打开开关。模型根据对话选择文字、图表或交互组件。点击组件继续对话时，应用会一并提交表单内容。
4. 输入框左侧 `+` 可选择附件标签；点击设置 → **模拟预览** 可查看搜索、终端、diff、思考、工具、MCP 等模拟卡片效果。
5. 设置中其余页面（颜色模式、语言、导航样式、检查更新、关于）与悬浮导航/悬浮按钮保持原有交互。

## 说明与边界

- 附件目前是标签模拟，未接入系统照片/文件选择器；模拟预览页的联网搜索、终端、diff 为演示动画，实际会话只渲染 Rust Agent 返回的正文、思考与工具调用/结果。
- Rust 通过 OpenAI Chat Completions、OpenAI Responses、Claude 和 Gemini 的结构化字段发送工具定义。当前会话需要流式模型。请求携带当前模型上下文，工具结果经隔离后完整回传。
- 自动压缩默认在预计用量达到模型窗口的 90% 时触发。可以设置更低的比例或固定 Token 数。未配置窗口时，固定 Token 数仍生效，也可在供应商报告输入超限后压缩已有历史。回合结束后的检查默认关闭。详见[上下文预算与自动压缩](docs/adr/agent-loop-v2.md#上下文预算与自动压缩)。
- 在已有对话中点用量面板的「立即压缩」可保留输入框草稿和附件，也可以单独发送 `/compact` 来[手动压缩](docs/adr/agent-loop-v2.md#手动压缩)。命令不会发给模型或写入聊天记录。自动和手动压缩都由当前模型生成摘要，会产生额外用量。完整聊天记录保留在本机。取消或未取得有效摘要时，原有上下文保持不变。
- Rust 不限制工具参数大小、单批调用数、工具轮数或模型调用次数。模型可以持续调用工具，直到给出回答、会话取消或发生错误。并行度和单工具超时见 [loop-react 清单](rust/crates/loops/loop-react/module.toml)。工具执行和接口迁移详见 [Agent Loop 装配与运行策略](docs/adr/agent-loop-v2.md)。
- 架构规范见 `Android_现代化应用架构设计规范_修订版V3.md`；架构校验配置位于 `build-logic/architecture/` 与 `architecture/`。
