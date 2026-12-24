# Claude 思考档位计划（先在客户端做）

目标：gourd-chat 能给 Claude 模型选择思考档位（effort），随请求发给 new-api。档位表先写死在客户端，以后再改成从 new-api 拉取。

## 0. 已定的决定

| 项 | 决定 | 原因 |
|---|---|---|
| 档位来源 | 客户端写死一张表，放在 `src/lib/models.ts` | new-api 的 `/v1/models` 和 `/api/pricing` 都不返回档位 |
| 范围 | 只做 Claude，其他厂商不显示档位选择 | 用户要求 |
| 请求字段 | OpenAI 格式的 `reasoning_effort` | 客户端走 `/v1/chat/completions`（`src-tauri/src/relay/chat.rs:170`），new-api 把它解析成思考设置（`new-api/relaykit/relayconvert/reasoning/intent.go:361-379`） |
| 没选档位时 | 不发 `reasoning_effort`，选择器显示"默认"，请求和现在完全一样 | 不改变现有行为和费用。经过 kiro.rs 时，不发就不下发思考配置，由 Kiro 自己决定（`kiro.rs/src/anthropic/converter.rs:596-598`）。客户端不知道实际档位，所以不显示具体档名 |
| 记忆 | 按模型 ID 记住上次选的档位，存 localStorage 键 `gourdchat.efforts`（JSON 对象，键是模型 ID），所有会话共用，不改数据库 | 和 `gourdchat.lastModel` 一样是非敏感偏好（`src/stores/models.ts:4-5`） |
| 位置 | 顶栏模型选择器右边（`src/features/chat/ChatView.tsx:178-180`），当前模型没有档位时不渲染 | 档位跟着模型走 |
| 档位名 | 直接显示 `low`、`medium`、`high`、`xhigh`、`max` | 和 Claude Code 的 `/effort` 一致 |

## 1. 档位表

线上 ai.gourd.me 的 gourdchat 分组有 12 个 Claude 模型（本机缓存 `%APPDATA%\com.gourdchat.app\gourdchat.db` 的 `models` 表，2026-12-24）。请求要经过 new-api 和 kiro.rs 两层，表里只放两层都能生效的档位。下表的 new-api 文件在 `new-api/relaykit/relayconvert/reasoning/`，kiro.rs 文件在 `kiro.rs/src/anthropic/`。

| 模型 | 档位 | 依据 |
|---|---|---|
| `claude-opus-5-5`、`claude-opus-5`、`claude-sonnet-5-5`、`claude-sonnet-5`、`claude-haiku-5-5`、`claude-opus-4-8`、`claude-opus-4-7` | low、medium、high、xhigh、max | new-api `claude.go:67-102`；kiro.rs 对这些模型都下发 effort，也不拦 xhigh（`converter.rs` 的 `model_supports_native_reasoning`、`model_supports_xhigh_effort`） |
| `claude-opus-4-6`、`claude-sonnet-4-6` | low、medium、high、max | new-api `claude.go:103-107` 不支持 xhigh，kiro.rs 的 `model_supports_xhigh_effort` 也把它们列为不支持 |
| `claude-opus-4-5` | 不显示 | new-api 支持 low 到 high，但 kiro.rs 不给这个模型下发 effort（`converter.rs:583-594`） |
| `claude-sonnet-4-5`、`claude-haiku-4-5` | 不显示 | 两层都不支持 |

实现规则：

- 模型 ID 转小写、把 `.` 换成 `-`，再按前缀匹配。五档前缀：`claude-opus-5`、`claude-sonnet-5`、`claude-haiku-5`、`claude-opus-4-8`、`claude-opus-4-7`、`claude-fable-5`、`claude-mythos-5`。四档前缀：`claude-opus-4-6`、`claude-sonnet-4-6`。其他模型都没有档位。
- 模型名自带思考设置的不显示：名字里含 `@`，或以 `-thinking`、`-nothinking`、`-none`、`-minimal`、`-low`、`-medium`、`-high`、`-xhigh`、`-max` 结尾。模型名和请求字段冲突时，new-api 以模型名为准（`intent.go:217-250`），选了也不会生效。

## 2. 步骤

### 2.1 Rust

- `src-tauri/src/commands.rs:179` 的 `chat_send` 加参数 `effort: Option<String>`。只接受 `low`、`medium`、`high`、`xhigh`、`max`，其他值返回 `AppError::InvalidInput("无效的思考档位".into())`。这里不按模型校验，模型和档位的对应关系只放在前端。
- 逐层往下传，参数都用 `effort: Option<&str>`：`relay::send_persisted`（`relay/mod.rs:84`）→ `send_chat`（`relay/mod.rs:42`）→ `chat::stream`（`relay/chat.rs:154`）。
- `chat.rs:163-168` 的请求体：`effort` 为 `Some` 时加 `"reasoning_effort"`，为 `None` 时不出现这个键。
- 要改的调用点：`relay/mod.rs:56`、`relay/mod.rs:130`、`commands.rs:213`、`relay/e2e_tests.rs:134`、`relay/e2e_tests.rs:228`，以及 `chat.rs` 测试里的 `run`（`chat.rs:277`）。
- 测试写进 `chat.rs` 现有的测试模块，不新建文件。假服务器 `mock`（`chat.rs:239`）现在读完请求头就把请求丢掉，要改成按 `Content-Length` 读完请求体，再通过 `tokio::sync::oneshot` 交给测试。断言两条：传 `Some("max")` 时请求体里有 `"reasoning_effort":"max"`；传 `None` 时没有 `reasoning_effort` 这个键。

### 2.2 前端

- `src/lib/models.ts`：加 `export type Effort = "low" | "medium" | "high" | "xhigh" | "max"`；`ModelMeta` 加 `efforts: Effort[]`，没有档位时为空数组；`describeModel` 按第 1 节填写。
- `src/stores/models.ts`：加 `efforts: Record<string, Effort>`，初始化时从 `gourdchat.efforts` 读，解析失败就当空对象。加 `setEffort(id: string, effort: Effort | null)`，`null` 表示回到默认并删掉这个键，改完写回 localStorage。
- 新建 `src/features/chat/EffortPicker.tsx`：下拉框照 `ModelPicker.tsx` 的写法（点外面关闭、Esc 关闭、`role="listbox"`），选项是"默认"加上当前模型的档位，当前项打勾。按钮上显示当前档位，没选时显示"默认"。
- `ChatView.tsx:179` 的 `<ModelPicker />` 后面放 `<EffortPicker />`。
- `src/lib/ipc.ts:122` 的 `chatSend` 加参数 `effort: Effort | null`，传进 `invoke("chat_send", {...})`。
- `src/stores/chat.ts:170` 调 `chatSend` 时取 `useModels.getState().efforts[model]`。如果存的档位不在 `describeModel(model).efforts` 里（比如表改过），按"默认"处理，传 `null`。重新生成也走这个调用，同样带上档位。

### 2.3 不做

- 不记录每条消息用了哪个档位，不改数据库。
- 不做 Claude 以外的厂商。
- 不改 new-api 和 kiro.rs。

## 3. 验收

- 在 `src-tauri` 下跑 `cargo test --lib`，全部通过。不要跑 `cargo fmt`，这个仓库没有按默认格式整理过。
- `pnpm build`（`tsc && vite build`）通过。
- 界面：用 M4 的模拟 IPC 脚本（`E:\workspace\AI\.tools\e2e\m4_mock.js`）配合 Playwright 检查以下几点。`claude-opus-5-5` 显示五档，`claude-sonnet-4-6` 显示四档，`claude-sonnet-4-5` 和非 Claude 模型不显示选择器。给两个模型各选一个档位，来回切换后各自保持；刷新页面后仍然保持。`chat_send` 收到的 `effort` 和界面上选的一致，选"默认"时为 `null`。
- 线上验收由用户在服务器上看：连 ai.gourd.me，`claude-opus-5-5` 选 `max` 发一条，到 kiro.rs 的 `traces.db` 里看这条请求。new-api 渠道是 Anthropic 类型时，`client_effort` 应为 `adaptive:max`；是 OpenAI 兼容类型时应为 `effort:max`。两种情况下 `upstream_effort` 都应为 `output_config:max`。再选"默认"发一条，`client_effort` 应该和改动前的请求一样。

## 4. 风险

1. 客户端的表会和服务端脱节。new-api 或 kiro.rs 以后改了支持范围，客户端不会跟着变。选了不支持的档位不会报错，而是被悄悄降档（new-api `claude.go:456-473`，kiro.rs `converter.rs:522-532`），界面上显示的档位和实际执行的就对不上。以后改成从服务端拉档位时解决。
2. 看不到线上 new-api 的渠道配置，不确定 Claude 渠道是 Anthropic 类型还是 OpenAI 兼容类型。两种类型都认 `reasoning_effort`，但只能靠第 3 节的线上验收确认是否真的生效。
3. 第 1 节的表只核对了 new-api 和 kiro.rs 的代码，没有核对 Kiro 本身。Kiro 会给每个模型声明支持的档位，kiro.rs 管理后台的可用模型接口里能看到（`kiro.rs/src/admin/service.rs:187` 的 `supportedEfforts`，取自 `additionalModelRequestFieldsSchema` 里的 `output_config.effort` 枚举）。实施前让用户对照一次，有出入的话以 Kiro 声明的为准。
