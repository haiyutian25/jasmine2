# Android 现代化应用架构设计规范（第三次修订版 V3.2）

**架构方案：Feature-based Modular Architecture + MVVM + UDF + Clean Architecture**

**文档状态：已定文档基线；工程采用前必须通过十六.5 的落地验收**  
**最近修订：2026-11-30**  
**适用范围：使用 Kotlin、Jetpack Compose 与 Gradle 多模块构建的 Android 应用**

## 修订记录

| 版本 | 日期 | 主要变更 |
|---|---|---|
| V3 | — | 建立模块化、MVVM、UDF、Clean Architecture、错误处理与测试体系 |
| V3.1 | 2026-11-30 | 修正认证刷新与 single-flight、UiEffect 生命周期、Flow 恢复、超时转换、WorkManager 语义；补齐 WorkManager 模块、Hilt 装配、技术基线与自动化校验规则 |
| V3.2 | 2026-11-30 | 修正 Feature 公开契约、会话状态与账号代次、AppCoordinator 所有权、错误分类与瞬态重订阅；补齐有界 Effect 队列与阻塞动作恢复、测试布局、ARCH/REV 追踪、CI 分层门禁、ADR/迁移与工程验收规则；修复参考实现编译错误 |

## 目录

1. 架构总体目标
2. 核心架构组成
3. 整体架构分层
4. 模块结构与依赖规则
5. 整体架构逻辑关系与数据流
6. UI 状态管理规范
7. 全局状态与 Feature 状态
8. Feature 之间的通信规范
9. App 层组件与 AppCoordinator
10. Navigation Architecture
11. Dependency Injection
12. 统一异常处理
13. 并发与 Lifecycle Management
14. Testing Architecture
15. 架构约束的自动化校验
16. 架构实施原则
17. 最终架构组合
18. 最终目标
19. 附录 A：技术基线
20. 附录 B：术语表

---

## 文档说明

**规范性用语**

- **必须 / 禁止**：强制规则。违反即视为架构缺陷。可机检的由自动化校验拦截，不可机检的由代码评审检查清单逐项核对（分类与拦截方式见第十五章）。
- **应 / 不应**：默认遵守。确有理由偏离时，须在评审中说明，并以架构决策记录（ADR，见十六.3）留档。
- **建议 / 可**：推荐做法或可选项，按场景选用。

**图示约定**

- 第五章的图示表达逻辑关系；物理模块（Gradle Module）结构以第四章为准。
- 图中标注 `optional` 的节点表示按条件使用。

**配套内容**

- 附录 A：已确定的技术基线与版本治理要求。
- 附录 B：术语表。

---

## 一、架构总体目标

本项目采用模块化、分层化、单向数据流的架构设计，确保应用具备良好的可维护性、可扩展性、可测试性和模块独立性。

核心设计原则：

1. 高内聚、低耦合。
2. 功能模块独立管理。
3. UI 状态统一管理。
4. 数据流保持单向。
5. 业务逻辑与 UI 分离。
6. 数据访问统一管理。
7. 全局功能统一协调。
8. 模块之间通过明确的接口通信。
9. 依赖方向清晰，避免循环依赖。
10. 支持后续功能扩展和独立测试。
11. 架构约束可被工具校验，而不是仅依赖口头约定。

其中“独立”的具体含义见二.1，依赖方向与模块边界见第四章，校验手段见第十五章。

整体架构需要保证每个功能模块拥有明确的职责边界，同时通过统一的应用级协调机制处理跨功能交互。

在 UI 层采用统一的状态管理规范，在业务层采用独立的业务逻辑组织方式，在数据层采用统一的数据访问机制。

通过这些设计，使应用在功能数量增加、业务复杂度提升以及后期维护时，仍然能够保持清晰的架构关系。

---

## 二、核心架构组成

整体采用以下架构组合：

### 1. Feature-based Modular Architecture

按功能划分独立模块。

每个 Feature 负责自己的功能、界面、状态和业务交互。

例如：

- Home Feature
- Profile Feature
- Settings Feature
- Message Feature
- History Feature

以上仅为示例，实际 Feature 以业务划分为准，例如登录与鉴权可划分为 Auth Feature。

**“独立”的含义。** 一个 Feature 被视为独立，须同时满足：

- **编译期独立**：Feature 模块之间没有任何依赖，也不依赖 App 层和 Data 层。
- **变更隔离**：Feature 的内部实现默认不对外可见（Kotlin `internal`），其变更不会波及其他 Feature。
- **可单独验证**：Feature 只依赖 Domain 层的契约与 Core 层的共享设施，可以使用 Fake 依赖独立测试；Preview 通过直接构造 UiState 或注入调试期实现完成，不依赖仅对测试源集可见的 `testFixtures`。
- **共享的是契约，而不是实现**：多个 Feature 共用的是 Domain 层的接口、模型与 UseCase，而不是彼此的 ViewModel、UiState 或其他内部类型。

Feature 之间通过明确的接口、共享业务数据源或应用级协调机制进行交互（详见第八章）。

每个 Feature 应当拥有自己的 UI 状态管理机制、用户事件处理机制以及业务操作入口。

不同 Feature 可以使用相同的架构规范，但不要求每个 Feature 内部都具有相同的复杂程度。

### 2. MVVM（Model-View-ViewModel）

负责 UI 与业务逻辑之间的职责分离。

**View**：

- 负责 UI 展示。
- 负责接收用户交互。
- 将需要业务处理的用户操作转换为 UiEvent，发送给 ViewModel（哪些操作需要经过 ViewModel，见六.5）。
- 根据 UiState 更新界面。
- 自行管理只影响自身的 UI 元素状态，如展开/收起、滚动位置、焦点。
- 不直接承担业务逻辑。

**ViewModel**：

- 负责 UI 状态管理，是 UiState 的唯一写入口。
- 负责 UiEvent 的处理。
- 负责业务操作协调：调用 UseCase（简单场景下可直接调用 Repository 接口），并把结果转换为状态更新。
- 根据需要产生待消费的 UiEffect（见六.3）。
- 不包含业务规则。业务规则属于 UseCase / Domain，ViewModel 只决定“调用什么、结果如何影响界面状态”。
- 不持有 Activity、View 等短生命周期对象，也不直接依赖 Context。

**Model**：

MVVM 中的 Model 在本规范中特指 **UI Model**，即 View 可以直接消费、并放入 UiState 的数据模型。

- 业务含义由 Domain Model 表达，网络与存储格式由 DTO / Entity 表达，三者各司其职，不可混用。
- 模型流转链：`DTO / Entity` →（Data 层 Mapper）→ `Domain Model` →（Feature 内 Mapper）→ `UI Model` → `UiState`。
- Domain Model 到 UI Model 的转换发生在 Feature 内部，通常以 `toUi()` 扩展函数实现。当 Domain Model 与展示需求完全一致、不含展示无关字段且足够稳定时，可直接作为 UI Model 使用，但应在评审中确认。
- 禁止在 UiState 中持有 DTO 或 Entity。

View 不直接承担业务逻辑，ViewModel 不直接依赖具体网络或数据库实现。

### 3. UDF（Unidirectional Data Flow）

采用单向数据流管理 UI 交互。

状态向下流动，事件向上流动。

用户驱动的基本流程：

`View → UiEvent → ViewModel → UiState → View`

数据驱动的基本流程：

`Repository / Global State 的 Flow → ViewModel → UiState → View`

具体规则：

- View 负责发送用户事件。
- ViewModel 负责处理事件，并协调业务操作。
- ViewModel 是 UiState 的唯一写入口，状态更新必须是原子的（见六.4）。
- ViewModel 订阅 Repository / UseCase 暴露的 Flow 以及全局状态，把数据变化同样转换为状态更新，与用户事件走同一个更新入口。
- View 根据最新 UiState 渲染界面。
- 由 ViewModel 发出的一次性 UI 反馈，也必须表达为 UiState 的一部分（见六.3），不使用旁路通道。

UDF 的核心目的是保证 UI 状态具有明确的数据来源和更新方向。

避免多个组件直接修改同一个 UI 状态，减少状态混乱和数据不一致的问题。

### 4. Reducer

用于复杂 UI 状态的集中式转换。

核心职责：

- 接收当前 UiState。
- 接收 UiMutation（状态变更指令）。
- 计算并返回新的 UiState。
- 保证状态转换具有确定性。
- 集中状态转换规则，保证字段之间的不变式，例如“刷新中”与“整页错误”不会同时出现。
- 便于单元测试。

基本形式：

`reduce(currentState, mutation) → newState`

**UiEvent 与 UiMutation 的区别**

- **UiEvent** 表达“用户想做什么”（意图），来自 View，不一定改变状态（如 Refresh）。
- **UiMutation** 表达“状态应当发生什么变化”（事实），只由 ViewModel 产生，是 Reducer 的唯一输入。
- ViewModel 负责把各类输入转换为 UiMutation：
  - 不涉及业务操作的 UiEvent（如切换筛选条件）直接映射为 UiMutation；
  - 需要业务操作的 UiEvent，由 ViewModel 调用 UseCase，并把过程与结果（如 RefreshStarted、ItemsLoaded、LoadFailed）映射为 UiMutation；
  - Repository / Global State 的 Flow 推送，映射为 UiMutation；
  - 待消费 UiEffect 的入队与消费，同样是 UiMutation。

**约束**

- Reducer **必须**是纯函数：只依赖入参，不读写外部状态，不执行网络请求、数据库操作、导航、日志，也不生成随机数或时间戳（id、时间由 ViewModel 生成后经 UiMutation 传入）。
- 这是硬性要求：状态更新通过 `StateFlow.update {}` 原子完成，其 lambda 在并发冲突时可能被重试执行（见六.4）。
- 异步业务操作由 ViewModel 协调，Reducer 只负责在结果到达后计算新状态。

**何时使用**

Reducer 不是所有 Feature 的强制要求。满足十六.2 所列条件之一时应使用 Reducer；否则由 ViewModel 直接用 `update {}` 更新状态。

### 5. Clean Architecture

采用分层架构，将 UI、业务规则和数据访问分离。

主要分为：

- Presentation Layer
- Domain Layer
- Data Layer

各层通过明确的接口进行交互，核心业务逻辑不依赖具体 UI 框架和数据源实现。

Presentation Layer：负责界面展示、用户交互、UI 状态管理以及业务操作协调。

Domain Layer：负责核心业务规则、业务模型、UseCase 和 Repository 接口定义。

Data Layer：负责具体数据获取、数据存储、Repository 实现和数据转换。

依赖规则：Presentation 依赖 Domain，Data 依赖 Domain（实现其接口），Domain 不依赖 Presentation、Data 或 App。Domain 仅可依赖 `:core:common` 这一无 Android 依赖的共享内核；其余 Core 依赖必须按四.2 的模块矩阵执行，不得把“依赖只能指向 Domain”理解为禁止 App 组合根或 Core 横切设施。

核心业务逻辑应保持独立，避免直接依赖网络框架、数据库框架或 UI 框架。

这三层与本规范 App / Feature / Domain / Data / Core 五个组成部分的对应关系见三.6，物理模块与依赖规则见第四章。

### 6. Repository Pattern

统一数据访问入口。

负责：

- 网络数据获取。
- 本地数据库访问。
- 数据缓存。
- 多数据源协调。
- 数据转换和统一返回。
- 数据持久化。
- 根据业务需求处理远程与本地数据同步。

Repository Interface 定义在 Domain 层，具体实现放在 Data 层。

ViewModel 通过 UseCase 或 Repository 接口获取业务数据，不直接访问具体网络或数据库实现。

Repository 负责屏蔽底层数据源的实现细节，为上层提供统一的数据访问能力。

**数据策略规范**

- 有本地持久化需求的数据，应以本地存储作为单一数据源（Single Source of Truth）：网络数据写入本地后，由本地数据以 Flow 向上推送。纯网络、无缓存的数据可直接返回结果。
- 对外接口形态统一：
  - 一次性操作：`suspend fun xxx(): AppResult<T>`。
  - 持续观察：`fun observeXxx(): Flow<AppResult<T>>`。
  - 状态型数据可直接暴露 `Flow<T>` / `StateFlow<T>`，但“不沿异常通道传播”不等于“没有失败状态”。`T` 必须能表达加载中与不可用状态；Repository 捕获底层异常、记录日志后，应优先保留最后已知有效值，并显式发布降级状态。
  - 偏好设置可使用经过评审的安全默认值；**会话状态禁止直接降级为已登录或未登录**。会话读取失败必须映射为 `SessionState.Unavailable`，由 App 层阻止受保护内容并提供恢复入口，且不得因此清除本地会话，详见七.1。
- 每个 Repository 必须声明自己的缓存与同步策略：缓存位置、所属账号、失效条件（如 TTL）、刷新触发时机、写入冲突处理方式，以及登出/账号切换时的清理策略。该策略对 ViewModel 透明。
- 需要可持久化、可重试的上行同步（如离线写入后补传），应使用 WorkManager，并通过本地 outbox 与幂等保证处理重复执行；不承诺绝对最终执行（见十三.2）。Feature 只调用 Domain 的 Repository / `SyncScheduler` 契约，不直接引用 WorkManager；Data 层负责入队。
- Repository 不持有 UI 状态，不依赖 Android UI 类型。

### 7. UseCase

封装独立的业务操作。

例如：

- LoginUseCase
- GetProfileUseCase
- UpdateSettingsUseCase
- GetHistoryUseCase

ViewModel 通过 UseCase 调用业务逻辑，不直接承担业务规则。

UseCase 主要负责：

- 封装独立业务操作。
- 组合多个 Repository 操作。
- 执行业务规则和数据校验。
- 处理具有明确业务含义的操作流程。
- 为 ViewModel 提供清晰的业务调用入口。

**引入条件。** 满足以下任一条件时应创建 UseCase：

1. 会被两个及以上的 ViewModel（或 Feature）复用；
2. 组合了两个及以上的 Repository 调用，或包含多个业务步骤；
3. 包含需要单独测试的业务规则、数据校验或业务级转换（排序、过滤、合并等）。

**不应**创建仅把调用透传给单个 Repository 方法的 UseCase，以避免过度抽象。此时 ViewModel 可直接调用 Repository 接口，但 **ViewModel 中不得出现业务规则**：一旦出现规则或多步骤组合，应立即提取为 UseCase。

**约定**

- 命名以动词开头、以 UseCase 结尾，通过 `operator fun invoke` 调用。
- 有失败语义的操作返回 `AppResult<T>` 或 `Flow<AppResult<T>>`（见十二.2）；会话、偏好等状态流可返回 `Flow<T>` / `StateFlow<T>`，此时 `T` 必须显式包含不可用状态。UseCase 不依赖 Android Framework 与 UI 类型。
- 默认放在 `:domain`。仅被单个 Feature 使用、且不具备复用价值的 UseCase，可放在该 Feature 内部的 `domain` 包并保持 `internal`；被第二个 Feature 需要时，上移到 `:domain`。
- Feature 私有 `domain` 包虽物理上位于 Android 模块，仍必须遵守纯 Kotlin 边界：只允许引用 `:domain`、`:core:common`、Kotlin、Coroutines 与轻量注入注解，禁止引用 `android.*`、`androidx.*`、Compose、`:core:ui` 及同模块展示层代码，由 ARCH-013 强制校验。

---

## 三、整体架构分层

整体由 App、Feature、Domain、Data 和 Core 五个部分组成。它们与 Clean Architecture 三层的对应关系见三.6，物理模块与依赖规则见第四章。

### 1. App Layer

负责整个应用的统一入口、依赖装配和全局协调，是应用的**组合根（Composition Root）**。

主要组成：

- Application Entry
- MainActivity
- AppViewModel
- AppNavigation
- AppCoordinator（按需）
- Feature Assembly（导航装配）

职责：

- 应用初始化。
- 全局导航管理。
- App 壳层 UI 状态管理（AppUiState）。
- Feature 导航图装配。
- 跨 Feature 流程协调。
- 应用级生命周期管理。

各组件的职责边界与交互规则见第九章。

规则：

- App 层可以依赖所有模块，但**不被任何模块依赖**。
- App 层不负责 Feature 的具体业务逻辑。
- AppViewModel 只管理 App 壳层所需的 UI 状态（AppUiState），不应该成为所有 Feature 的状态容器。
- 全局状态（登录态、主题、配置、网络状态）的所有权**不在** AppViewModel，而在 Data 层的单例数据源，经 Domain 接口暴露（见七.1）。
- AppCoordinator 负责跨功能流程协调，不应该替代各个 Feature 自己的 ViewModel。

### 2. Feature Layer

负责独立功能的实现。

每个 Feature 内部采用以下架构组织方式：

```text
Feature
│
├── MVVM
│   ├── View (Screen)
│   ├── ViewModel
│   └── Model (UI Model)
│
├── UDF
│   ├── UiState
│   ├── UiEvent
│   └── UiEffect (state-backed)
│
├── Reducer (optional)
│   ├── Current State
│   ├── UiMutation
│   └── New State
│
└── Feature Navigation
```

MVVM：负责界面展示与业务逻辑协调的职责划分。

UDF：负责统一 UI 数据流转方向，通过 UiEvent、UiState 和 UiEffect 管理界面交互。

Reducer：负责复杂 UI 状态的集中式转换，输入为 UiMutation。

主要组成：

- Screen
- ViewModel
- UiState
- UiEvent
- UiEffect
- UiMutation 与 Reducer（按需使用）
- Feature Navigation

职责：

- UI 展示。
- 用户交互。
- 功能内部状态管理。
- 业务操作协调。
- 功能内部导航。
- 待消费 UiEffect 的处理。

规则：

- 每个 Feature 独立管理自己的状态，不将所有功能状态集中到一个全局 ViewModel。
- Feature 只依赖 Domain 层（UseCase、Repository 接口、Domain Model）与 Core 层的共享设施，不依赖 Data 层、App 层和其他 Feature。
- Feature 不得访问其他 Feature 的内部 ViewModel 或内部实现。

### 3. Domain Layer

负责核心业务逻辑。

主要组成：

- Domain Model
- UseCase
- Repository Interface
- Business Rules

职责：

- 定义业务规则。
- 封装业务操作。
- 定义数据访问接口。
- 保持业务逻辑独立。

Domain 层不依赖具体 UI 实现，也不依赖具体网络和数据库实现，并且是不含 Android Framework 依赖的纯 Kotlin 模块。

业务规则以 UseCase、纯函数或 Domain Model 自身的方法表达，不依赖外部状态。

### 4. Data Layer

负责具体数据实现。

主要组成：

- Repository Implementation
- Remote DataSource
- Local DataSource
- DTO
- Entity
- Mapper

职责：

- 网络请求。
- 本地数据存储。
- 数据缓存。
- 数据转换。
- 数据源协调。
- 底层异常到 AppError 的转换。

Data 层实现 Domain 层定义的 Repository Interface，负责将外部数据模型（DTO / Entity）转换为业务层使用的 Domain Model。

业务 API 接口定义、Room 的数据库类与 DAO 位于 Data 层；它们所使用的网络与存储基础设施由 Core 层提供（边界见四.5）。

### 5. Core Layer

提供全项目共享的基础设施。

主要组成：

- Core Common
- Core Network
- Core Database
- Core DataStore
- Core Design System
- Core UI
- Core Logger
- Core WorkManager
- Core Testing

职责：

- 公共工具与跨层共享内核（AppResult / AppError）。
- 网络基础配置。
- 数据库基础配置。
- DataStore 基础设施。
- 公共 UI 组件与展示层共享设施。
- 日志管理。
- 测试辅助工具。

Core 层提供的是“怎么做”（如何连接、存储、渲染），而不是“做什么”（连哪个接口、存哪张表、展示哪个业务）。

Core 是物理模块分组，不是可与三层混用的第四种业务层。`:core:designsystem`、`:core:ui` 在逻辑上只服务 Presentation；其余 Core 模块作为横切基础设施，只能按四.2 的白名单被使用。任何 Core 模块都不得承载具体 Feature 的业务规则。

### 6. 与 Clean Architecture 的对应关系

| Clean Architecture | 本规范中的组成部分 | 说明 |
|---|---|---|
| Presentation Layer | Feature Layer；App Layer 中的 UI 部分（MainActivity、AppViewModel、AppNavigation）；`:core:designsystem`、`:core:ui` | 后两者物理上属于 Core 分组，但逻辑上只服务 Presentation |
| Domain Layer | Domain Layer（`:domain`，以及 Feature 内私有的 `domain` 包） | 业务规则、UseCase、Repository / `SyncScheduler` 接口；Feature 私有 Domain 包仍须通过纯 Kotlin import 校验 |
| Data Layer | Data Layer（`:data`） | Repository / `SyncScheduler` 实现、数据源、错误映射 |
| 组合根（Composition Root） | App Layer（`:app`） | 通过依赖与 Hilt 编译期聚合获得完整依赖图；`:app` 不手写跨模块绑定代码 |
| 横切基础设施 | `:core:common`、`:core:network`、`:core:database`、`:core:datastore`、`:core:logger`、`:core:workmanager` | 不按业务三层归类，按四.2 的白名单使用；Domain 只能使用其中的 `:core:common` |

---

## 四、模块结构与依赖规则

本章把前述逻辑分层落实为 Gradle 模块。“独立”“低耦合”“无循环依赖”只有落到模块边界上才能被构建系统强制，因此本章的规则优先于任何口头约定。

### 1. 模块清单

| 模块 | 所属层 | 职责 |
|---|---|---|
| `:app` | App Layer | 应用入口、导航装配、AppNavigation、AppViewModel、（按需）AppCoordinator、应用级 CoroutineScope 提供 |
| `:feature:<name>`，如 `:feature:home`、`:feature:profile`、`:feature:settings`、`:feature:message`、`:feature:history`、`:feature:auth` | Feature Layer | 单个功能的 Screen、无状态 Content、ViewModel、UiState / UiEvent / UiEffect、（按需）UiMutation 与 Reducer、Feature Navigation |
| `:domain` | Domain Layer | Domain Model、UseCase、Repository / `SyncScheduler` 接口、业务规则；纯 Kotlin 模块 |
| `:data` | Data Layer | Repository / `SyncScheduler` 实现、Remote / Local DataSource、DTO、Entity、Mapper、Remote / Local ErrorMapper；业务 API 接口定义、Room 的 `@Database` 与 DAO |
| `:core:common` | Core | 跨层共享内核（纯 Kotlin）：`AppResult` / `AppError`、`safeCall`、`asAppResult`、`resubscribeOnFailure`、Dispatcher 与 ApplicationScope 限定符、通用扩展 |
| `:core:network` | Core | 网络基础设施：HTTP 客户端、序列化配置、认证拦截与令牌刷新机制（刷新请求由 Data 层通过接口提供）、超时策略、网络状态监测能力 |
| `:core:database` | Core | 数据库通用配置：构建与迁移辅助、TypeConverter 基类、测试数据库配置 |
| `:core:datastore` | Core | DataStore 实例构建、序列化器等通用设施 |
| `:core:designsystem` | Core | 主题、设计令牌、基础 UI 组件 |
| `:core:ui` | Core | 展示层共享设施：`UiText`、通用 `AppError` 文案映射、`PendingEffect`、有界队列纯函数及消费扩展、状态收集扩展 |
| `:core:logger` | Core | 日志抽象与实现 |
| `:core:workmanager` | Core | WorkManager 实例、Hilt WorkerFactory 接入、重试与约束辅助；不包含业务 Worker |
| `:core:testing` | Core | 与业务无关的测试工具（Dispatcher 规则、Flow 测试扩展等） |
| `:docs-test` | 非发布模块（`java-test-fixtures` 风格） | 编译公开参考代码与最小桩；不包含业务实现，不参与发布，不得被任何 main 源集依赖 |

`:app`、实际业务需要的 Feature、`:domain`、`:data` 与 `:core:common` 是基础模块；其余 Core 模块只在能力被使用时创建，禁止为了凑齐清单建立空模块。实际模块集合必须是本清单的合法子集，并由 `build-logic/architecture/modules.yaml` 记录当前模块、目标模块和允许依赖；本章表格由该文件生成或与其快照比对。`:docs-test` 是清单内的既定模块，用于承载 ARCH-033 的公开参考代码，不视为“为凑齐清单建立的空模块”。

必须设置 `build-logic`（convention plugins）统一各类模块的构建配置，见四.6。

### 2. 依赖方向与规则

```text
                          :app  (Composition Root)
          ┌──────────────┬──────────────┬──────────────┐
          ▼              ▼              ▼              ▼
   :feature:home  :feature:profile  :feature:...     :data
          │              │              │              │
          │    (features never depend on each other)   │ implements
          └──────────────┼──────────────┘              │ Repository
                         ▼                             │ interfaces
                     :domain  ◀────────────────────────┘
                         │
                         ▼
                   :core:common
```

此外：Feature 依赖 `:core:designsystem`、`:core:ui`、`:core:logger`；Data 依赖 `:core:network`、`:core:database`、`:core:datastore`、`:core:workmanager`、`:core:logger`。完整的允许与禁止关系如下：

| 模块 | 允许依赖 | 禁止 |
|---|---|---|
| `:app` | 所有 main 源集模块（对 `:data` 使用 `implementation`，仅用于聚合 Hilt 图）；测试源集可额外使用 `:core:testing` | 不得被任何模块依赖；main 源集不得依赖 `:core:testing` |
| `:feature:*` | `:domain`、`:core:common`、`:core:designsystem`、`:core:ui`、`:core:logger` | 其他 `:feature:*`、`:data`、`:app`、`:core:network`、`:core:database`、`:core:datastore`、`:core:workmanager` |
| `:domain` | `:core:common` | 其余所有模块，以及 Android Framework |
| `:data` | `:domain`、`:core:common`、`:core:network`、`:core:database`、`:core:datastore`、`:core:workmanager`、`:core:logger` | `:feature:*`、`:app`、`:core:designsystem`、`:core:ui` |
| `:core:common` | 无模块依赖（仅 Kotlin 标准库、Coroutines 及 `javax.inject` 等不含 Android 依赖的轻量注解库，Dispatcher / ApplicationScope 限定符注解需要后者） | 其余所有模块 |
| `:core:network`、`:core:database`、`:core:datastore`、`:core:workmanager` | `:core:common`、`:core:logger` | `:domain`、`:data`、`:feature:*`、`:app` |
| `:core:logger` | `:core:common` | 其余所有模块 |
| `:core:designsystem` | 无模块依赖（仅 Compose 等 UI 框架第三方库） | 本项目所有模块（含 `:core:common` 与 `:domain`） |
| `:core:ui` | `:core:designsystem`、`:core:common` | `:domain`、`:data`、`:feature:*`、`:app`、`:core:logger` |
| `:core:testing` | `:core:common` | 被任何模块的 main 源集依赖 |
| `:docs-test` | 公开契约所在模块的 main 源集、`:core:testing` | 被任何模块的 main 源集依赖；参与发布 |

**硬性规则**

1. 依赖只能按上表允许的方向，禁止出现循环依赖。
2. Feature 之间必须零依赖，跨 Feature 的需求按第八章处理。
3. Feature 禁止依赖 `:data`。Data 实现到 Domain 接口的绑定声明在 `:data` 内（`@Binds`，见十一）。`:app` 以 `implementation(project(":data"))` 聚合编译期与运行时 Hilt 图，不使用未经构建验证的 `runtimeOnly` 假设；`:app` 不得手写“汇聚绑定”，其业务代码不得引用 Data 层类型，由 ARCH-009 检查。
4. `:domain` 必须是纯 Kotlin（JVM）模块，不得依赖 Android Framework。除 `:core:common` 外，仅允许使用 Kotlin 标准库、Coroutines 及 `javax.inject` 等不含 Android 依赖的轻量库。
5. 基础设施类 Core 模块（common、network、database、datastore、workmanager、logger）不得依赖 `:domain`、`:data`、`:feature:*`、`:app`。
6. 默认使用 Gradle 的 `implementation`；仅在确需把依赖暴露给使用方时才使用 `api`。禁止通过传递依赖间接使用未显式声明的模块。
7. 测试支撑：Repository 等接口的 Fake 实现放在 `:domain` 的 `testFixtures`（Gradle `java-test-fixtures`），供各 Feature 测试使用；DataSource Fake 放在 `:data` 的 `testFixtures`。测试源集允许显式依赖相应 `testFixtures` 与 `:core:testing`，该变体关系必须纳入 modules.yaml 和 ARCH-026，main 源集仍禁止这些依赖。
8. `:core:common` 只声明限定符（含 `@ApplicationScope` 与 Dispatcher 限定符），不创建作用域；`:app` 必须提供唯一的 `@Singleton @ApplicationScope CoroutineScope`，使用 `SupervisorJob` 与注入的 Dispatcher。测试通过 DI 替换为 TestScope；不得依赖 `Application.onDestroy()` 执行生产环境清理。

### 3. Feature 模块的内部结构与可见性

```text
:feature:home
└── src/main/kotlin/<package>/home
    ├── HomeNavigation.kt    [public]    HomeRoute, NavGraphBuilder.homeGraph(...)
    ├── HomeSlot.kt          [public]    Optional @Composable homeSlot(...)
    ├── HomeDeepLinks.kt     [public]    Optional HomeDeepLinks patterns and parser
    ├── HomeScreen.kt        [internal]  Stateful ViewModel/effect wiring only
    ├── HomeScreenContent.kt [internal]  Stateless rendering, Preview and UI-test target
    ├── HomeViewModel.kt     [internal]
    ├── HomeUiState.kt       [internal]  UiState / UiEvent / UiEffect
    ├── HomeMutation.kt      [internal]  UiMutation (only when a Reducer is used)
    ├── HomeReducer.kt       [internal]  (only when a Reducer is used)
    ├── HomeUiMapper.kt      [internal]  Domain Model -> UI Model and Feature business errors -> UiText
    └── domain/              [internal]  Feature-private UseCases (optional)
```

规则：

- Feature 只能公开以下契约：路由定义（`XxxRoute`）、导航图入口（`NavGraphBuilder.xxxGraph(...)`）、按需的 `@Composable xxxSlot(...)`、按需的 `XxxDeepLinks`。其余页面、ViewModel、状态类型一律 `internal`。
- `xxxSlot` 是唯一允许公开的 UI 入口，参数只能使用原始类型、公开 Domain Model 和回调，不得暴露内部 UiState、ViewModel 或 Screen。`:app` 可用它实现跨 Feature 插槽；没有嵌入需求时不得创建该入口。
- `XxxDeepLinks` 只包含稳定 URI pattern、参数约束和解析结果，不包含页面实现。Manifest 只注册统一 scheme/host 入口，具体路径由该契约和导航图共同校验，避免维护两份路径表。
- Feature 对外的需求（跨 Feature 跳转、流程结束通知等）以回调参数表达，由 `:app` 实现（依赖倒置，见九.2 与十）。
- Feature 内部的 `domain` 包必须遵守二.7 的纯 Kotlin import 白名单，由 ARCH-013 保证。
- 每个 Screen 必须拆为有状态接线层 `XxxScreen` 与无状态渲染层 `XxxScreenContent(state, callbacks)`。Preview 和不涉及 ViewModel 的 UI Test 直接构造 UiState 调用 Content；ViewModel 测试可使用真实 UseCase + Fake Repository，不要求 mock final UseCase。

### 4. Domain 与 Data 的粒度与拆分

- **基础形态**：单一 `:domain` 与单一 `:data` 模块，内部按业务能力分包（如 `user`、`message`、`history`）。Feature 依赖 `:domain` 的契约，而不是彼此。
- **防止 Domain 膨胀**：Feature 私有的 UseCase 放在 Feature 内部（见二.7），只有被多个 Feature 共用的业务才进入 `:domain`。
- **演进形态**：出现以下任一情况时，应按业务能力拆分为 `:domain:<capability>` 与 `:data:<capability>`，Feature 只依赖其所需的能力模块：
  1. 单个 Domain 或 Data 模块被多个团队并行修改，合并冲突频繁；
  2. 修改一个业务能力会导致与其无关的 Feature 反复重新编译，增量构建时间明显恶化；
  3. 存在边界清晰、可独立演进的业务能力集合。
- 拆分后必须同步约定数据库 schema 的归属（集中在一个共享模块，或每个 `:data:<capability>` 拥有独立数据库），并更新第十五章的校验规则。
- 拆分或合并模块属于架构决策，须记录 ADR（见十六.3）。

### 5. Core 模块的职责边界

Core 提供“怎么做”，Data 决定“做什么”。

| 模块 | 提供 | 不得包含 |
|---|---|---|
| `:core:common` | 跨层共享内核（纯 Kotlin）：`AppResult` / `AppError`、`safeCall`、`asAppResult`、`resubscribeOnFailure`、Dispatcher / ApplicationScope 限定符、通用扩展 | Android Framework 依赖；任何业务含义 |
| `:core:network` | HTTP 客户端与序列化配置、认证拦截与令牌刷新机制、超时策略、网络状态监测能力。刷新接口 `TokenRefreshHandler` 定义在本模块（本模块不得依赖 Data），由 Data 层实现并在 `:data` 内声明绑定，Hilt 编译期聚合生效（接线见十二.4） | 业务 API 接口与 DTO 的定义 |
| `:core:database` | 数据库通用配置：构建与迁移辅助、TypeConverter 基类、测试数据库配置 | 业务 Entity、DAO、`@Database` 类 |
| `:core:datastore` | DataStore 实例构建、序列化器等通用设施 | 业务偏好项的定义 |
| `:core:designsystem` | 主题、设计令牌、基础 UI 组件 | 任何业务含义；对 Domain 的依赖 |
| `:core:ui` | `UiText`；Network / Authentication / Permission / Database / Unknown 等通用文案映射；`PendingEffect`、有界队列纯函数及消费扩展；状态收集扩展 | Feature 业务码和字段级文案映射、具体 Feature 界面、日志调用 |
| `:core:logger` | 日志抽象与实现；对令牌、密码、个人信息和完整请求体统一脱敏 | 业务逻辑；未经脱敏的敏感信息 |
| `:core:workmanager` | WorkManager 实例、`HiltWorkerFactory` 接入、唯一任务/重试/约束辅助 | 业务 Worker、业务任务语义、Repository / `SyncScheduler` 实现 |
| `:core:testing` | 与业务无关的测试工具 | 被任何模块的 main 源集依赖 |

Room 要求 `@Database` 能看到全部 Entity，因此业务 Entity、DAO 与 `@Database` 类放在 `:data`；若放在 Core，会使 Core 依赖 Data 的数据结构，形成方向相反的依赖。Feature 对 `Business(code)` 与 `Validation` 的文案转换必须留在 Feature 内，可先处理业务码再委托 `:core:ui` 的通用映射，避免 Core 反向汇聚所有业务语义。

### 6. 构建约定

- 使用 Gradle Version Catalog（`gradle/libs.versions.toml`）统一声明依赖与版本；禁止动态版本、`SNAPSHOT` 和模块脚本内散落版本。
- 必须使用 convention plugins（`build-logic`）统一各类模块（Android Library、Compose、Hilt、测试）的配置，避免各模块各自配置造成规则漂移。
- 模块命名：`:feature:<name>`、`:core:<name>`、`:domain`、`:data`、`:app`。
- 新增模块须明确所属层，并登记到 `build-logic/architecture/modules.yaml`；本章清单和 ARCH-026 快照必须同步更新。
- 工程初始化必须锁定并提交 Gradle Wrapper、JDK/JVM target、compileSdk/targetSdk 及所有依赖版本；升级通过固定评审流程执行，禁止隐式使用“当时最新”导致不可复现。

---

## 五、整体架构逻辑关系与数据流

本章用于说明整个 Android 应用的架构组成、层级关系和数据流向。

图示表达的是逻辑关系；物理模块（Gradle Module）结构与依赖规则以第四章为准。

### 1. 整体架构关系

```text
Application
│
├── App Layer  (:app)
│   ├── Application Entry
│   ├── MainActivity
│   ├── AppViewModel            (AppUiState only)
│   ├── AppNavigation
│   ├── AppCoordinator          (optional)
│   └── Feature Assembly        (NavGraph assembly)
│
├── Feature Layer  (:feature:*)
│   ├── Home Feature            MVVM + UDF + Reducer (optional)
│   ├── Profile Feature         MVVM + UDF + Reducer (optional)
│   ├── Settings Feature        MVVM + UDF + Reducer (optional)
│   ├── Message Feature         MVVM + UDF + Reducer (optional)
│   └── History Feature         MVVM + UDF + Reducer (optional)
│
├── Domain Layer  (:domain)
│   ├── Domain Model
│   ├── UseCase
│   ├── Repository Interface
│   └── Business Rules
│
├── Data Layer  (:data)
│   ├── Repository Implementation
│   ├── Remote DataSource
│   ├── Local DataSource
│   ├── DTO / Entity
│   └── Mapper
│
└── Core Layer  (:core:*)
    ├── Core Common
    ├── Core Network
    ├── Core Database
    ├── Core DataStore
    ├── Core Design System
    ├── Core UI
    ├── Core Logger
    ├── Core WorkManager
    └── Core Testing
```

### 2. Feature 内部架构关系

```text
Feature
│
├── MVVM
│   │
│   ├── View
│   │   ├── Screen
│   │   ├── UI Rendering
│   │   └── User Interaction
│   │
│   ├── ViewModel
│   │   ├── Event Handling
│   │   ├── State Management (single write entry)
│   │   └── Business Coordination
│   │
│   └── Model
│       └── UI Model
│
├── UDF
│   │
│   ├── UiState
│   ├── UiEvent
│   └── UiEffect (pending items inside UiState)
│
├── Reducer (optional)
│   │
│   ├── Current State
│   ├── UiMutation
│   └── New State
│
└── Feature Navigation
```

其中：

- MVVM、UDF 和 Reducer 是相互配合的关系，而不是相互替代的关系。
- MVVM 确定整体职责划分。
- UDF 规范数据流转方向。
- Reducer 负责集中处理复杂状态转换。

### 3. Feature 内部完整数据流

```text
 User Interaction
        │
        ▼
     Screen
        │  UiEvent
        ▼
    ViewModel  ◀────────────  Repository / Global State  (Flow: data-driven updates)
        │
        ├──▶ UseCase ──▶ Repository ──▶ DataSource       (business operation)
        │       │
        │◀──────┘  AppResult / Flow<AppResult>
        │
        ▼
    UiMutation        (every input is mapped to a mutation)
        │
        ▼
    Reducer (optional)   or   _uiState.update { it.copy(...) }
        │
        ▼
    UiState (StateFlow)  -- includes pending UiEffect items
        │
        ▼
     Screen re-renders
        │
        └──▶ handles UiEffect ──▶ UiEvent.EffectConsumed ──▶ ViewModel
```

具体执行过程：

1. 用户在 Screen 中执行操作。
2. 若该操作只影响 UI 元素自身状态，或属于不需要业务逻辑的纯 UI 行为（如点击进入详情），由 Screen 直接处理（见六.5）；否则 Screen 将操作转换为 UiEvent，发送给 ViewModel。
3. ViewModel 接收并处理 UiEvent。
4. 若需要业务操作，ViewModel 调用 UseCase（简单场景下可直接调用 Repository 接口）。
5. UseCase 调用 Repository，Repository 通过 Data 层获取或保存数据。
6. 业务执行结果以 `AppResult` 返回 ViewModel；持续变化的数据以 Flow 推送。
7. ViewModel 把操作过程、执行结果和 Flow 推送统一映射为状态更新（使用 Reducer 的 Feature 映射为 UiMutation）。
8. 使用 Reducer 的 Feature，通过 `update { reducer.reduce(it, mutation) }` 原子地计算新状态；未使用 Reducer 的 Feature，通过 `update { it.copy(...) }` 更新。
9. Screen 观察最新 UiState 并重新渲染。
10. 若 UiState 中存在待消费的 UiEffect，Screen 按其 `EffectKind` 发出 `EffectConsumed`（`MESSAGE` 先处理后回传，`ACTION` 先回传后处理，见六.3），由 ViewModel 将其从 UiState 中移除。

UiEffect 是 UiState 的一部分，用于 Toast / Snackbar、业务结果触发的跳转等一次性反馈，不通过 Channel / SharedFlow 传递（见六.3）。

### 4. UDF 状态管理数据流

```text
 View ── UiEvent ──▶ ViewModel ──▶ UiMutation ──▶ Reducer (optional) ──▶ UiState ──▶ View
                         ▲
                         │ Flow (data-driven updates)
                         │
             Repository / Global State
```

一次性 UI 反馈的闭环：

```text
 View ◀── UiState (contains pending UiEffect items)
  │
  └── handles the effect, then sends UiEvent.EffectConsumed ──▶ ViewModel
```

状态管理规范：

- UiState 用于描述当前界面状态。
- UiEvent 用于描述用户操作和界面事件。
- UiEffect 用于描述一次性 UI 反馈，以待消费项的形式存在于 UiState 中。
- ViewModel 负责事件处理与状态更新，是 UiState 的唯一写入口。
- Reducer（按需）负责集中处理复杂状态转换，输入为 UiMutation。
- Screen 负责展示状态，并发送事件。
- 状态更新方向始终保持单向。

### 5. Clean Architecture 分层关系

```text
┌──────────────────────────────────────────────────┐
│                Presentation Layer                │
│                                                  │
│  Feature: Screen / ViewModel / UiState /         │
│           UiEvent / UiEffect / Reducer           │
│  App UI:  MainActivity / AppViewModel /          │
│           AppNavigation                          │
└────────────────────────┬─────────────────────────┘
                         │ depends on
                         ▼
┌──────────────────────────────────────────────────┐
│                   Domain Layer                   │
│                                                  │
│  Domain Model                                    │
│  UseCase                                         │
│  Repository Interface                            │
│  Business Rules                                  │
└────────────────────────▲─────────────────────────┘
                         │ implements the interfaces
┌────────────────────────┴─────────────────────────┐
│                    Data Layer                    │
│                                                  │
│  Repository Implementation                       │
│  Remote DataSource / Local DataSource            │
│  DTO / Entity / Mapper                           │
└──────────────────────────────────────────────────┘

Core Layer: infrastructure used only by the modules allowed in 4.2
App Layer:  composition root; aggregates the bindings declared in Data
            so Domain interfaces resolve to Data implementations (DI)
```

依赖原则：

- Presentation Layer 依赖 Domain Layer。
- Data Layer 实现 Domain Layer 定义的接口。
- Domain Layer 不依赖 Presentation Layer。
- Domain Layer 不依赖 Data Layer。
- App Layer 作为组合根，通过依赖与 Hilt 编译期聚合使 Domain 接口在运行时解析为 Data 实现；`:app` 不手写跨模块绑定。
- Core Layer 按四.2 的白名单为允许的模块提供基础设施；Domain 只能使用 `:core:common`。

### 6. Feature 之间的协作关系

```text
                    App Layer (:app)
  AppNavigation / AppCoordinator (optional) / Feature Assembly
                          │
        implements the callbacks exposed by each Feature
                          │
        ┌─────────────────┼─────────────────┐
        ▼                 ▼                 ▼
    Feature A         Feature B         Feature C
        │                 │                 │
        └─────────────────┼─────────────────┘
                          │   (no direct dependency among Features)
                          ▼
                    Domain Layer
            UseCase / Repository Interface
                          ▲
                          │ implements
                     Data Layer
```

Feature 之间不直接持有彼此的 ViewModel，也不互相依赖。

推荐协作方式：

- 共享业务数据：通过 Repository，各 Feature 以 Flow 观察，数据变化自动同步。
- 业务操作：通过 UseCase。
- 全局状态变化：通过共享状态数据源（见七.1）。
- 跨 Feature 流程协调：通过 AppCoordinator。
- 页面跳转：Feature 通过回调表达，由 AppNavigation 实现（见十）。
- UI 嵌入：由 `:app` 注入 Composable 插槽（见八）。

AppCoordinator 只负责流程协调，不替代各 Feature 内部的 ViewModel。

### 7. App 级别状态管理关系

```text
  Data Layer  (singleton data sources own the global state)
  SessionRepositoryImpl / UserPreferencesRepositoryImpl / NetworkStatusRepositoryImpl
                                  │ implements
                                  ▼
  Domain Layer  (interfaces expose Flow / StateFlow)
  SessionRepository / UserPreferencesRepository / NetworkStatusRepository
                                  │
          ┌───────────────────────┼───────────────────────┐
          ▼                       ▼                       ▼
    AppViewModel            Feature A VM            Feature B VM
    (AppUiState)            (own UiState)           (own UiState)
```

Global State 的所有权在 Data 层的单例数据源，经 Domain 接口暴露；AppViewModel 与各 Feature 的 ViewModel 是同级的订阅者，各自把需要的全局状态映射为自己的 UiState。

不同 Feature 可以订阅自己需要的全局状态，但不应该共享或修改彼此的内部 UiState。AppViewModel 只负责 App 壳层的状态，不管理各 Feature 的页面状态。

---

## 六、UI 状态管理规范

统一使用以下概念：UiState、UiEvent、UiEffect；使用 Reducer 的 Feature 另有 UiMutation。

### 1. UiState

表示当前界面（屏幕级）的完整状态。

例如：

- 页面加载状态（Loading / Success / Error / Empty）
- 当前列表数据
- 当前选中项
- 需要校验或提交的输入内容
- 待展示的对话框
- 待消费的一次性 UI 反馈（UiEffect，见六.3）

**建模规则**

- UiState 必须是不可变的 `data class`，集合使用只读类型，且发布后不得被原持有者修改；必要时在映射边界制作防御性拷贝。
- UiState 通过 `StateFlow` 对外只读暴露，由 ViewModel 内部更新，View 禁止直接修改。
- **互斥的状态用 sealed 类型表达**（如页面内容状态 Loading / Empty / Success / Error），**可叠加的状态用独立字段表达**（如 `isRefreshing`）。刷新时应保留已有内容，不应因刷新而丢弃已展示的数据。
- UiState 应尽可能描述当前界面渲染所需要的数据；可由已有字段推导的值用计算属性表达，不重复存储。
- UiState 中禁止持有 Context、View、Lambda、DTO、Entity、Throwable。`AppError` 本身不含 Throwable（见十二.1），可直接进入 UiState：这由类型结构保证，而不是靠调用方记得剥离。Throwable 不可序列化、不具备值相等语义（会让状态比较与重组判断失真），且可能间接持有重对象。
- 仅影响单个 UI 元素的状态（展开/收起、滚动位置、焦点、动画状态等）属于 UI 元素状态，由 UI 层自己管理，不进入 UiState（见六.5）。
- 高频输入（如文本框逐字输入）不应每次按键都经过异步链路再回写，否则可能出现光标跳动或输入延迟。建议由 UI 层持有输入状态，在提交或需要业务校验时再通过 UiEvent 交给 ViewModel；搜索框一类需要随输入触发业务的场景，由 UI 层持有文本，经去抖后以 UiEvent 交给 ViewModel。UI 层持有的输入状态用 `rememberSaveable`（或可保存的文本状态，如 `rememberTextFieldState`）自行应对配置变化与进程被杀。

**进程被杀后的恢复**

- 配置变化由 ViewModel 承担，状态自动保留。
- 进程被杀后，只需要恢复最小状态（路由参数、搜索关键字、选中项 ID 等 ViewModel 在业务上依赖的状态），应通过 `SavedStateHandle` 保存。仅由 UI 层持有的输入草稿，按上一节由 UI 层自行保存与恢复。UiState 不整体序列化保存，恢复后由 Repository 重新加载业务数据。
- 页面参数通过路由携带的简单标识获取（见十）。

### 2. UiEvent

表示由用户或 UI 产生、需要 ViewModel 处理的操作事件（意图）。

例如：

- Refresh
- ItemSelected
- InputSubmitted
- ConfirmClicked
- DialogDismissed
- EffectConsumed（回传 UiEffect 的消费结果）

建议使用 Sealed Interface 统一管理。

UiEvent 应明确表达用户意图或 UI 操作，不携带 View 等 UI 对象。

View 接收用户操作后，需要业务处理或会改变屏幕级 UiState 的，将对应事件发送给 ViewModel，由 ViewModel 统一处理；其余情况按六.5 由 View 自行处理。

### 3. UiEffect

表示由 ViewModel 发出的一次性 UI 反馈或动作。

**设计原则：ViewModel 发出的事件必须转化为 UiState 的更新。** 依据是 Android 官方架构指南对 UI 事件的建议（https://developer.android.com/topic/architecture/ui-layer/events）：ViewModel 产生的事件应转化为 UI 状态更新，这样配置变化后可以重现，也不会丢失。

因此，UiEffect 在本规范中是**状态化**的：它以带唯一 id、稳定合并 key 和语义类型的待消费项（`PendingEffect`）存放在 UiState 中，由 View 在处理后或处理前通过 `UiEvent.EffectConsumed(id)` 通知 ViewModel 将其移除。

**禁止**使用 Channel、SharedFlow 等旁路通道传递 UiEffect。UiEffect 的消费必须受 Lifecycle 控制：页面低于 `RESUMED` 时不得开始新的消费。提示类已开始的挂起消费应在 `ON_PAUSE` 时取消，未消费项保留到下次 `ON_RESUME`；动作类按至多一次语义在 `NonCancellable` 中立即完成，不受该取消规则影响。

**送达语义**

- 已入队的提示类 Effect 采用**至少一次**语义：页面不可见、配置变化期间保留，回到前台后重新尝试展示；处理函数必须幂等，允许重复展示。队列满时被明确拒绝的新提示未入队，不适用至少一次承诺，必须记录日志。
- 动作类 Effect 采用**至多一次**语义：先回传消费，再在 `NonCancellable` 且立即完成的上下文中执行导航等回调，避免返回页面时重复执行。由于消费后不再保留，进程死亡或回调异常可能造成动作丢失。
- 两类语义由 `EffectKind.MESSAGE / ACTION` 显式确定，不可由调用方临时猜测，也不承诺 exactly-once。
- 同时存在多个待消费项时，View 按入队顺序依次处理队首项。挂起式提示会阻塞后续项，因此 `decideEffectEnqueue` 必须把 `ACTION` 插入到第一个 `MESSAGE` 之前，保证已排队的提示不会阻塞后到的动作。
- `pendingEffects` 必须有界：同一 UiState 最多保留 32 项。入队前必须按 `(kind, key)` 合并：提示 key 表达可合并的文案类别，动作 key 表达目标与参数。合并发生在容量判断之前。
- 合并后仍满时，新提示被拒绝并记录日志，已入队项不变；新动作不得执行或静默丢弃，必须记录日志并设置 `effectRecoveryRequired`，保留原队列。UI 展示明确恢复状态，在原队列消费完后由用户重试原业务操作。
- 队列决策由六.6 的纯函数完成；ViewModel 在主线程串行执行“决策 → dispatch → 日志”，Reducer 不记录日志。任何来自后台线程的输入必须先切回主线程。
- 进程被杀后默认不保留未消费的 UiEffect；涉及金钱、权限或不可丢失业务的操作不得仅依赖 UiEffect，必须持久化业务事实。
- id 由 ViewModel 生成（如 `AtomicLong` 自增或 UUID），key 由业务语义稳定生成；Reducer 不生成 id 或 key，以保持纯函数。App 级全局提示复用同一套 PendingEffect 机制。

**什么应当、什么不应当是 UiEffect**

| 场景 | 建模方式 |
|---|---|
| Toast / Snackbar 等短暂提示 | UiEffect（`ShowMessage`） |
| 对话框（确认框、错误框） | **UiState**：用可空的 `dialog` 字段表示，关闭通过 UiEvent。对话框是持续性 UI，必须随状态恢复，**不得**建模为一次性 UiEffect |
| 业务结果导致的页面跳转（如保存成功后进入详情） | 优先把业务结果表达为状态，由 View 观察并调用导航回调；确实需要“命令式”跳转时使用 UiEffect（`NavigateTo(id)`），并按**先回传后处理**消费。**登录成功不得以此方式跳转**：它必须表达为 `SessionState.Authenticated`，由 AppViewModel 映射、AppNavigation 执行根图切换 |
| 纯 UI 行为的跳转（点击列表项进入详情） | 不经过 ViewModel，由 Screen 直接调用导航回调 |
| 复制到剪贴板、申请权限等需要系统组件的动作 | 由用户点击直接触发的，由 View 直接处理；由 ViewModel 的业务结果触发的，使用 UiEffect；权限申请的结果以 UiEvent 回传 ViewModel |

导航的整体规则见第十章。

### 4. Reducer 与 UiMutation

推荐数据流：

`UiEvent / 数据流推送 → ViewModel → UiMutation → Reducer → New UiState → View`

定义与约束见二.4。

**统一的状态写入口**

ViewModel 中所有状态变更（用户事件、异步结果、Flow 推送、UiEffect 的入队与消费）**必须**经过同一个写入口，并通过 `MutableStateFlow.update {}` 原子完成。实现上推荐把该入口实现为 `writeState { ... }` 并由 `dispatch(mutation)` 委托给它；示例见六.6：

- **禁止**使用 `_uiState.value = reduce(_uiState.value, m)` 或 `_uiState.value = _uiState.value.copy(...)` 这类“读取、计算、写回”的非原子写法。多个协程并发更新时，较早完成的更新会被覆盖而丢失。
- 需要基于当前状态计算的新值（如 Effect 队列决策）必须在 `update {}` 内部读取并计算，禁止在外部读出快照后整体替换。
- `update {}` 的 lambda 在并发冲突时会被重试，所以 Reducer 与队列决策函数都必须是纯函数；日志等副作用只能在 `update {}` 之后执行。
- 未使用 Reducer 的 Feature 同样必须使用 `update {}`。

**异步操作示例（Refresh）**

1. 用户触发刷新，ViewModel 接收 `UiEvent.Refresh`（若已有刷新在进行中则直接丢弃，见六.5 的事件并发策略）。
2. ViewModel 发出 `RefreshStarted`，Reducer 把 `isRefreshing` 置为 true；若当前处于整页错误，同时回到 Loading（保证“刷新中”与“整页错误”不并存）。
3. ViewModel 调用 UseCase。
4. 成功：ViewModel 发出 `RefreshFinished`；新数据通过 Repository 的 Flow 推送，ViewModel 把推送映射为 `ItemsLoaded`。
5. 失败：ViewModel 发出 `LoadFailed`（已有内容时保留旧内容；没有内容时进入整页错误，Reducer 同时结束刷新态），入队一个错误提示的 UiEffect，并发出 `RefreshFinished`（幂等）。
6. View 根据最新 UiState 更新界面。

字段间的不变式必须在**所有**可能使状态进入受约束取值（如整页错误）的路径上维持，而不仅是 `RefreshStarted`：观察流的失败可能恰好发生在刷新期间，所以 `LoadFailed` 在进入整页错误时同时结束刷新态。

这样可以将业务执行和状态转换分开管理，使状态更新更加清晰，也更容易进行单元测试。

### 5. 事件的处理归属

并非所有交互都要经过 ViewModel。按下表判断：

| 交互类型 | 处理方 | 示例 |
|---|---|---|
| 仅修改 UI 元素自身状态 | UI 层（`remember` / 状态持有者） | 展开/收起、滚动、焦点、局部动画 |
| 纯 UI 行为，不需要业务逻辑 | Screen 直接处理 | 点击列表项进入详情、拉起系统分享面板 |
| 需要业务逻辑，或会改变屏幕级 UiState | UiEvent → ViewModel | 刷新、提交表单、收藏、删除 |

这样可避免把“展开/收起”之类的状态也送入 ViewModel 和 Reducer 所带来的过度抽象。

**事件并发策略**

同一事件可能被连续或并发触发（快速连点刷新、重复提交、快速切换筛选）。ViewModel **必须**为每类会启动异步操作的事件显式选择并发策略，默认约定如下：

| 事件类型 | 默认策略 | 实现要点 |
|---|---|---|
| 刷新 / 加载类 | 进行中丢弃 | 持有进行中任务的 Job，启动前检查 `job?.isActive == true`，进行中直接返回 |
| 查询 / 切换类（筛选、搜索） | latest-wins | 持有上一个任务的 Job，启动新任务前取消旧任务；或用 `flatMapLatest` / `collectLatest` 表达 |
| 提交 / 写入类 | 进行中丢弃 + UI 禁用 | 同样以 Job 判断进行中；按钮随 UiState 禁用只是体验层面的辅助，不能代替 ViewModel 内的判断（两次点击可能发生在重组之前） |

**实现约束**

- “检查进行中”与“标记进行中”之间不得有挂起点，也不得依赖具体 Dispatcher 的“立即执行”特性（生产环境的 `Dispatchers.Main.immediate` 会立即执行，测试环境的 `StandardTestDispatcher` 不会）。因此先同步地检查并标记（持有 Job，或同步置位），再启动协程。
- 用于渲染的状态字段（如 `isRefreshing`）不兼作并发判断：Reducer 为维护不变式可能提前复位它（见六.6 的 `LoadFailed`），而此时任务仍在进行。
- UiEvent 由 View 在主线程发送，`onEvent` 不是线程安全入口；如有来自后台线程的事件，必须先切回主线程。

所选策略应在 ViewModel 测试中覆盖：连续触发只产生预期次数的业务调用，并且在 `StandardTestDispatcher` 下同样成立（见十四.2）。

### 6. 参考实现

以下为参考实现，用于说明语义，不要求逐字照搬；但状态写入口唯一、原子更新、Reducer 为纯函数、UiEffect 状态化、队列有界和失败可见这些行为必须一致。示例把队列决策放入 `update {}` 内部，日志放在更新之后；任何实现都必须保持同样的原子性，不得先读取 `_uiState.value` 再整体替换。未使用 Reducer 的 Feature，仍需复用同一队列策略，并通过同一个 `writeState { }` 入口更新。

```kotlin
// ===== :core:ui =====
const val MAX_PENDING_EFFECTS: Int = 32
const val MAX_BLOCKED_ACTIONS: Int = 32

enum class EffectKind { MESSAGE, ACTION }

data class PendingEffect<out E : Any>(
    val id: Long,
    val key: String,
    val kind: EffectKind,
    val effect: E,
)

enum class EnqueueOutcome { ENQUEUED, MERGED, MESSAGE_REJECTED, ACTION_BLOCKED, ACTION_OVERFLOW }

data class EnqueueDecision<out E : Any>(
    val effects: List<PendingEffect<E>>,
    val blockedActions: List<PendingEffect<E>>,
    val outcome: EnqueueOutcome,
)

// 纯函数：只计算新队列，不记录日志、不执行动作、不修改传入列表
// 动作类优先于提示类：插入到第一个 MESSAGE 之前，避免被挂起的 Snackbar 阻塞
fun <E : Any> decideEffectEnqueue(
    current: List<PendingEffect<E>>,
    blockedActions: List<PendingEffect<E>>,
    pending: PendingEffect<E>,
): EnqueueDecision<E> {
    if ((current + blockedActions).any { it.kind == pending.kind && it.key == pending.key }) {
        return EnqueueDecision(current, blockedActions, EnqueueOutcome.MERGED)
    }
    if (current.size < MAX_PENDING_EFFECTS) {
        val next = if (pending.kind == EffectKind.ACTION) {
            val index = current.indexOfFirst { it.kind == EffectKind.MESSAGE }
            if (index < 0) current + pending
            else current.toMutableList().apply { add(index, pending) }
        } else {
            current + pending
        }
        return EnqueueDecision(next, blockedActions, EnqueueOutcome.ENQUEUED)
    }
    return when (pending.kind) {
        EffectKind.MESSAGE ->
            EnqueueDecision(current, blockedActions, EnqueueOutcome.MESSAGE_REJECTED)
        EffectKind.ACTION ->
            if (blockedActions.size < MAX_BLOCKED_ACTIONS) {
                EnqueueDecision(current, blockedActions + pending, EnqueueOutcome.ACTION_BLOCKED)
            } else {
                EnqueueDecision(current, blockedActions, EnqueueOutcome.ACTION_OVERFLOW)
            }
    }
}

// 恢复：把被阻塞的动作按顺序重新入队；仍无空间的继续保留，避免静默丢弃
fun <E : Any> recoverBlockedActions(
    current: List<PendingEffect<E>>,
    blockedActions: List<PendingEffect<E>>,
): EnqueueDecision<E> {
    var effects = current
    val remaining = mutableListOf<PendingEffect<E>>()
    blockedActions.forEach { blocked ->
        val decision = decideEffectEnqueue(effects, emptyList(), blocked)
        when (decision.outcome) {
            EnqueueOutcome.ENQUEUED -> effects = decision.effects
            EnqueueOutcome.ACTION_OVERFLOW, EnqueueOutcome.ACTION_BLOCKED -> remaining += blocked
            EnqueueOutcome.MERGED, EnqueueOutcome.MESSAGE_REJECTED -> Unit
        }
    }
    return EnqueueDecision(
        effects = effects,
        blockedActions = remaining,
        outcome = if (remaining.isEmpty()) EnqueueOutcome.ENQUEUED else EnqueueOutcome.ACTION_BLOCKED,
    )
}

enum class EffectHandleFailure { NONE, ACTION_FAILED, MESSAGE_FAILED }

@Composable
fun <E : Any> HandlePendingEffects(
    effects: List<PendingEffect<E>>,
    onConsumed: (id: Long) -> Unit,
    onHandleFailure: (id: Long, failure: EffectHandleFailure) -> Unit,
    handle: suspend (E) -> Unit,
) {
    // 协程可能长时间挂起（如等待 Snackbar 消失），期间回调可能已变化，所以读取最新值
    val currentOnConsumed by rememberUpdatedState(onConsumed)
    val currentOnHandleFailure by rememberUpdatedState(onHandleFailure)
    val currentHandle by rememberUpdatedState(handle)
    val scope = rememberCoroutineScope()

    val first = effects.firstOrNull() ?: return      // 一次只处理队首
    LifecycleResumeEffect(first.id) {               // 仅在 ON_RESUME 后消费，ON_PAUSE 时取消
        val job = scope.launch {
            if (first.kind == EffectKind.ACTION) {
                currentOnConsumed(first.id)           // 先消费，避免返回页面时重复执行
                // 动作在不可取消上下文中立即完成；此类动作不得挂起、不得执行耗时操作
                try {
                    withContext(NonCancellable) { currentHandle(first.effect) }
                } catch (e: CancellationException) {
                    throw e
                } catch (e: Exception) {
                    // 已消费，至多一次语义下不得自动重放；必须上报，由业务决定是否重新触发
                    currentOnHandleFailure(first.id, EffectHandleFailure.ACTION_FAILED)
                }
            } else {
                try {
                    currentHandle(first.effect)       // 中途被 ON_PAUSE 取消则保留，下次重新处理
                } catch (e: CancellationException) {
                    throw e
                } catch (e: Exception) {
                    // 提示未消费，按至少一次语义保留在队首，等待下次 ON_RESUME 重试
                    currentOnHandleFailure(first.id, EffectHandleFailure.MESSAGE_FAILED)
                    return@launch
                }
                currentOnConsumed(first.id)
            }
        }
        onPauseOrDispose { job.cancel() }
    }
}
```

```kotlin
// ===== :feature:home —— UiState：不可变，描述界面渲染所需的全部数据 =====
internal data class HomeUiState(
    val content: HomeContent = HomeContent.Loading,    // 互斥的页面级状态
    val isRefreshing: Boolean = false,                 // 可叠加的状态
    val contentError: AppError? = null,                // 保留旧内容时的非阻断错误，不得静默失败
    val pendingEffects: List<PendingEffect<HomeUiEffect>> = emptyList(),
    val blockedActions: List<PendingEffect<HomeUiEffect>> = emptyList(),
    val effectRecoveryRequired: Boolean = false,       // 动作被阻塞时必须进入明确恢复状态
)

internal sealed interface HomeContent {
    data object Loading : HomeContent
    data object Empty : HomeContent
    data class Success(val items: List<HomeItemUi>) : HomeContent
    data class Error(val error: AppError) : HomeContent
}

// UiEvent：View -> ViewModel，表达用户意图
internal sealed interface HomeUiEvent {
    data object Refresh : HomeUiEvent
    data object Retry : HomeUiEvent
    data object RecoverBlockedActions : HomeUiEvent
    data class EffectHandleFailed(val id: Long, val failure: EffectHandleFailure) : HomeUiEvent
    data class EffectConsumed(val id: Long) : HomeUiEvent
}

// UiEffect：状态化的一次性反馈，存放在 UiState 中，消费后移除
internal sealed interface HomeUiEffect {
    data class ShowMessage(val text: UiText) : HomeUiEffect          // EffectKind.MESSAGE
    data class OpenProfile(val userId: String) : HomeUiEffect        // EffectKind.ACTION
}

// UiMutation：ViewModel -> Reducer 的状态变更指令（仅使用 Reducer 时）
// 入队不通过“先读快照再整体替换”的 mutation，而由 ViewModel 在 update 内调用 decideEffectEnqueue
internal sealed interface HomeMutation {
    data object RefreshStarted : HomeMutation
    data object RefreshFinished : HomeMutation
    data class ItemsLoaded(val items: List<HomeItemUi>) : HomeMutation
    data class LoadFailed(val error: AppError) : HomeMutation
    data class EffectConsumed(val id: Long) : HomeMutation
    data object BlockedActionsRecovered : HomeMutation
    data object EffectRecoveryRequired : HomeMutation
    data object EffectRecoveryCleared : HomeMutation
}
```

```kotlin
// ===== Reducer：纯函数，不做任何副作用 =====
internal object HomeReducer {
    fun reduce(state: HomeUiState, mutation: HomeMutation): HomeUiState = when (mutation) {
        HomeMutation.RefreshStarted -> state.copy(
            isRefreshing = true,
            contentError = null,
            // 不变式：“刷新中”与“整页错误”不并存；从整页错误重试时回到 Loading
            content = if (state.content is HomeContent.Error) HomeContent.Loading
                      else state.content,
        )
        HomeMutation.RefreshFinished -> state.copy(isRefreshing = false)
        is HomeMutation.ItemsLoaded -> state.copy(
            content = if (mutation.items.isEmpty()) HomeContent.Empty
                      else HomeContent.Success(mutation.items),
            contentError = null,
        )
        is HomeMutation.LoadFailed ->
            if (state.content is HomeContent.Success) {
                // 保留旧内容，但必须显示非阻断错误；观察流失败也不能静默
                state.copy(contentError = mutation.error)
            } else {
                // 没有内容时才进入整页错误，并同时结束刷新态
                state.copy(
                    content = HomeContent.Error(mutation.error),
                    isRefreshing = false,
                    contentError = null,
                )
            }
        // 队列决策必须基于 update 内最新状态完成，避免“读取旧快照再整体替换”
        is HomeMutation.EffectConsumed ->
            state.copy(pendingEffects = state.pendingEffects.filterNot { it.id == mutation.id })
        HomeMutation.BlockedActionsRecovered -> {
            val decision = recoverBlockedActions(state.pendingEffects, state.blockedActions)
            state.copy(
                pendingEffects = decision.effects,
                blockedActions = decision.blockedActions,
                effectRecoveryRequired = decision.outcome == EnqueueOutcome.ACTION_BLOCKED,
            )
        }
        HomeMutation.EffectRecoveryRequired -> state.copy(effectRecoveryRequired = true)
        HomeMutation.EffectRecoveryCleared -> state.copy(effectRecoveryRequired = false)
    }
}
```

```kotlin
// ===== ViewModel =====
@HiltViewModel
internal class HomeViewModel @Inject constructor(
    private val observeItems: ObserveItemsUseCase,      // operator fun invoke(): Flow<AppResult<List<Item>>>
    private val refreshItems: RefreshItemsUseCase,      // suspend operator fun invoke(): AppResult<Unit>
    private val logger: Logger,                         // warn(message: String), error(message: String)
) : ViewModel() {

    private val _uiState = MutableStateFlow(HomeUiState())
    val uiState: StateFlow<HomeUiState> = _uiState.asStateFlow()

    private val effectIds = AtomicLong()
    private var observeJob: Job? = null                  // 观察流可由 Retry 显式重启
    private var refreshJob: Job? = null                  // 并发标记，不与渲染字段 isRefreshing 混用

    init {
        startObserving()
    }

    @MainThread
    private fun startObserving() {
        val previous = observeJob
        previous?.cancel()
        observeJob = viewModelScope.launch {
            // 等旧收集完全结束，避免 Retry 后出现短暂的双收集
            previous?.join()
            // 非瞬态错误不自动重订阅，必须通过 Retry 或状态代次变化显式恢复
            observeItems().resubscribeOnFailure().collect { result ->
                when (result) {
                    is AppResult.Success -> dispatch(HomeMutation.ItemsLoaded(result.data.map(Item::toUi)))
                    is AppResult.Failure -> dispatch(HomeMutation.LoadFailed(result.error))
                }
            }
        }
    }

    @MainThread
    fun onEvent(event: HomeUiEvent) {
        when (event) {
            HomeUiEvent.Refresh -> refresh()
            HomeUiEvent.Retry -> retry()
            HomeUiEvent.RecoverBlockedActions -> dispatch(HomeMutation.BlockedActionsRecovered)
            is HomeUiEvent.EffectHandleFailed -> {
                // 消费失败只记录；动作类已消费不得重放，提示类仍留在队首等待恢复
                logger.warn(
                    "Effect handling failed: id=${event.id}, kind=${event.failure}",
                )
            }
            is HomeUiEvent.EffectConsumed -> dispatch(HomeMutation.EffectConsumed(event.id))
        }
    }

    private fun retry() {
        if (refreshJob?.isActive == true) return
        startObserving()
        refresh()
    }

    private fun refresh() {
        if (refreshJob?.isActive == true) return
        dispatch(HomeMutation.RefreshStarted)

        // 先创建并保存 LAZY Job，再启动；检查与标记之间没有挂起点，也不依赖 Main.immediate
        val job = viewModelScope.launch(start = CoroutineStart.LAZY) {
            try {
                when (val result = refreshItems()) {
                    is AppResult.Success -> Unit        // 新数据由上面的 Flow 推送
                    is AppResult.Failure -> {
                        dispatch(HomeMutation.LoadFailed(result.error))
                        enqueueEffect(
                            key = "home.refresh.failure",
                            kind = EffectKind.MESSAGE,
                            effect = HomeUiEffect.ShowMessage(result.error.toUiText()), // Feature 业务错误映射
                        )
                    }
                }
            } finally {
                dispatch(HomeMutation.RefreshFinished)
            }
        }
        refreshJob = job
        job.start()
    }

    @MainThread
    private fun enqueueEffect(key: String, kind: EffectKind, effect: HomeUiEffect) {
        // 只生成 id 与 pending 项；容量、合并、动作优先都在 update 内基于最新状态决定
        val pending = PendingEffect(effectIds.getAndIncrement(), key, kind, effect)
        var outcome: EnqueueOutcome? = null

        // 状态变更统一走 writeState 这一唯一入口；决策与写入在同一次原子更新内完成
        writeState { state ->
            val decision = decideEffectEnqueue(state.pendingEffects, state.blockedActions, pending)
            outcome = decision.outcome
            state.copy(
                pendingEffects = decision.effects,
                blockedActions = decision.blockedActions,
                effectRecoveryRequired = decision.outcome == EnqueueOutcome.ACTION_BLOCKED ||
                    decision.outcome == EnqueueOutcome.ACTION_OVERFLOW,
            )
        }

        // 日志在更新之后执行，避免副作用进入 update lambda；update 重试只重复计算，不会重复记录
        when (outcome) {
            EnqueueOutcome.MESSAGE_REJECTED ->
                logger.warn("Pending message rejected because the effect queue is full: $key")
            EnqueueOutcome.ACTION_BLOCKED, EnqueueOutcome.ACTION_OVERFLOW ->
                logger.error("Pending action blocked because the effect queue is full: $key")
            EnqueueOutcome.ENQUEUED, EnqueueOutcome.MERGED, null -> Unit
        }
    }

    // 唯一状态写入口：所有变更都必须经由 writeState 的原子 update
    private inline fun writeState(transform: (HomeUiState) -> HomeUiState) {
        _uiState.update(transform)
    }

    // 使用 Reducer 的变更同样只经过唯一入口
    private fun dispatch(mutation: HomeMutation) {
        writeState { HomeReducer.reduce(it, mutation) }
    }
}
```

```kotlin
// ===== Screen =====
@Composable
internal fun HomeScreen(
    onOpenProfile: (userId: String) -> Unit,           // 跨 Feature 需求以回调表达，由 :app 实现
    viewModel: HomeViewModel = hiltViewModel(),
) {
    val state by viewModel.uiState.collectAsStateWithLifecycle()
    val snackbarHostState = remember { SnackbarHostState() }
    val context = LocalContext.current

    HandlePendingEffects(
        effects = state.pendingEffects,
        onConsumed = { id -> viewModel.onEvent(HomeUiEvent.EffectConsumed(id)) },
        onHandleFailure = { id, failure -> viewModel.onEvent(HomeUiEvent.EffectHandleFailed(id, failure)) },
    ) { effect ->
        when (effect) {
            is HomeUiEffect.ShowMessage -> snackbarHostState.showSnackbar(effect.text.asString(context))
            is HomeUiEffect.OpenProfile -> onOpenProfile(effect.userId)
        }
    }

    HomeScreenContent(
        state = state,
        snackbarHostState = snackbarHostState,
        onRefresh = { viewModel.onEvent(HomeUiEvent.Refresh) },
        onRetry = { viewModel.onEvent(HomeUiEvent.Retry) },
        onRecoverBlockedActions = { viewModel.onEvent(HomeUiEvent.RecoverBlockedActions) },
        onItemClick = onOpenProfile,                   // 纯 UI 行为的导航：不经过 ViewModel
    )
}
```

---

## 七、全局状态与 Feature 状态

### 1. Global State

用于管理真正属于整个 App 的状态。

例如：

- 用户登录状态（会话）。
- 全局主题。
- 全局配置。
- 全局网络状态。

**所有权与暴露方式**

- Global State 的所有者是 Data 层中的**单例数据源**（如 `SessionRepositoryImpl`），由其持有 `StateFlow`，并通过 Domain 层的接口（如 `SessionRepository.sessionState`）暴露给上层。
- Global State **不得**由任何 ViewModel（包括 AppViewModel）持有。ViewModel 受页面或 Activity 生命周期限制；同时，Feature 模块也不得为获取全局状态而依赖 `:app`。
- AppViewModel 与各 Feature 的 ViewModel 是同级的订阅者，各自通过 UseCase 或 Repository 接口订阅所需的全局状态，并映射为自己的 UiState。

```kotlin
// :domain —— 会话失败是显式状态，不通过异常通道或真假默认值表达
// generation 必须在所有变体上可见，供协程与 Worker 判断是否过期
sealed interface SessionState {
    val generation: Long

    data class Loading(override val generation: Long) : SessionState
    data class Authenticated(
        override val generation: Long,
        val accountId: String,
    ) : SessionState
    data class Unauthenticated(override val generation: Long) : SessionState
    data class Unavailable(override val generation: Long) : SessionState
}
```

`generation` 在登录、显式登出和账号切换时**先递增**，再发布新的 `SessionState`；因此任何旧协程、旧缓存写入或旧 Worker 都能通过“自身代次不等于当前代次”判定失效。`Loading` 与 `Unavailable` 都不得进入受保护内容。`Unavailable` 用于存储读取失败等无法判定会话的情况：App 显示可重试的恢复界面，**不得直接跳转登录、清除令牌或把用户当成已登录**。只有显式登出或刷新被服务端拒绝才能进入 `Unauthenticated`。

| 全局状态 | 数据源（Data 层，单例） | Domain 暴露 | 典型订阅方 |
|---|---|---|---|
| 登录会话 | `SessionRepositoryImpl` | `SessionRepository.sessionState` | AppViewModel、需要用户信息的 Feature |
| 主题 / 语言 | `UserPreferencesRepositoryImpl`（基于 DataStore） | `UserPreferencesRepository.preferences` | AppViewModel |
| 全局配置 / 开关 | `AppConfigRepositoryImpl` | `AppConfigRepository.config` | 各 Feature |
| 网络状态 | `NetworkStatusRepositoryImpl`（基于 `:core:network` 的监测能力） | `NetworkStatusRepository.status` | AppViewModel、各 Feature |

不同 Feature 可以订阅自己需要的全局状态，但不应该随意修改其他 Feature 的内部状态。对全局状态的修改，只能通过其 Repository / UseCase 提供的操作完成（如 `LogoutUseCase`）。

**账号隔离与登出/切换**

- 所有账号相关的数据库行、DataStore 项、内存缓存、outbox 和 Worker 输入必须携带 `accountId`；使用独立数据库时也必须验证当前账号，不能以“单用户设备”为隐含假设。
- 登录、显式登出和账号切换必须递增会话 `generation`。Repository、Worker 与上行同步在写入或上传前必须同时校验 `accountId + generation`，防止旧任务污染新账号。
- 登出/切换顺序必须明确：先停止接收新的受保护操作并失效当前代次，再取消账号相关协程与 WorkManager 唯一任务，随后按数据保留策略清理内存缓存和本地数据。WorkManager 取消是异步的，Worker 仍必须在执行前后重新校验代次。
- 全局 Repository 可为 Singleton，但账号中间状态不得无作用域泄漏；保留离线数据时必须按账号隔离，不得把旧账号 outbox 上传到已登录的新账号。
- 上述路径必须有账号 A → 登出 → 账号 B、账号 A → 直接切换账号 B、进程死亡后恢复和登出期间 Worker 重复执行的集成测试。

对于跨页面共享的业务数据，优先使用 Repository 或共享业务状态数据源，不应简单地把所有业务数据都放入 Global State。

### 2. Feature State

每个 Feature 独立管理自己的 UI 状态。

例如：

- 页面加载状态。
- 当前列表数据。
- 当前选中项。
- 功能内部交互状态。

展开/收起等仅影响单个 UI 元素的状态由 UI 层管理，不属于 Feature State（见六.5）。

基本原则：

- 全局状态在应用级别（Application 作用域）统一管理，局部状态由对应 Feature 管理。
- **禁止**将所有 Feature 的 UiState 集中到一个 AppUiState 中。AppUiState 只包含 App 壳层所需的状态（启动状态、会话对应的根界面、主题、全局提示等）。
- Feature 内部状态**必须**由对应 Feature 的 ViewModel 维护，避免不同 Feature 之间出现不必要的状态耦合。

---

## 八、Feature 之间的通信规范

Feature 之间**不得**直接持有彼此的 ViewModel，也不得互相依赖。这一点由模块依赖规则在编译期保证（见四.2）。

推荐通信方式：

| 需求 | 方式 |
|---|---|
| 共享业务数据 | 通过 Repository。把数据归属到统一的 Domain / Repository，各 Feature 以 Flow 观察，数据变化自动同步 |
| 业务操作 | 通过 UseCase |
| 全局状态变化 | 通过共享状态数据源（见七.1） |
| 跨功能流程协调 | 通过 AppCoordinator（见九.3） |
| 页面跳转 | Feature 通过自己暴露的导航回调表达，由 AppNavigation 实现（见十） |
| 一次性跨模块通知 | 不建立通用事件总线。优先把通知对应的业务事实建模为 Repository 的数据流（如“资料已更新”体现为 `ProfileRepository` 的数据变化）；确需一次性通知时，在 Domain 层定义明确的事件接口，并写明送达语义 |
| UI 嵌入（A 功能的页面中展示 B 功能的一块界面） | 由 `:app` 以 Composable 插槽（slot）参数的形式注入，Feature 之间不互相引用 |

补充规则：

- **禁止**使用全局事件总线（EventBus、全局 SharedFlow 等）作为通用通信手段。
- 避免 Feature 之间形成双向依赖。
- 如果多个 Feature 需要访问相同的业务数据，应考虑将其归属到统一的 Domain 和 Repository 中，而不是让一个 Feature 直接访问另一个 Feature 的内部实现。
- Feature 之间应通过稳定的接口通信，避免直接依赖具体实现。

---

## 九、App 层组件与 AppCoordinator

App 层包含多个组件，职责必须分开，避免相互重叠。

### 1. 组件职责

| 组件 | 职责 | 不负责 |
|---|---|---|
| Application Entry | DI 根（如 `@HiltAndroidApp`）、全局初始化（日志、崩溃上报、WorkManager 配置等） | 业务逻辑 |
| MainActivity | 单 Activity 宿主：承载 Compose 根、应用主题、窗口与系统栏配置 | 业务逻辑、导航决策 |
| AppViewModel | 聚合 App 壳层所需的 UI 状态（AppUiState）：启动状态、会话对应的根界面、主题、全局提示 | 持有全局状态的所有权；承载任何 Feature 的状态 |
| AppNavigation | 根 NavHost 与路由表；装配各 Feature 的导航图；实现各 Feature 对外暴露的导航回调；根据会话状态切换根导航图 | Feature 内部页面之间的导航 |
| AppCoordinator（按需） | 多步骤的跨 Feature 流程编排（见九.3） | 持有 UiState；被 Feature 依赖；替代 ViewModel |
| Feature Assembly | `:app` 中的导航图装配与应用级配置；Hilt 绑定由各模块声明并由编译期自动聚合 | 业务逻辑；手写跨模块 DI 绑定 |

### 2. 与 Feature 的交互规则

- App 层可以依赖所有 Feature，但 Feature **不得**依赖 App 层。
- Feature 对外的需求（跨 Feature 跳转、流程结束通知等）通过自己公开的回调参数表达，由 App 层实现。这是依赖倒置：Feature 无需知道其他 Feature 的存在。
- AppNavigation 实现这些回调；AppCoordinator 在回调之上编排多步骤流程。两者都只通过 Feature 公开的路由与回调与其交互，不访问 Feature 的内部类型。
- 全局状态不经由 AppViewModel 传递给 Feature：Feature 自行通过 Domain 接口订阅（见七.1）。

### 3. AppCoordinator

负责无法用单一 Repository 状态和导航回调表达的跨 Feature 多步骤流程。

**引入条件。** 同时满足以下两点才引入，否则不创建：

1. 流程涉及两个及以上 Feature，且包含多个有顺序或条件约束的步骤，例如“支付完成 → 订单页 → 刷新历史”；
2. 无法仅靠“Repository 共享数据 + 导航回调”完成。

**唯一所有权边界**

- **AppViewModel + AppNavigation 独占会话失效的 UI 处理**：根图切换、清栈以及受保护深链的暂存与恢复。Data 层负责写入 `SessionState`，Feature 只做降级展示；基础行为不依赖 Coordinator，不得形成第二条处理链。
- Coordinator 只编排额外的跨 Feature 流程。业务条件、校验和共享业务规则属于 Domain UseCase；Coordinator 只决定流程顺序并产生导航决策。
- AppNavigation 接收全部 Feature 回调，并在满足九.3 引入条件时转交 Coordinator；否则直接导航。Coordinator 不接收 Feature 回调本身，只返回明确 sealed result / navigation decision（仅含公开 Route、ID 和流程状态），由 AppNavigation 执行。不得使用无类型的全局事件总线。

**装配、作用域与恢复**

- Coordinator 位于 `:app`，由 Hilt 构造函数注入，禁止手动创建。需要保留内存流程状态时使用 `@ActivityRetainedScoped`；无状态流程不加作用域。禁止用 Singleton 保存可能跨账号泄漏的流程中间态。
- ActivityRetained 状态只能跨配置变化，不能声称可跨进程死亡。需要跨进程恢复的流程必须把最小业务进度持久化到 Domain Repository；否则必须在进程死亡后明确取消并安全重启，不得假装继续。
- 会话代次变化必须取消或失效旧流程。Coordinator 不持有任何 Feature UiState、NavController、Composable 或 Feature 内部类型，也不替代 Feature ViewModel。
- 每个 Coordinator 必须测试步骤顺序、取消、重复回调、会话切换和进程恢复策略；其公开输入输出契约纳入 REV-017。

AppCoordinator 应优先组合 Repository 和 UseCase，避免成为“万能协调类”（见十六.1）。

---

## 十、Navigation Architecture

统一管理应用导航。

**App Navigation**（位于 `:app`）：

管理应用顶层导航，包括根导航图、主页面切换、应用级路由和跨 Feature 导航。它负责装配各 Feature 的导航图、实现公开回调、执行 Coordinator 的导航决策，并独占 NavController 清栈与根图切换。

**Feature Navigation**（位于各 Feature 内部）：

管理功能内部导航，例如同一个功能内部的页面跳转。

**对外契约**

- Feature 只能公开四.3 定义的契约：`XxxRoute`、`NavGraphBuilder.xxxGraph(...)`、按需 `xxxSlot(...)` 与按需 `XxxDeepLinks`；其余页面与内部路由一律 `internal`。
- Feature 需要跳转到其他 Feature 时，不引用对方的路由，而是在 `xxxGraph(...)` 中声明回调参数（如 `onOpenProfile(userId)`）；回调由 `:app` 实现，并转换为对目标路由的导航。因此 Feature 之间保持零依赖，App 层也不依赖 Feature 的内部页面实现。
- 跨 Feature UI 嵌入只能由 `:app` 调用目标 Feature 的公开 `xxxSlot` 并注入宿主 Feature 的 Composable slot 参数；宿主与目标 Feature 仍不得互相依赖。
- 当前基线固定使用 Navigation Compose 类型安全路由，不以 Navigation 3 或其他导航库作为并行选项。

```kotlin
// :feature:home —— 对外公开的导航契约
@Serializable data object HomeRoute

fun NavGraphBuilder.homeGraph(
    onOpenProfile: (userId: String) -> Unit,    // 跨 Feature 需求以回调表达
) {
    composable<HomeRoute> { HomeScreen(onOpenProfile = onOpenProfile) }
}

// :app —— AppNavigation：装配并实现回调
NavHost(navController, startDestination = HomeRoute) {
    homeGraph(onOpenProfile = { id -> navController.navigate(ProfileRoute(id)) })
    // navigateUp() 返回 Boolean，不能直接适配 (() -> Unit)；必须用 lambda 丢弃返回值
    profileGraph(onBack = { navController.navigateUp() })
}
```

**参数与恢复**

- 导航参数应尽可能使用简单、可序列化的数据标识（如 ID），避免在路由之间直接传递复杂业务对象；目标页面凭 ID 通过 UseCase / Repository 获取数据。
- ViewModel 通过 `SavedStateHandle`（或导航库提供的类型安全读取方式）获取路由参数，使参数在进程被杀后可以恢复。
- 需要写入 `SavedStateHandle` 的深链目标使用经过长度限制的规范 URI 字符串或原始 ID；不得直接保存仅有 kotlinx `@Serializable`、但不符合 SavedStateHandle 支持类型的路由对象。恢复后必须重新解析和校验。

**触发与边界**

- 页面导航与业务逻辑保持分离。Feature ViewModel 不得持有 NavController 或导航库类型。
- 导航由谁触发，遵循六.3 与六.5：纯 UI 行为由 Screen 直接调用回调；业务结果触发的跳转表达为状态或状态化的 UiEffect。
- AppCoordinator 不直接操作 NavController，只返回由 AppNavigation 执行的导航决策。

**登录状态与导航权限**

- 登录状态只由 AppViewModel + AppNavigation 处理：AppViewModel 订阅 `SessionRepository.sessionState` 并映射根界面状态；`Loading` 显示启动/加载界面，`Unavailable` 显示可重试的会话恢复界面，`Unauthenticated` 进入认证流程，`Authenticated` 进入主流程。
- 只有 AppNavigation 执行登录根图切换与清栈。Feature 不自行判断登录状态来决定跳转；Coordinator 不得另建会话过期处理链。

**深层链接**

- Manifest 只由 `:app` 注册统一 scheme/host 入口；具体路径 pattern、参数约束和解析由对应 Feature 的公开 `XxxDeepLinks` 提供，AppNavigation 据此建立注册表并交给导航图，禁止在 Manifest 与 Feature 内复制两套路径。
- 需要登录才能访问的深层链接：先暂存规范化后的 URI 目标。该暂存属于 **AppUiState**（不是七.1 的 Global State），由 AppViewModel 通过 `SavedStateHandle` 保存。AppNavigation 只读取并请求清除；实际清除必须经 AppViewModel 的 UiEvent 回调完成，不得由 UI 直接修改状态。会话变为已登录后消费并清除；登录被取消、失败或进入 `Unavailable` 时不得执行受保护目标。
- 深层链接携带的参数必须校验：只接受注册表中的路由与白名单 ID 格式，限制长度和字符集，并在使用前重新校验登录态、账号与业务权限；不得直接信任外部输入或恢复后的字符串。
- 深链分发不依赖 AppCoordinator；只有登录后确实存在的额外多步骤流程才可交由 Coordinator。

**返回行为与状态恢复**

- 明确页面返回行为。底部导航默认各 Tab 保留独立返回栈，使用 Navigation Compose 的保存状态能力恢复选中 Tab 与栈顶页面；再次选择当前 Tab 时回到该 Tab 根页面。该默认策略不得通过 Feature 自行修改。
- 配置变化后的状态由 ViewModel 保留；进程被杀后的状态按六.1 恢复。深链、Tab、Coordinator 持久流程和账号切换必须加入进程恢复测试。

---

## 十一、Dependency Injection

采用依赖注入管理对象创建和依赖关系。

本项目统一使用 **Hilt**，不混用其他 DI 框架。依赖必须通过构造函数注入；**禁止**在业务类中直接调用 `get()`、`inject()` 等服务定位器式用法。

主要管理：

- ViewModel。
- UseCase。
- Repository。
- DataSource。
- Network Client。
- Database。
- 公共服务对象。

通过依赖注入减少模块之间的直接耦合。

**规则**

- 业务依赖必须通过构造函数注入；**禁止**使用全局 Service Locator 或手动创建依赖对象。Android Framework 入口无法构造函数注入时，只允许使用 Hilt 支持的入口注入，并立即委托给普通构造函数注入类。
- DI 模块放在“拥有被绑定实现”的模块中：Data 层负责把 Repository / `SyncScheduler` 实现绑定到 Domain 接口、把 `TokenRefreshHandler` 实现绑定到 `:core:network` 声明的接口（均为 `@Binds`）；Core 模块提供各自的基础设施对象；Hilt 在编译期自动聚合各模块绑定，`:app` 只提供应用级配置。Feature 模块只声明 `@HiltViewModel`，**禁止**提供 Data 实现。
- Feature Assembly 仅指 `:app` 中的导航图与公开 slot 装配，不是另一套 DI 机制。
- 依赖注入配置应保持清晰，避免不同模块重复创建相同的基础设施对象。
- Dispatcher 通过 `:core:common` 限定符注入；`:app` 必须提供唯一的 `@Singleton @ApplicationScope CoroutineScope`（`SupervisorJob` + 注入 Dispatcher），测试替换为 TestScope。不得由 Data 或各 Feature 各自创建应用级作用域。
- AppCoordinator 按九.3 使用无作用域或 `@ActivityRetainedScoped`，禁止以 Singleton 保存账号相关流程中间态。

**作用域（生命周期）**

| 作用域 | 适用对象 |
|---|---|
| Application / Singleton | 无账号泄漏风险的 Repository、DataSource、数据库、网络客户端、全局状态数据源；账号数据必须按七.1 隔离 |
| Application CoroutineScope | 仅由 `:app` 提供的注入作用域；任务必须处理自身失败并在会话代次变化时按业务规则取消 |
| ActivityRetained | 按需 AppCoordinator 的跨配置流程状态；不等于进程恢复 |
| ViewModel | `@HiltViewModel` 的 ViewModel；其依赖的 UseCase 通常无状态，不加作用域 |
| Feature 或页面级（自定义作用域） | 仅在确有需要时使用，避免过度设计 |

**WorkManager 与 Hilt**

- 业务 Worker 使用 `@HiltWorker`，所需 Repository / UseCase 通过构造函数注入。
- `:core:workmanager` 提供 `HiltWorkerFactory` 与 WorkManager 配置辅助；Application 实现 `Configuration.Provider`。
- 使用 `hilt-work` 与对应 KSP 配置，并在 Manifest 中移除默认 `WorkManagerInitializer`，避免重复初始化。

---

## 十二、统一异常处理

建立统一错误模型，并明确它在各层之间的流转方式。

### 1. 错误模型

统一错误模型 `AppError` 与结果封装 `AppResult` 定义在 `:core:common`，为 Data、Domain、Presentation 三层共享。它们不含任何业务逻辑。

| 类型 | 典型来源 | 默认处理策略 |
|---|---|---|
| Network Error | 无网络、连接失败、超时、HTTP 408 / 429、服务端 5xx | 按 NetworkKind 区分瞬态性；展示网络错误，瞬态类型可重试 |
| Authentication Error | `SESSION_EXPIRED`：受保护请求刷新被拒；`INVALID_CREDENTIALS`：登录凭证错误 | 前者由全局会话机制处理；后者仅在认证 Feature 展示，禁止全局登出 |
| Permission Error | 已登录但无权限（HTTP 403、业务权限码） | 页面级降级展示，**不得**触发全局会话失效 |
| Business Error | 服务端业务码、UseCase 中的业务规则不满足 | 由所属 Feature 展示业务提示；默认不自动重试 |
| Validation Error | 输入校验失败（字段级） | 在表单对应位置展示；默认不自动重试 |
| Database Error | 数据库、DataStore、文件等本地存储读写失败 | 展示本地数据错误，记录日志；默认不自动重试 |
| Unknown Error | 未分类异常或程序缺陷 | 展示通用错误，记录并上报；禁止默认自动重试 |

```kotlin
// :core:common（纯 Kotlin）
sealed interface AppResult<out T> {
    data class Success<T>(val data: T) : AppResult<T>
    data class Failure(val error: AppError) : AppResult<Nothing>
}

enum class NetworkKind(val transient: Boolean) {
    NO_CONNECTIVITY(true),
    CONNECTION_FAILURE(true),
    TIMEOUT(true),
    RATE_LIMITED(true),
    SERVER_ERROR(true),
    CLIENT_ERROR(false),
    UNKNOWN(false),
}

enum class AuthReason { SESSION_EXPIRED, INVALID_CREDENTIALS }

data class FieldViolation(val field: String, val code: String, val message: String? = null)

// AppError 只含可展示、值语义稳定的数据，不含 Throwable；如需持久化，由使用方添加序列化注解
// 底层异常在 Data 层的 Remote / Local ErrorMapper 中记录并上报后即丢弃（见十二.3）
sealed interface AppError {
    data class Network(val kind: NetworkKind, val httpCode: Int? = null) : AppError
    data class Authentication(val reason: AuthReason) : AppError
    data class Permission(val reason: String? = null) : AppError
    data class Business(val code: String, val message: String? = null) : AppError
    data class Validation(val violations: List<FieldViolation>) : AppError
    data object Database : AppError
    data object Unknown : AppError
}
```

### 2. 结果封装

- 跨层的异步结果统一使用 `AppResult`：
  - suspend 函数返回 `AppResult<T>`；
  - 持续观察 Flow 返回 `Flow<AppResult<T>>`，由 `asAppResult()` 包装：上游元素包装为 `Success`，普通 `Exception` 转换为 `Failure`；CancellationException 与 Error 必须重新抛出。`Failure` 发出后该 Flow 终止；
  - **订阅方必须实现失败后的重订阅或显式恢复策略**，不得假设观察流常驻。只有明确的瞬态错误可自动重订阅；其他错误必须通过会话代次、授权状态或 `Retry` 事件重启观察 Job；
  - 退避策略：初始延迟，按指数增长，有上限，并加入随机抖动；成功收到数据后重置；随订阅作用域取消而结束。可通过 `maxRetries` 限制连续重试，达到上限后保持最后 Failure 并终止；
  - 默认只自动重订阅 `AppError.Network` 且 `NetworkKind.transient == true` 的错误。Authentication、Permission、Business、Validation、Database、Unknown 以及非瞬态 Network 均不自动重试；自定义放宽策略必须记录 ADR 和测试；
  - `resubscribeOnFailure()` 只适用于由 `asAppResult()` 包装的持续观察流。有限流不得使用该运算符；正常完成前不得发送 `Failure`，否则无法区分失败终止与正常完成；
  - 会话、偏好等状态型数据直接返回 `Flow<T>` / `StateFlow<T>`（见二.6），其底层读取失败由 Repository 转换为 `T` 内的显式降级状态，不沿异常通道传播。
- 可预期的失败**必须**用 `AppResult` 表达，**禁止**用“抛异常”跨层传递。
- `AppResult`、`safeCall`、`asAppResult()`、`resubscribeOnFailure()` 都定义在 `:core:common`。全项目只能有一套结果封装。

重订阅的参考实现：

```kotlin
// :core:common
fun <T> Flow<T>.asAppResult(
    mapError: (Exception) -> AppError,
): Flow<AppResult<T>> = map<T, AppResult<T>> { AppResult.Success(it) }
    .catch { cause ->
        when (cause) {
            is CancellationException -> throw cause
            is Exception -> emit(AppResult.Failure(mapError(cause)))
            else -> throw cause
        }
    }

class ResubscribePolicy(
    private val initialDelayMs: Long = 3_000,
    private val maxDelayMs: Long = 60_000,
    private val random: Random = Random.Default,
    // 默认必须有上限：无限重试会让不可恢复错误持续放大日志与监控
    val maxRetries: Int = 5,
    val shouldResubscribe: (AppError) -> Boolean = {
        it is AppError.Network && it.kind.transient
    },
) {
    init {
        require(initialDelayMs > 0) { "initialDelayMs must be positive to avoid a hot retry loop" }
        require(maxDelayMs >= initialDelayMs)
        require(maxRetries > 0)
    }

    fun delayFor(attempt: Int): Long {
        var base = initialDelayMs.coerceAtMost(maxDelayMs)
        repeat(attempt.coerceIn(0, 20)) {
            base = if (base >= maxDelayMs - base) maxDelayMs else base * 2
        }
        val jitter = base.toDouble() * (0.75 + random.nextDouble() * 0.5)
        return jitter.toLong().coerceIn(0, maxDelayMs)
    }

    companion object { val Default = ResubscribePolicy() }
}

// 仅用于由 asAppResult() 包装的持续观察流
fun <T> Flow<AppResult<T>>.resubscribeOnFailure(
    policy: ResubscribePolicy = ResubscribePolicy.Default,
): Flow<AppResult<T>> {
    val upstream = this
    return flow {
        var attempt = 0
        while (true) {
            var failure: AppError? = null
            upstream.collect { result ->
                when (result) {
                    is AppResult.Success -> {
                        attempt = 0                        // 收到数据：立即重置退避与重试次数
                        failure = null
                    }
                    is AppResult.Failure -> failure = result.error
                }
                emit(result)
            }
            val error = failure ?: return@flow                 // 正常结束：不重订阅
            if (!policy.shouldResubscribe(error)) return@flow
            if (attempt >= policy.maxRetries) return@flow
            delay(policy.delayFor(attempt))
            attempt++
        }
    }
}
```

### 3. 转换与展示的责任

**Data 层**：所有 DataSource 调用**必须**经由 `safeCall`（或 `asAppResult()`）包装，把底层异常转换为 `AppError`。映射按数据源上下文集中在 `:data` 的 `RemoteErrorMapper` 与 `LocalErrorMapper` 中实现（作为 `safeCall` 的 `mapError` 参数）：它按严重程度记录日志并上报（`:core:logger`），随后丢弃底层异常，`AppError` 不携带 Throwable。不得用单一“所有 IOException 都是网络错误”的全局映射掩盖本地故障。

| 来源与底层结果 | 转换为 |
|---|---|
| 远程无网络、连接失败 | `Network(NO_CONNECTIVITY / CONNECTION_FAILURE)` |
| 远程超时、HTTP 408 / 429、服务端 5xx | `Network(TIMEOUT / RATE_LIMITED / SERVER_ERROR)` |
| 受保护请求经刷新拒绝或重试后仍为 HTTP 401（见十二.4） | `Authentication(SESSION_EXPIRED)` |
| 登录等公共端点的凭证错误 401 | `Authentication(INVALID_CREDENTIALS)`，仅由认证 Feature 展示 |
| HTTP 403 | Permission |
| HTTP 400 / 404 / 409 / 422 及其他业务 4xx | Business 或 Validation（按服务端契约解析），禁止默认归入 Network |
| 本地 `SQLiteException`、Room 读写失败 | Database |
| DataStore、文件、序列化等本地 `IOException` | Database，并按上下文记录具体来源 |
| 其他 `Exception` | Unknown |

Data 层不得把底层异常类型泄漏到 Domain 及以上。Unknown / Database 的日志应带错误类别、数据源和去标识化上下文；自动重订阅不会再次放大这些错误。

**Domain 层**：UseCase 可以产生 Business / Validation 错误，并原样传递其他 `AppError`，不做展示转换。

**Presentation 层**：`:core:ui` 只提供 Network / Authentication / Permission / Database / Unknown 的通用 `AppError → UiText` 和建议动作。`Business(code)` 与 `Validation` 的文案由所属 Feature 的 Mapper 处理，可先匹配业务码再委托通用映射；禁止把全部 Feature 的业务码汇聚进 Core。字段级即时校验（格式、非空等）可在 ViewModel / Reducer 中以纯函数完成；业务规则校验放在 UseCase。`AppError` 不含 Throwable，可直接放入 UiState；底层异常只存在于 Data 层的日志与上报中。

### 4. 全局认证错误

认证失效是跨 Feature 的全局问题，由全局会话机制统一处理，而不是由各 Feature 各自跳转。

**请求分类与错误语义**

- 登录、注册、刷新令牌、匿名配置等公共端点必须使用不带认证机制的客户端，其 401 按认证失败语义映射；例如登录密码错误映射为 `Authentication(INVALID_CREDENTIALS)`，不得触发令牌刷新或全局登出。
- 只有携带有效 Authorization 的受保护请求才进入 401 刷新流程。403 始终映射为 Permission，不触发刷新或登出。
- 刷新结果必须显式区分为：`Refreshed(newToken)`、`Rejected(refreshTokenInvalid)`、`TransientFailure(networkError)`。只有 `Rejected` 会使会话失效；`TransientFailure` 保留原会话并按 Network 错误返回。
- `Authenticator` 是同步接口，不能直接调用 suspend 刷新 API。实现必须使用有超时的同步桥接，且不得在主线程调用 `runBlocking`。

**single-flight 要求**

1. 以“请求所用令牌 + 令牌代次”为键共享进行中的刷新任务；同一代次的并发 401 必须共享同一个 `Deferred` 或等价结果。
2. 成功、服务端拒绝、瞬时网络失败三类结果都必须共享给等待者，不能只共享成功结果。瞬时失败只影响当前代次；新的用户请求可以开启下一代次刷新。
3. 刷新成功后先比较请求令牌与当前令牌：若已被其他请求刷新，直接使用新令牌重试，不再刷新。
4. 原请求最多重试一次。刷新请求自身不得再进入认证机制。

**接线要求**

1. `:core:network` 定义 `TokenRefreshHandler` 与刷新结果模型；Data 层提供实现并绑定接口。
2. `:core:network` 的认证机制在受保护请求收到 401 时触发刷新。刷新网络失败应通过 `IOException` 或等价的非 401 失败向外传播，使 `safeCall` 映射为 Network；不得返回 `null` 让原 401 被误映射为 Authentication。
3. 刷新被服务端明确拒绝后，Data 层把会话状态置为失效，并返回 `null` 或终止重试；原请求最终映射为 Authentication。
4. AppViewModel 观察会话状态，AppNavigation 统一清空返回栈并进入登录流程。Feature 只做降级展示，不自行跳转。
5. 刷新请求使用独立客户端或显式跳过标记，避免递归刷新；使用 `Provider` / `Lazy` 解除 DI 环。

### 5. 取消、超时与异常传播

**取消不是错误。** 外部协程取消（`CancellationException`，包括 `TimeoutCancellationException`）**必须**重新抛出，**禁止**被 `catch (e: Exception)`、`catch (e: Throwable)` 或 `runCatching` 吞掉。业务超时统一使用 `withTimeoutOrNull` 表达，避免仅凭异常类型猜测取消来源。统一使用 `safeCall`：

```kotlin
// :core:common —— 统一的异常转换入口，Data 层所有数据源调用都经由它
inline fun <T> safeCall(mapError: (Exception) -> AppError, block: () -> T): AppResult<T> =
    try {
        AppResult.Success(block())
    } catch (e: CancellationException) {
        throw e                                   // 外部取消与超时取消都重新抛出
    } catch (e: Exception) {
        AppResult.Failure(mapError(e))            // 不捕获 Error：OOM 等应交给崩溃上报
    }
```

其余规则：

- **捕获范围。** `safeCall` 只捕获 `Exception`，不捕获 `Error`（如 `OutOfMemoryError`、`StackOverflowError`）：这类问题不可恢复，把它们转换成“未知错误”只会掩盖崩溃。
- **超时。** 网络层面的超时由 `:core:network` 统一配置（连接、读取、写入、整体调用超时），并映射为 Network 错误。业务层统一使用 `withTimeoutOrNull`，由调用方按业务语义把 null 映射为 Network、Business 或 Unknown；禁止使用 `withTimeout` 后依赖 `safeCall` 猜测取消来源，也不得在 block 内再包一层 `AppResult`。
- **传播。** 遵循结构化并发。相互独立的并行任务使用 `supervisorScope`，并由每个子任务自行处理失败，避免一个子任务失败取消其余任务。
- **兜底。** `CoroutineExceptionHandler` 只用于应用级作用域中顶层 `launch` 的日志记录，不用于业务错误处理。
- **禁止静默忽略异常。** Unknown / Database 错误**必须**记录日志（含错误类型与上下文，不含敏感信息），并上报监控系统（如已接入）。

---

## 十三、并发与 Lifecycle Management

统一管理应用生命周期与并发。

### 1. 线程与调度

- Dispatcher **必须**通过 DI 注入（限定符如 `@IoDispatcher`、`@DefaultDispatcher`、`@MainDispatcher`，定义在 `:core:common`）。**禁止**在业务类中硬编码 `Dispatchers.IO` / `Dispatchers.Default`，以便测试时替换。
- suspend 函数**必须**是 main-safe：需要切换线程的类（通常是 Data 层）在内部使用 `withContext(ioDispatcher)`，调用方无需关心所在线程。

### 2. 作用域与后台任务

按任务特征选择机制：

| 任务特征 | 机制 | 示例 |
|---|---|---|
| 与 ViewModel 同生命周期，ViewModel 清除时取消 | `viewModelScope` | 加载列表、提交表单；页面进入后台但 ViewModel 仍在返回栈时不会自动取消 |
| 页面不可见时暂停、恢复可见后继续 | 生命周期感知收集或 `SharingStarted.WhileSubscribed` | 高频定位、长连接、传感器 |
| 页面离开后仍需完成，但不要求跨进程重启保证 | 由 `:app` 唯一提供的注入应用级 `CoroutineScope`（`@ApplicationScope`，`SupervisorJob` + 注入的 Dispatcher） | 退出页面后继续完成的收尾写入、缓存预热 |
| 可延迟、需跨进程持久化并在约束满足时重试 | WorkManager，经 Domain `SyncScheduler` 契约调度 | 离线数据同步、日志上报；不承诺 exactly-once 或绝对最终执行 |
| 用户可感知的长时间运行任务 | Foreground Service（并展示通知） | 媒体播放、持续定位 |

不得为了让任务“活得更久”而把 `GlobalScope` 或无人管理的协程当作应用级作用域使用。应用级作用域中的任务必须使用注入 Dispatcher，自行处理失败并关联必要的账号代次。

**WorkManager 语义与装配**

- WorkManager 提供的是“约束满足且任务未被取消时，跨进程持久化并重试”的能力，不保证最终一定执行，也不提供 exactly-once。
- Feature 不直接引用 WorkManager。Domain 提供仅含业务 ID、约束和优先级的 `SyncScheduler` 接口；Data 实现入队，业务 Worker 放在 `:data`；通用实例、`HiltWorkerFactory`、约束与重试辅助放在 `:core:workmanager`；Application 实现 `Configuration.Provider` 并禁用默认初始化器。
- 每个 Worker 必须定义唯一任务名、`accountId + generation` 输入校验、幂等键、重试退避、最大重试次数和终止失败处理。可能重复执行的任务必须可安全重复；登出或账号切换后的旧代次任务必须停止且不得上传。
- 需要可靠上行同步时，应先写入按账号隔离的本地 outbox，再由 Worker 消费；Worker 成功后再标记或清理 outbox，避免网络成功与本地状态更新之间丢失。Worker 执行前后都要重新校验账号与会话代次。

### 3. Flow 约定

- 持续观察的业务数据，Repository / UseCase 对外暴露冷 `Flow`；Data 层单例持有的全局状态（会话、偏好等）以 `StateFlow` 暴露（见七.1）；ViewModel 对外以 `StateFlow` 暴露 UiState。
- 仅由数据流推导、无需用户交互的只读状态，可直接用 `combine` 组合上游数据流，并以 `stateIn(viewModelScope, SharingStarted.WhileSubscribed(5_000), initialValue)` 转为 `StateFlow`。
- 同一屏幕对外只暴露一个 UiState StateFlow。只要状态中含有任何由用户交互写入的字段，整个 UiState 就必须走六.4 的统一入口，派生数据流作为输入源被订阅并映射为 UiMutation（或 `update {}`）；`combine + stateIn` 仅用于不含交互状态的纯派生屏幕。两种模式不得混用于同一个 UiState。
- 含用户交互的状态，按六.4 经统一入口更新；Flow 推送在 ViewModel 中转换为 UiMutation（或直接 `update {}`）。
- **常驻收集的成本。** 统一入口模式下，ViewModel 对上游数据流的收集随 `viewModelScope` 常驻，不随页面可见性暂停。这对轻量、低频的上游（如 Room 观察查询）可以接受；高成本的上游（定位、长连接、高频传感器）应改为按订阅启停：依据 `_uiState.subscriptionCount` 控制收集（并加入去抖以跨越配置变化），或把该屏幕改造为不含交互状态的纯派生屏幕。
- 收集 UiState 必须感知生命周期：Compose 使用 `collectAsStateWithLifecycle()`，View 体系使用 `repeatOnLifecycle(Lifecycle.State.STARTED)`。

### 4. Lifecycle

不同层级必须明确管理各自的生命周期，包括：

- Application 生命周期：应用级初始化、应用级作用域。
- Activity 生命周期：单 Activity 宿主、窗口与系统栏配置。
- Compose 生命周期：组合与重组、副作用（如 `LaunchedEffect`）的启动与取消、状态收集。
- ViewModel 生命周期：配置变化后保留；不得持有 Activity、View 等短生命周期对象，也不直接依赖 Context（需要字符串资源时，ViewModel 输出 `UiText`，由 UI 层解析）。
- Service 生命周期：前台服务的启动、停止与通知。
- 后台任务生命周期：按十三.2 选择机制，任务的取消与重试策略应明确。

技术栈约定：新代码使用 Jetpack Compose 与单 Activity；Fragment / View 体系仅用于与存量代码的互操作，其状态收集使用 `repeatOnLifecycle`。

要保证状态收集和异步任务不会造成内存泄漏、重复执行或页面销毁后的无效更新。

---

## 十四、Testing Architecture

建立完整、可执行的测试体系。测试应覆盖核心业务路径和容易出问题的边界情况，而不是单纯追求数量。

### 1. Unit Test

- Reducer、UseCase、Repository（使用 Fake 数据源）、业务规则、Mapper。
- `decideEffectEnqueue` 的合并、动作优先插队、32 项上限、提示拒绝、动作进入阻塞队列、阻塞队列溢出。
- `recoverBlockedActions` 的顺序重放、空间不足时保留、恢复完成标志。
- `ResubscribePolicy` 的指数增长、上限、抖动、`initialDelayMs > 0`、`maxRetries` 校验。
- `resubscribeOnFailure` 的 `maxRetries` 终止、成功后 `attempt` 与 `failure` 同时重置、正常完成不重订阅。
- `shouldResubscribe` 默认值：瞬态 Network 自动重试；非瞬态 Network、Authentication、Permission、Business、Validation、Database、Unknown 均不自动重试。
- `asAppResult` 对 Success、普通 Exception、CancellationException 与 Error 的分类。
- `safeCall` 对外部取消、普通异常和 `Error` 的分类；`withTimeoutOrNull` 的超时映射，以及“外部取消与超时同时发生”时仍正确传播取消。
- Remote / Local ErrorMapper 的状态码、异常来源和业务码映射。

Reducer 通过“输入 State 和 UiMutation，验证输出 State”进行测试，保证状态转换的确定性，并应覆盖字段之间的不变式。已有内容时观察流失败必须产生 `contentError`，整页错误与刷新态不得并存，`EffectRecoveryRequired` 仅在阻塞队列非空时清除，且队列内容不得被恢复操作丢弃。并发入队与消费必须在 `StandardTestDispatcher` 下验证不会丢失已入队项。

### 2. ViewModel Test

测试：

- UiEvent 处理、UiState 更新（Reducer 与 `update {}`）和并发更新。
- UiEffect 的入队与消费：未消费时保留、提示类处理后回传、动作类处理前回传、合并、队列上限、拒绝日志与 `effectRecoveryRequired`。
- Flow 推送引起的状态变化，以及观察流失败后的重订阅或显式恢复：包括带抖动退避、成功后重置、`maxRetries` 终止，以及所有非瞬态错误只能通过 Retry 或状态代次重启。
- 观察 Job 在 Retry 时取消并等待旧任务结束后启动新任务，不产生并发重复收集。
- 事件并发策略（连续触发刷新 / 提交只产生预期次数的业务调用）；须在 `StandardTestDispatcher` 下同样成立，不得依赖 `UnconfinedTestDispatcher`。
- 异步业务操作、异常处理、加载/成功/失败/非阻断错误转换，以及账号代次变化后的任务失效。

测试时使用 Fake 依赖（优先）或真实 UseCase + Fake Repository；只有无法 Fake 时才使用 Mock。使用注入的测试 Dispatcher（`runTest`、`MainDispatcherRule`），并借助 Turbine 验证状态序列。Repository Fake 位于 `:domain` 的 `testFixtures`，DataSource Fake 位于 `:data` 的 `testFixtures`。

### 3. UI Test

测试：

- 无状态 `XxxScreenContent(state, callbacks)` 的页面展示、用户交互和不同 UiState 下的渲染。
- `contentError` 与 `effectRecoveryRequired` 的可见性。
- UiEffect 在 ON_RESUME 前不消费、ON_PAUSE 时取消挂起消费、恢复后重新处理。
- 导航回调、深链拒绝展示和纯 UI 元素状态。

有状态 `XxxScreen` 只做 ViewModel 接线；不涉及 ViewModel 的 UI Test 直接构造 UiState 调用 Content。Preview 使用同一 Content 入口，不依赖 testFixtures。

### 4. Integration Test

测试：

- Repository 与真实数据源协作（内存 Room、MockWebServer、进程内 DataStore 等）。
- 多模块交互、跨 Feature 导航回调和公开 slot 装配。
- 数据持久化、网络与本地数据协调。
- 全局认证错误端到端流程：公共端点 401、受保护端点 401、刷新成功、刷新拒绝、刷新网络失败、并发 401 的 single-flight。
- WorkManager 的 Hilt 装配、outbox 重试、重复执行幂等性、重试耗尽和账号代次校验。
- 账号 A → 登出 → 账号 B、账号 A → 直接切换账号 B、旧账号 Worker 延迟执行，以及缓存/outbox 不串号。
- 深链在启动、登录暂存、登录失败、进程被杀恢复和账号切换后的行为。
- AppCoordinator 的步骤顺序、取消、重复回调、会话变化和进程恢复策略。

Repository 在单元测试与集成测试中的区别：前者用 Fake 数据源验证 Repository 自身逻辑；后者用真实（或进程内）数据源验证协作正确性。

### 5. 架构测试

验证模块依赖方向、公开契约、Feature 私有 Domain 纯度、分层与命名约束是否被遵守（见第十五章）。架构测试属于必须通过项；公开 Kotlin 参考代码必须在示例工程或文档测试源集中编译。

### 6. 测试布局与执行

| 测试内容 | 位置 | 典型依赖 |
|---|---|---|
| Domain / Resubscribe / safeCall | `:domain/src/test` 与 `:core:common/src/test` 分别存放 | Kotlin test、Coroutines Test、Turbine |
| Feature Reducer / ViewModel | 对应 Feature 的 `src/test` | `testFixtures(:domain)`、`:core:testing` |
| Feature Content / Effect 消费 | 对应 Feature 的 UI 测试源集 | Compose UI Test、Lifecycle 测试工具 |
| DataSource / Repository / Worker | `:data` 的 `src/test` 或设备测试源集 | `:data` testFixtures、内存 Room、MockWebServer、WorkManager Test |
| 根导航、认证、深链、账号切换、Coordinator | `:app` 的设备测试源集 | Hilt Test、Navigation Test、ActivityScenario |
| 架构规则与模块图 | `build-logic` 或独立架构测试源集 | Konsist、Detekt、Gradle 依赖图断言 |
| 公开参考代码 | `:docs-test` 模块（在四.1 清单与 modules.yaml 中登记） | 最小桩、Navigation Test、Compose Test |

ARCH-033 只覆盖公开契约片段（`PendingEffect`、`decideEffectEnqueue`、`recoverBlockedActions`、`asAppResult`、`resubscribeOnFailure`、Route / graph / slot / DeepLinks 签名）以及可编译的公开示例；`:docs-test` 是唯一允许存放这些片段的宿主模块，它不参与发布，也不得被 main 源集依赖。Feature 内部 ViewModel 示例标注为说明性代码，必须通过六.6 列出的关键语义测试，但不要求逐行照搬。

convention plugins 必须为每类测试提供稳定、可发现的任务入口；CI 映射见第十五章“CI 分层门禁”。设备测试不得依赖特定开发者机器。核心路径清单唯一登记在 `build-logic/architecture/core-paths.yaml`：每项至少包含稳定 ID、业务描述、所属模块、测试任务、负责人和门禁层级（PR / Nightly / Release）。PR 模板必须链接被修改路径对应的条目；清单外的核心行为改动视为未覆盖。每个团队跟踪 flaky 率、测试时长和失败原因；质量门槛以核心路径和风险为基础，不用单一覆盖率数字替代测试设计。

---

## 十五、架构约束的自动化校验

本规范中“必须 / 禁止”级的规则按可校验性分为两类，各有强制的拦截手段：

- **可机检规则**：**必须**有对应的自动化校验（十五.1），不依赖口头约定与人工发现。
- **不可机检规则**：**必须**列入代码评审检查清单（十五.2），评审时逐项核对。不得以“无法机检”为由放任不管。
- 两类规则都必须通过十五.3 的追踪文件关联到负责人、测试与 CI 任务；分层门禁见十五.4。

### 1. 可机检规则与校验方式

每条规则必须有稳定 ID、自动化实现和 CI 失败信息。代码规则使用 Konsist、Detekt 自定义规则或 Android Lint；模块规则使用 Gradle 依赖图断言。

| ID | 规则 | 校验方式 |
|---|---|---|
| ARCH-001 | `:app` 不得被任何项目模块依赖 | Gradle 依赖图断言 |
| ARCH-002 | Feature 不得依赖其他 Feature、`:data`、`:app`、`:core:network`、`:core:database`、`:core:datastore`、`:core:workmanager`（四.2） | Gradle 依赖图断言 |
| ARCH-003 | `:domain` 必须为纯 Kotlin/JVM，且只能依赖 `:core:common`（四.2） | 模块类型断言 + 依赖图断言 |
| ARCH-004 | `:domain` 第三方依赖只能使用 Kotlin 标准库、Coroutines、`javax.inject` 等白名单库（四.2） | 依赖白名单断言 |
| ARCH-005 | 基础设施 Core 模块不得依赖 Domain、Data、Feature、App（四.2） | Gradle 依赖图断言 |
| ARCH-006 | Data 不得依赖 Feature、App、Design System、Core UI（四.2） | Gradle 依赖图断言 |
| ARCH-007 | Core Design System 不得依赖任何项目模块；Core UI 只能依赖 Design System 与 Common（四.2） | Gradle 依赖图断言 |
| ARCH-008 | 禁止循环依赖和通过传递依赖隐式使用未声明模块（四.2） | Gradle 依赖图断言 + 依赖分析 |
| ARCH-009 | `:app` 业务代码不得引用 Data 层类型（四.2） | Konsist / Detekt 规则 |
| ARCH-010 | ViewModel 不得引用 Data 类型、Context、View、Activity 或导航库类型（二.2、十） | Konsist / Detekt 规则 |
| ARCH-011 | UiState 必须是只含 `val` 的 `data class`，且不得持有 Context、View、Lambda、DTO、Entity、Throwable（六.1） | Konsist / Detekt 规则 |
| ARCH-012 | Reducer 不得引用协程、Repository、日志、时间或随机数（二.4） | 自定义静态规则 + 纯函数测试 |
| ARCH-013 | Feature 私有 `domain` 包只能 import `:domain`、`:core:common`、Kotlin、Coroutines 与轻量注入注解；禁止展示层、`android.*`、`androidx.*` 和 Compose（二.7、四.3） | import 白名单规则 |
| ARCH-014 | Feature 只能公开 Route、graph、按需 slot、按需 DeepLinks 四类契约，其余实现为 `internal`（四.3） | 显式 API 模式 + Konsist |
| ARCH-015 | 不得用 Channel / SharedFlow 传递 UiEffect，不得引入全局事件总线（六.3、八） | Detekt 规则 + 依赖禁用清单 |
| ARCH-016 | UI 状态更新必须经唯一 `writeState` / `dispatch` 入口并使用 `update {}`，禁止“读取、计算、写回”（六.4、六.6） | Detekt 自定义规则 |
| ARCH-017 | 禁止硬编码 `Dispatchers.IO` / `Dispatchers.Default`（十三.1） | Detekt 规则 |
| ARCH-018 | 禁止吞掉 `CancellationException`，禁止用 `runCatching` 处理跨层错误（十二.5） | Detekt 规则 |
| ARCH-019 | `AppError` 及其子类型不得包含 Throwable 字段（十二.1） | Konsist 规则 |
| ARCH-020 | ViewModel 不得对外暴露 `MutableStateFlow`（六.1） | Konsist 规则 |
| ARCH-021 | 禁止 `GlobalScope`，应用级协程必须使用注入的 `@ApplicationScope`（十三.2） | Detekt 规则 |
| ARCH-022 | 禁止 Service Locator 和业务类手动创建依赖（十一） | Konsist / Detekt 规则 |
| ARCH-023 | DataSource 调用必须经由 `safeCall` / `asAppResult()`（十二.3） | 自定义调用链规则 |
| ARCH-024 | WorkManager 必须启用 Hilt WorkerFactory，且默认初始化器已移除（十一、十三.2） | Manifest 检查 + 构建配置断言 |
| ARCH-025 | 依赖版本必须来自 Version Catalog，禁止硬编码、动态版本与 SNAPSHOT（四.6、附录 A） | Gradle 构建规则 |
| ARCH-026 | modules.yaml、本章清单、依赖矩阵与 Gradle 实际依赖图必须一致，并包含测试源集变体（四.1、四.2） | 机器可读清单 + 依赖图快照断言 |
| ARCH-027 | `:core:common` 不得依赖 Android Framework 或 Android 库（四.2） | 依赖白名单与 JVM 模块断言 |
| ARCH-028 | `:core:testing` 不得被任何模块的 main 源集依赖（四.2） | source set 依赖断言 |
| ARCH-029 | 业务 Worker 只能位于 `:data`；`:core:workmanager` 不得包含业务 Worker（四.5、十三.2） | 类名/包名规则 + 模块归属断言 |
| ARCH-030 | `:app` 必须提供唯一的 `@Singleton @ApplicationScope CoroutineScope`，其他模块不得自行创建（四.2、十一、十三.2） | Hilt 图断言 + Detekt |
| ARCH-031 | Manifest 只注册统一深链入口，路径必须来自 Feature 公开 DeepLinks 注册表，禁止双份路径（四.3、十） | Manifest / 注册表一致性测试 |
| ARCH-032 | `:core:ui` 不得包含 Feature 业务码或字段级文案映射；Feature 业务错误映射必须留在 Feature（四.5、十二.3） | Konsist / Detekt 规则 |
| ARCH-033 | 公开 Kotlin 参考代码必须随示例工程或文档测试源集编译，禁止引用未定义构造参数（六.6、十四.5） | docs-test / 示例模块编译任务 |

### 2. 不可机检规则与代码评审检查清单

| ID | 规则 | 评审核对点 |
|---|---|---|
| REV-001 | Repository 必须声明缓存、同步和账号清理策略（二.6、七.1） | 缓存位置、所属账号、失效条件、刷新时机、冲突处理和登出/切换清理是否完整 |
| REV-002 | UiEffect 的消费模式、生命周期门控、幂等性和队列上限正确（六.3） | 已入队提示是否至少一次且幂等；动作类是否至多一次；合并 key、拒绝日志和恢复状态是否正确 |
| REV-003 | 持续观察 Flow 具有瞬态重订阅或显式恢复策略（十二.2） | 是否只有瞬态 Network 自动重试；非瞬态错误是否通过 Retry 或状态代次重启 |
| REV-004 | suspend 函数必须 main-safe（十三.1） | Data 层是否在内部切换线程，主线程是否执行阻塞调用 |
| REV-005 | 高频事件具有显式并发策略（六.5） | 检查与标记之间是否无挂起点，是否有 StandardTestDispatcher 测试 |
| REV-006 | 深层链接参数与恢复目标必须校验（十） | 是否校验注册表、ID 格式、长度、登录态、账号、权限和恢复后的字符串 |
| REV-007 | 日志不得输出敏感信息（四.5、十二.5） | 至少检查令牌、密码、手机号、证件号、精确位置、支付信息和完整请求体是否脱敏 |
| REV-008 | Unknown / Database 错误必须记录并上报（十二.5） | Remote / Local ErrorMapper 是否保留错误类型、数据源和去标识化上下文，并关联上报 ID |
| REV-009 | 令牌刷新分类与 single-flight 符合要求（十二.4） | 公共端点是否排除；三类结果是否共享；网络失败是否未登出；是否比较令牌代次 |
| REV-010 | WorkManager 任务具备账号代次、幂等、outbox、退避和终止策略（十三.2） | 是否可能重复执行；旧账号任务是否停止；重试耗尽是否进入可恢复失败态 |
| REV-011 | Global State 不由 ViewModel 持有，AppUiState 不聚合 Feature 状态（七） | 数据源是否为 Data 层单例，AppUiState 是否只包含壳层状态 |
| REV-012 | Feature 不自行判断登录状态跳转；会话根导航只由 AppViewModel / AppNavigation 处理（九、十、十二.4） | 是否出现 Feature 或 Coordinator 内的重复登录跳转、根图切换和清栈 |
| REV-013 | 业务规则位于 Domain 职责域（二.7、三.6） | 共享规则是否在 `:domain`，Feature 私有规则是否位于该 Feature 的纯 Kotlin `domain` 包 |
| REV-014 | 公开 Domain / Core API 变更经过兼容性评审（四.2） | 是否评估二进制兼容、消费者影响与废弃策略 |
| REV-015 | DataSource 错误映射覆盖完整（十二.3） | 远程 / 本地异常是否分别经对应 ErrorMapper，业务码是否完整，且未重复处理认证失效 |
| REV-016 | UiState 发布后不得被原持有者修改（六.1） | 集合是否在映射边界防御性拷贝；可变对象是否未泄漏到 UiState |
| REV-017 | AppCoordinator 的输入、输出、作用域和恢复策略符合契约（九.3） | 是否不持 NavController/UiState，是否处理取消、重复回调、会话代次和进程死亡 |
| REV-018 | 模块拆分、公开契约变更和策略偏离具备完整 ADR（十六.3） | 是否包含状态、日期、负责人、备选方案、影响、关联规则和复审条件 |
| REV-019 | 存量迁移豁免受控（十六.4） | 是否有旧代码边界、负责人、截止日期、禁止新增违规和定期复审 |
| REV-020 | 核心路径测试与 CI 证据完整（十四、十五） | PR 是否链接 `core-paths.yaml` 中的具体条目、ARCH/REV 勾选记录和对应测试任务结果 |

**工具。** 模块依赖图断言使用 Gradle 自定义任务或依赖分析插件；代码规则统一使用 Konsist、Detekt 自定义规则与 Android Lint。规则实现必须纳入版本控制，禁止只在评审文档中描述而不落地。

### 3. 规则追踪与落地方式

- 每条“必须 / 禁止”级条款必须在 `build-logic/architecture/rules.yaml` 中建立唯一追踪记录：规范位置、ARCH/REV ID、负责人、测试、CI 任务和豁免状态。新增条款不得先合并后补记录。核心业务行为还必须在 `build-logic/architecture/core-paths.yaml` 中登记稳定 ID、测试任务与门禁层级。
- 每条 ARCH 规则必须映射到具体可执行任务；无法自动化的语义部分必须映射到 REV 检查项，并通过 PR 模板逐项勾选留痕。
- 新增规则先在 CI 中以警告运行；存量问题必须建立带负责人和截止日期的临时豁免，禁止新增违规。豁免到期后规则升级为错误。
- 模块拆分或合并后，同步更新本章规则、ADR 与 ARCH-026 的 modules.yaml 快照（见四.4）。

### 4. CI 分层门禁

| 门禁层 | 阻断内容 |
|---|---|
| PR 阻断集 | 编译、受影响模块 Unit / ViewModel / 架构测试、Lint、依赖图、规则追踪快照、受影响 Data 的进程内集成测试；认证、导航、UiEffect、WorkManager 相关改动必须运行对应专项测试 |
| Nightly | 全量单元与 ViewModel 测试、全量 UI Test、跨 Feature 集成、认证 single-flight、WorkManager/outbox、账号切换、深链与进程恢复、flaky 重跑 |
| Release 前 | Nightly 全集、全部公开 API 兼容检查、模块清单与依赖快照、文档示例编译、全部未过期豁免清零或重新批准 |

PR 不必每次运行所有设备测试，但不得用固定覆盖率代替核心路径判断。核心路径未列入清单，或对应测试长期 flaky / 跳过，视为门禁失败。

---

## 十六、架构实施原则

### 1. 实施原则

1. 优先确定 Feature 边界，明确每个功能的职责范围。
2. 优先确定模块划分与依赖方向（第四章），避免循环依赖，并用工具校验（第十五章）。
3. 先建立基础的数据流规范，再逐步完善复杂状态管理。
4. Feature 内部采用 MVVM + UDF 作为基础组织方式。
5. Reducer、UseCase、AppCoordinator 的引入按十六.2 的判定条件执行，不为了使用架构模式而增加不必要的抽象。
6. 全局状态与局部状态严格区分，所有权按第七章执行。
7. 不允许 Feature 之间访问内部实现，也不允许互相依赖。
8. 不建立万能 ViewModel 或万能 Coordinator。
9. 公共能力放入 Core，业务逻辑放入 Domain 职责域；共享业务位于 `:domain`，Feature 私有业务可位于该 Feature 的 `domain` 包。
10. 数据访问统一通过 Repository 管理。
11. 复杂业务流程通过 UseCase 封装。
12. 跨 Feature 流程由 AppCoordinator 按需协调。
13. 根据项目实际规模逐步完善模块边界，拆分时遵循四.4。
14. ViewModel 发出的一次性 UI 反馈一律状态化；状态写入口唯一且原子。
15. 优先保证架构清晰和职责明确；偏离规范须记录决策（十六.3）。

### 2. 判定标准

下表把“按需使用”的条款落成可检验的条件。其中数值为建议阈值，可由团队调整，但调整须通过评审并同步更新本表。

| 决策 | 应采用的条件（满足任一即可） | 不满足时 |
|---|---|---|
| 使用 Reducer | ① 有两个及以上异步或流式输入源会修改同一份 UiState；② UiState 字段之间存在需要集中保证的不变式（如“刷新中”与“整页错误”不会同时出现）；③ UiEvent 种类较多（建议阈值：6 种及以上）且多数会改变状态 | ViewModel 直接使用 `update {}` |
| 创建 UseCase | 见二.7 的三条条件 | ViewModel 直接调用 Repository 接口（不得写业务规则） |
| 引入 AppCoordinator | 见九.3 | Repository 共享数据 + 导航回调 |
| 拆分 Domain / Data 模块 | 见四.4 | 保持单一模块，按业务能力分包 |
| 状态放入 UiState 还是由 UI 层管理 | 见六.5 | — |

### 3. 偏离与决策记录

- 遇到“应”级规则需要偏离，或需要新增、拆分、合并模块、公开契约变更、重订阅策略放宽、导航基线变化时，**必须**先形成 ADR。
- ADR 随代码保存（如 `docs/adr/`），编号稳定，并至少包含：标题、状态（Proposed / Accepted / Deprecated / Superseded）、日期、负责人、背景、决策、备选方案、影响范围、关联规范条款、测试/迁移计划、复审或失效条件。
- ADR 必须在评审中核对；模块图或公开契约变更没有对应 ADR 时，CI 阻断合并。
- 偏离只对被记录的范围有效，不得作为其他模块的先例。“必须 / 禁止”级规则不允许通过 ADR 偏离；如确需修改规则，应修订本规范并更新规则追踪。

### 4. 存量迁移策略

本规范默认适用于新建工程。棕地项目采用时，必须先形成迁移计划，不得直接要求全量重写：

1. 建立现状清单：模块、依赖、导航、状态通道、认证、后台任务与测试能力。
2. 先落地 `build-logic`、Version Catalog、`:core:common`、架构测试和 CI 门禁。
3. 按边界清晰的 Feature 使用绞杀者模式迁移；旧代码通过明确适配层与新架构交互，避免大爆炸替换。
4. 迁移期间只对存量问题建立临时豁免；新代码必须遵守全部规则，豁免必须有负责人、截止日期和 REV-019 复审。
5. 每个迁移批次必须可回滚，并通过特性开关或分阶段启用；适配层完成使命后必须删除并记录 ADR。
6. 迁移验收以模块为单位完成，不得以“历史代码较多”为由永久豁免强制规则。

### 5. 工程落地验收（Definition of Done）

工程初始化至少满足以下条件，才能把本文档称为该工程的已落地基线：

- Gradle Wrapper、JDK/JVM target、compileSdk/targetSdk、minSdk 与全部依赖版本已锁定并提交；
- Version Catalog、build-logic、modules.yaml、rules.yaml、ADR 目录和 CI 配置已纳入版本控制；
- `:app`、`:domain`、`:data`、`:core:common` 与首个 Feature 可编译，公开参考代码所在示例/文档测试源集通过；
- ARCH 规则有实际任务，REV 检查进入 PR 模板，PR / Nightly / Release 门禁可运行；
- 认证、深链、UiEffect、重订阅、账号切换、进程恢复和 WorkManager 的核心测试已经存在或列入首个迭代阻断项。

新 Feature 的 DoD：模块登记完成；公开契约最小化；私有 Domain 纯度检查通过；ViewModel/Reducer/错误/Effect 队列测试通过；Content 可独立 Preview/UI Test；相关集成和进程恢复路径纳入核心路径清单；文档与 modules.yaml 同步更新。

---

## 十七、最终架构组合

整体架构：Feature-based Modular Architecture（Gradle 多模块，见第四章）

UI 架构：MVVM + UDF

Feature 内部组织：

```text
Feature
│
├── Screen
├── ViewModel
├── UiState
├── UiEvent
├── UiEffect (state-backed, pending items inside UiState)
├── UiMutation + Reducer (optional)
└── Feature Navigation
```

UI 状态管理：UiState + UiEvent + UiEffect（有界 PendingEffect 队列）；按需使用 UiMutation + Reducer

业务架构：Clean Architecture；共享业务在纯 Kotlin `:domain`，Feature 私有 Domain 受 import 白名单约束

数据管理：Repository Pattern + DataSource（本地存储作为单一数据源）+ 按账号隔离的缓存 / outbox

业务操作：UseCase；后台同步通过 Domain `SyncScheduler` 契约调度

全局协调：Global State（Data 层单例数据源）+ 按需、契约明确的 AppCoordinator；会话根导航只归 AppViewModel / AppNavigation

导航管理：App Navigation + Feature Navigation（Route、graph、按需 slot 与 DeepLinks 契约）

依赖管理：Dependency Injection（Hilt）+ 唯一应用级 CoroutineScope

错误与并发：AppResult / AppError、瞬态 Network 重订阅、Dispatcher 注入、结构化并发

后台任务：WorkManager + Hilt + account/generation 校验 + outbox + 幂等重试

公共基础设施：按需 Core Module + Design System

质量保障：Unit / ViewModel / UI / Integration / 架构测试 + ARCH/REV 追踪 + PR / Nightly / Release 分层门禁

---

## 十八、最终目标

构建一个具有以下特点的 Android 架构：

- 功能模块边界清晰，且在 Gradle 模块层面真正独立。
- 每个 Feature 独立管理自己的状态。
- 全局状态与局部状态职责明确，所有权清晰。
- UI 状态更新来源明确、写入口唯一、更新原子。
- 一次性 UI 反馈状态化；`MESSAGE` 至少一次，`ACTION` 至多一次，消费行为受生命周期控制。
- 业务逻辑与界面逻辑分离。
- 数据访问统一管理。
- 模块之间依赖方向清晰，并可被工具校验。
- 错误、取消与超时的处理规则明确。
- 易于测试、扩展和长期维护。

---

## 附录 A：技术基线

本附录定义工程初始化时必须落地的技术基线与版本治理要求。具体版本号必须在初始化时写入 `gradle/libs.versions.toml` 与 Gradle Wrapper，Windows、macOS 和 CI 使用同一 Wrapper；禁止在模块脚本中散落硬编码版本、动态版本或 SNAPSHOT。

| 项目 | 基线 | 说明 | 状态 |
|---|---|---|---|
| UI 框架 | Jetpack Compose + 单 Activity | Fragment / View 仅用于存量互操作 | 已定 |
| 导航库 | Navigation Compose 类型安全路由 | 全项目统一；Navigation 3 不在当前基线内 | 已定 |
| 依赖注入 | Hilt（含 `hilt-navigation-compose`、`hilt-work`、KSP） | 仅使用 Hilt；业务类禁止 Service Locator | 已定 |
| 异步 | Kotlin Coroutines + Flow | Dispatcher 与 ApplicationScope 通过 DI 注入 | 已定 |
| HTTP / JSON | OkHttp + kotlinx.serialization | 具体实现隐藏于 `:core:network`；刷新请求使用独立客户端 | 已定 |
| 结果与错误模型 | 自研 `AppResult` + `AppError`（`:core:common`） | 全项目只能有一套；`NetworkKind` 区分瞬态性 | 已定 |
| 一次性 UI 反馈 | 状态化 UiEffect（`PendingEffect`） | 有界 32 项、按 kind/key 合并；`MESSAGE` 至少一次，`ACTION` 至多一次 | 已定 |
| 会话失败语义 | `SessionState.Loading / Authenticated / Unauthenticated / Unavailable` | 读取失败不得降级为已登录或未登录 | 已定 |
| Domain / Data 粒度 | 起步为单一模块，达到四.4 条件后按业务能力拆分 | Feature 私有 UseCase 可留在 Feature 的纯 Kotlin `domain` 包 | 已定 |
| 数据库 | Room；`@Database` 与 DAO 位于 `:data` | 多库或共享库方案按四.4 决策；账号数据必须隔离 | 已定 |
| 后台任务 | WorkManager + Hilt | 业务 Worker 在 `:data`，基础设施在 `:core:workmanager`；Domain 以 `SyncScheduler` 契约调度 | 已定 |
| 构建 | Version Catalog + convention plugins（`build-logic`） | JVM target 固定为 17；minSdk 固定为 26 | 已定 |
| SDK | compileSdk 与 targetSdk 相等，均使用工程初始化时锁定的最新稳定 API | 具体 API Level 必须写入构建配置并提交；升级需评审，不得为兼容旧目标降低 targetSdk | 已定 |
| 架构校验 | Gradle 依赖图断言 + Konsist + Detekt + modules.yaml / rules.yaml 快照 | 规则清单见第十五章；公开示例代码需编译 | 已定 |
| 版本管理 | 初始化时选择当时最新稳定且互相兼容的 AGP、Gradle、Kotlin、KSP 与 AndroidX 组合并锁定 | 版本值写入 Version Catalog 与 Wrapper；禁止动态版本；升级须评审并更新本附录 | 已定 |

**版本锁定与验收。** 工程初始化时必须提交 Version Catalog、Gradle Wrapper、JVM target、compileSdk/targetSdk/minSdk 的实际值，并附一次可复现构建记录。任何“最新稳定”表述都必须落实为具体版本号；未写具体版本的构建配置视为基线未落地。

**范围说明。** 本规范不覆盖安全、性能、可观测性、无障碍与国际化、发布与版本管理、Kotlin Multiplatform 的专项设计；这些主题必须通过独立规范补充，不能视为在应用架构中已经解决。涉及日志脱敏、错误上报和崩溃监控的调用点仍受本规范约束；外部系统接口和字段由独立规范定义。

---

## 附录 B：术语表

| 术语 | 含义 |
|---|---|
| UiState | 屏幕级完整渲染状态，由 ViewModel 通过唯一写入口（`writeState` / `dispatch`）原子更新，以只读 `StateFlow` 暴露 |
| UiEvent | 用户或 UI 产生、需要 ViewModel 处理的意图事件 |
| UiEffect | 状态化的一次性 UI 反馈，以 `PendingEffect` 存在于 UiState，不使用 Channel / SharedFlow 旁路 |
| UiMutation | ViewModel 产生、Reducer 消费的状态变更指令，表达“状态应当发生什么变化”，区别于表达用户意图的 UiEvent |
| Reducer | 只依赖输入的纯状态转换函数 `reduce(state, mutation)`，不得产生副作用 |
| PendingEffect | 带唯一 id、稳定 key 与 `EffectKind` 的待消费项；`MESSAGE` 处理后回传，`ACTION` 处理前回传 |
| EffectKind | `MESSAGE` 为至少一次的提示类，`ACTION` 为至多一次的动作类；`decideEffectEnqueue` 必须将 `ACTION` 插入首个 `MESSAGE` 之前 |
| blockedActions | 因队列满而未进入 `pendingEffects` 的动作项；必须在恢复时按原顺序重放，不得静默丢弃 |
| 会话代次（generation） | 登录、登出或账号切换时先递增的版本号，在所有 `SessionState` 变体上可见，用于拒绝旧令牌、旧缓存和旧后台任务的结果 |
| SessionState.Unavailable | 无法可靠读取会话时的显式状态；不得当作已登录或未登录处理 |
| 状态事实 | 把业务结果表达为可持续的状态（如 `isAuthenticated`），由 UI 决定如何响应，而不是由 ViewModel 下达命令式动作 |
| 组合根（Composition Root） | 通过模块依赖与 Hilt 编译期聚合形成完整依赖图的应用入口，即 `:app`；不要求手写绑定 |
| 单一数据源（SSOT） | 某类数据只有一个权威来源（通常是本地存储），其余来源只向它写入 |
| outbox | 本地持久化的待上行操作队列，由 Worker 消费并配合幂等键处理重复执行 |
| SyncScheduler | Domain 层定义的同步调度契约，隐藏 WorkManager 等实现细节，Feature 不直接入队 |
| main-safe | suspend 函数可以安全地在主线程调用，由它自己负责切换到合适的线程 |
| 依赖倒置 | 高层模块不依赖低层模块的实现，而是依赖由自己声明的抽象；本规范中 Feature 声明回调，App 层实现 |
| ADR | 架构决策记录（Architecture Decision Record），含状态、日期、负责人、备选方案与复审条件 |
| single-flight | 同一令牌代次的并发请求共享一次刷新及其成功、拒绝或瞬时失败结果，而不是各自执行 |
| 瞬时错误（transient） | 可通过延迟恢复的网络类错误；只有此类错误默认自动重订阅，业务/校验/数据库/未知错误不自动重试 |
| 退避重订阅 | 可恢复观察流失败后，按带抖动的指数延迟重新订阅；默认受 `maxRetries` 限制，放宽限制需 ADR 与测试 |
| 核心路径清单 | `build-logic/architecture/core-paths.yaml` 中登记的关键业务路径 ID、测试任务与负责人，用于 PR / Nightly / Release 门禁 |
| 机器可读清单 | `build-logic/architecture/modules.yaml` 与 `rules.yaml`，用于生成或校验文档清单、依赖矩阵和规则追踪 |

---
