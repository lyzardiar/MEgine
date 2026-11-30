# 脚本断点调试器（DAP）与 TypeScript 源码映射规格

- **任务编号**：`task_b9a3f6e6`
- **所属分期**：[unity-capability-roadmap.md](unity-capability-roadmap.md) Phase 3A（脚本创作与断点调试闭环）
- **上游依赖**：[script-component-lifecycle.md](script-component-lifecycle.md)（承接第 5 节 `ScriptSourceLoader`、`StackFrameMapper`、`ScriptDebugHook` 与 `@mengine/sdk` 预留契约） · [script-component-lifecycle-ue.md](script-component-lifecycle-ue.md)
- **架构门禁基线**：严格遵守 `scripts/check-arch.py`（`me-script` 零 `serde_json`、单文件 `<= 600` 行、`Cargo.lock` `--locked` 离线可重现构建）

---

## 1. 锁版 QuickJS-NG 核查结论与可行技术路径

### 1.1 当前锁定版本与底层源码核实

经核查仓库 `Cargo.lock` 与本地 vendored C 源码，当前脚本运行时锁定矩阵如下：

| 层级 | 锁定包与版本 | 核实位置与关键底层事实 |
| --- | --- | --- |
| Rust 安全绑定 | `rquickjs 0.15.0` / `rquickjs-core 0.15.0` / `rquickjs-sys 0.15.0` | `Cargo.lock:3239-3262`（启用 `features = ["array-buffer"]`）。 |
| 内嵌 C 引擎 | **QuickJS-NG `0.18.0`**（`QJS_VERSION_MAJOR=0, MINOR=18, PATCH=0`） | `rquickjs-sys-0.15.0/quickjs/quickjs.h:1515-1520`。 |
| `debugger;` 语句行为 | **编译期空操作（No-op）** | `quickjs.c:30543` 在 `case TOK_DEBUGGER:` 处显式注释 `/* currently no debugger, so just skip the keyword */`，`quickjs-opcode.h` 不存在任何断点或单步字节码指令。 |
| 栈帧与局部变量内部结构 | **C 编译单元私有，未导出公开 API** | `JSStackFrame`（`quickjs.c:444`）、`JSVarRef`、`JSFunctionBytecode` 与 `build_backtrace`（`quickjs.c:8431`）均为 `quickjs.c` 内部私有定义，`quickjs.h` 未暴露任何 `JS_SetBreakpoint` 或帧局部变量枚举函数。 |
| 中断处理器（`JS_SetInterruptHandler`） | **粗粒度轮询且强制抛不可捕获异常** | `quickjs.c:8899-8920` 每递减 `JS_INTERRUPT_COUNTER_INIT`（循环回边与函数调用）才轮询一次回调，且返回非零时立即调用 `JS_ThrowInterrupted` 中止执行；适用于 `50 ms` 死循环看门狗，不可用于逐行无损暂停与继续。 |

### 1.2 接入方案对比与最终选型

| 候选路径 | 原理简述 | 评估结论 |
| --- | --- | --- |
| **方案 A（否决）**：Fork 并魔改 `rquickjs-sys` 内置 `quickjs.c` 字节码解释器 | 在 `JS_CallInternal` 每条字节码循环内插入行号比对与私有 `JSStackFrame` 读取 | **否决**：破坏 `Cargo.lock` 对 crates.io 官方 `rquickjs-sys 0.15.0` 的校验和锁定，违背 `--locked` 构建约束，且强耦合 C 解释器私有栈布局，升级维护风险极高。 |
| **方案 B（选定）**：**调试态源码级语句插桩（`DebugRewritePass`）+ 共享 `Uint8Array` 断点位图 + 块级词法求值闭包** | 仅在 Editor 启用调试会话时对加载后的可执行 JS 注入零分配快路径位图判断与块级 `(k) => eval(k)` 作用域访问器；`me-player` 与非调试运行保持 100% 原始未插桩代码 | **选定**：完全基于官方 `rquickjs 0.15.0` 公开安全 API 实现，支持运行中零重编译增删断点、跨帧局部变量检视、受控表达式求值与 `Step In / Over / Out`，且独立 Player 零性能损耗。 |

### 1.3 本地最小探针实测证据

已在本地验证目录 `tmp/docs-artifacts/task_b9a3f6e6/qjs-debug-probe/`（日志见 `tmp/docs-artifacts/task_b9a3f6e6/probe-output.log`）基于锁定的 `rquickjs 0.15.0` 完成双线程离线实测：

1. **原始 `debugger;` 核验**：`ctx.eval("let x = 40; debugger; x + 2")` 直接返回 `42`，证实未插桩时 `debugger;` 为空操作。
2. **块级词法作用域陷阱与修正**：实测发现若将 `(k) => eval(k)` 置于函数外层（`try` 块之外），QuickJS 无法读取 `try / if / for` 块内声明的 `let / const` 变量（抛 `ReferenceError`）；将 `const __me_ev = (k) => eval(k);` 置于对应词法块内部（或在命中的慢路径 `if (__me_ctrl[0] | __me_bp[id]) __me_hit(id, (k) => eval(k));` 内原地构造）后，块内已初始化的 `const boost = 0.5`、`const scaled = 2.5`、外层形参 `speed = 10`、`this = {speed: 10, x: 1}` 以及尚未执行到的 `total = <uninitialized (TDZ)>` 全部精确可读，且同时可检视调用者栈帧 `onUpdate` 的局部变量 `frameTag = "F1"`。
3. **Rust 生命周期绑定约束**：在 `rquickjs 0.15.0` 闭包签名中直接使用 `Persistent<Value<'static>>`／`Persistent<Function<'static>>` 作为 `FromJs` 参数，可规避 `Ctx<'_>` 与 `Value<'_>` 不变生命周期冲突。
4. **实测延迟与看门狗协同指标**：
   - 断点命中 → 发送 `Stopped` → 拉取 `StackTrace` → 拉取顶层帧完整 `Locals` 端到端耗时：**`105.0 µs`（`0.105 ms`）**，远低于路线图 `< 50 ms` 准出线。
   - 在武装 `50 ms` 看门狗的前提下，于断点内人为暂停 **`120 ms`** 后执行 `StepOver -> StepOut -> StepIn -> Continue`，脚本无误杀正常跑完（`x = 4.0`）；紧接运行未暂停的 `while (true) {}` 死循环，看门狗在 **`50.0 ms`** 准时中断返回错误。

---

## 2. 首版功能范围与模块职责边界

### 2.1 首版范围与非目标

- **首版交付（In Scope）**：
  1. **TypeScript 即时类型擦除与 SourceMap v3 双向映射**：`me-asset` 支持 `.ts` 脚本资产与 `.ts.meta`（忽略 `.d.ts`）；`me-script` 内置零外部依赖的确定性 TS 转译器（`CachedTsTranspileLoader`）与 SourceMap v3 编解码器（`StackFrameMapper`），缓存落盘至 `<project>/Library/Cache/scripts/`。
  2. **本地安全 VS Code DAP 服务端（`me-script-dap`）**：仅绑定回环地址 `127.0.0.1`，实现 `initialize`、`attach`、`setBreakpoints`（含条件断点与非可执行行前向吸附）、`setExceptionBreakpoints`（`uncaught` / `all`）、`configurationDone`、`threads`、`pause`、`continue`、`next`（Step Over）、`stepIn`、`stepOut`、`stackTrace`、`scopes`、`variables`（支持嵌套对象与 `TypedArray` 分页展开）、`evaluate`（`hover` / `watch` / `repl` 只读安全沙箱）及 `disconnect` / `terminate`。
  3. **会话与编辑器协同**：支持 Edit 态预挂接缓存断点、Play 态动态增删断点、断点暂停期 `50 ms` 看门狗计时豁免、编辑器窗口保活与 `[Continue / Step / Stop]` 冻结横幅、VS Code 异常断连无损恢复运行、暂停中点击 Editor `Stop` 无死锁退出并完整还原编辑快照。
  4. **独立 `me-player` 兼容与零退化**：`me-player` 支持加载运行 `.ts` 与 `.js` 脚本（固定未插桩 `ReleaseUninstrumented` 模式），**物理不包含 `me-script-dap` 依赖、不监听任何网络端口**。
- **非目标（Out of Scope，后续迭代）**：
  - 跨机器远程公网调试、多 Worker 并发 JS 线程调试、运行期热替换正在栈上的函数体（Edit-and-Continue）、全量 TypeScript 跨文件类型检查（静态类型诊断由外部 VS Code `tsserver` 基于生成的 `scripts/sdk/mengine.d.ts` 承担）及逆向时间旅行调试。

### 2.2 模块职责与架构边界（严守 `check-arch.py`）

```mermaid
flowchart LR
    VSC["VS Code IDE<br/>(内置 JS/DAP 客户端)"] <-->|"TCP 127.0.0.1:port<br/>TCP_NODELAY · Content-Length JSON"| DAP["crates/me-script-dap<br/>(允许 serde_json · 独立 I/O 线程)"]
    DAP <-->|"纯 Rust mpsc 通道<br/>ScriptDebugCommand / Event (零 JSON)"| HOOK["crates/me-script<br/>(严禁 serde_json · <=600行/文件)"]
    HOOK --> TS["ts_strip.rs + sourcemap.rs<br/>TS 类型擦除与 VLQ 映射"]
    HOOK --> INSTR["debug_rewrite.rs + debug_hook.rs<br/>调试插桩 · 影栈 · 看门狗豁免"]
    ED["crates/me-editor<br/>Play/Stop · 暂停横幅 · --verify-script-debugger"] --> DAP
    ED --> HOOK
    PL["crates/me-player<br/>仅未插桩执行 · 零网络端口"] --> HOOK
```

| Crate / 模块 | 文件拆分规划（每文件 `<= 600` 行） | 核心边界约束 |
| --- | --- | --- |
| `crates/me-asset` | 扩展 `meta.rs`、`sprite_index.rs` 同级脚本索引 | `ImporterKind::Script` 识别 `assets/**/*.js`、`.mjs`、`.ts`；**显式排除 `*.d.ts`**，防止类型声明文件被当作组件脚本导入。 |
| `crates/me-script` | `ts_strip.rs`、`sourcemap.rs`、`debug_rewrite.rs`、`debug_hook.rs`（配合上游 `loader.rs`、`vm.rs`、`lifecycle.rs`） | **严禁依赖 `serde_json`**。SourceMap v3 固定 7 字段 JSON 外壳由 `sourcemap.rs` 内置极简转义读写器与 Base64-VLQ 编解码器处理；向外部仅暴露纯 Rust `ScriptDebugHook`、`JsStackInspector` 与 `VmExecutionMode`。 |
| `crates/me-script-dap`（新增） | `lib.rs`、`protocol.rs`、`server.rs`、`session.rs` | 仅依赖 `me-base`、`me-script`、`serde`、`serde_json`、`thiserror`、`tracing`（不在 `NO_SERDE_JSON_CRATES` 名单内，零 ECS／GPU 耦合）。负责 TCP 回环监听、DAP 报文解析与变量引用句柄映射。 |
| `crates/me-editor` | `script_debug_ui.rs`、`headless_script_debugger.rs` | 管理编辑器侧 DAP 服务开关、端口状态文件写入、断点暂停期 60 Hz 轻量窗口事件泵与冻结提示条，以及 `--nographics --verify-script-debugger <输出目录>`。 |
| `crates/me-player` | 复用 `me-script::CachedTsTranspileLoader` | 固定传入 `VmExecutionMode::Uninstrumented`，不链接 `me-script-dap`。 |

---

## 3. TypeScript 即时转译、SourceMap v3 与调试插桩规范

### 3.1 TypeScript 语法支持矩阵与 1:1 保行转译（`ts_strip.rs`）

为在不引入重型外部 AST 依赖的前提下保证 `--locked` 离线构建与确定性行号对应，`ts_strip.rs` 采用词法感知递归扫描器（精确识别字符串、模板字符串 `${...}` 嵌套、正则字面量与单多行注释），将非运行时类型语法**原位替换为空格并完整保留全部换行符 `\n`**：

| 语法类别 | 处理方式 | 行列映射效果 |
| --- | --- | --- |
| `import type ...` / `export type ...` / `interface ...` / `type Foo = ...` | 整段非换行字符替换为空格，保留原 `\n` | 后续所有可执行语句的**行号与原 `.ts` 100% 恒等**。 |
| 具值导入内联 `import { type A, b } from "./x.ts"` | 擦除 `type A,`；模块后缀 `.ts` 统一规范化为工程内模块标识 `"assets/.../x.ts"` 交由 `ScriptSourceLoader` 解析 | 同行语句行号不变，同行后续 token 列偏移记入 SourceMap v3。 |
| 变量、参数、返回值类型注解（`x: number = 1`、`fn(a?: string): void`） | 擦除 `?` 与 `: Type` 片段为空格 | 行号 100% 恒等，列号精确映射。 |
| 泛型参数与断言（`fn<T extends Bar>()`、`v as Foo`、`v satisfies Bar`、`v!`） | 擦除泛型形参／实参、后缀 `!` 及 `as/satisfies Type` 为空格 | `v` 表达式起始行列保持不变。 |
| 类字段修饰符（`public / private / protected / readonly / override`） | 原位替换为空格 | 类方法与字段初始化行号不变。 |
| 简单数值／字符串 `enum E { A = 0, B = 1 }` | 降级为同行跨度的冻结 IIFE 对象 `const E = Object.freeze({ A: 0, B: 1 });` | 生成段起止映射回原 `enum` 声明行。 |
| **首版显式拦截的语法** | 装饰器 `@decorator`、`namespace`、`const enum`、构造函数参数属性 `constructor(private x: number)`、`.tsx` JSX | **严禁静默产出错位代码**：转译器立即返回 `ScriptError::TsUnsupportedSyntax { path, line, column, feature }`，Editor Console 输出可点击行列错误并将对应槽标为 `Faulted(ModuleEval)`。 |

- **转译产物缓存**：缓存键为 `BLAKE3(TRANSPILER_REV || module_specifier || raw_ts_bytes)`，落盘为 `<project>/Library/Cache/scripts/<hash>.mjs` 与 `<hash>.mjs.map`（SourceMap v3 标准格式：`version: 3`, `file`, `sources`, `names`, `mappings`）。文件内容未变时直接命中缓存。

### 3.2 SourceMap v3 双向查询与断点行号吸附规则（`sourcemap.rs`）

1. **正向吸附（IDE `setBreakpoints`：`TS 行列 -> 插桩点 site_id`）**：
   - 每个可执行模块在 `DebugRewritePass` 阶段产出一张按 `(orig_line, orig_col)` 升序排列的 `Vec<StatementSite>` 表（每个 `site_id` 记录所属函数范围 `[fn_start_line, fn_end_line]`、原文件 `1`-based 行列号及在该位置可见的词法标识符列表）。
   - 当 VS Code 在 `orig_line = L` 请求断点：
     1) 若存在 `site.orig_line == L`（若有多个语句且未指定 `column`，取该行首个 `site_id`；指定 `column` 时取 `orig_col >= column` 的首个站点），直接绑定并返回 `verified: true, line: L`。
     2) 若 `L` 落在注释、空行、`interface` 或函数内 `type` 声明行（如 `type LocalVec = ...`），在**同一函数体（或模块顶层）范围内**向后查找满足 `site.orig_line > L` 的最小可执行站点 `S_next`，绑定至 `S_next` 并向 VS Code 返回 `verified: true, line: S_next.orig_line`（光标自动吸附至首个真实可执行行）。
     3) 若 `L` 之后直至函数／文件末尾均无可执行语句，返回 `verified: false, message: "No executable statement at or after line L"`，严禁跨函数误吸到下一个无关函数内。
2. **反向还原（VM -> IDE 栈帧与异常堆栈）**：
   - 暂停栈帧直接读取 `StatementSite[site_id]` 的 `(orig_path, orig_line, orig_col)`；
   - 未插桩模式（`me-player` 或普通 Play）抛出的原生 QuickJS `Error.stack` 字符串（格式 `at fnName (assets/scripts/DebugMover.ts:21:19)`）统一经 `StackFrameMapper::map_location` 通过二分查找 VLQ 段还原为原 `.ts` 行列号。

### 3.3 调试态源码插桩契约（`debug_rewrite.rs`）

仅当会话以 `VmExecutionMode::DebugInstrumented` 启动时，模块源码在送入 `rquickjs::Module::declare` 前执行一次确定性插桩（`VmExecutionMode::Uninstrumented` 完全跳过本步）：

```javascript
// 插桩后的函数形态示意（仅在 DebugInstrumented 会话内存在于内存）
onUpdate(ctx, dt) {
  let __me_f = __me_enter(1, 3, this, (k) => eval(k));
  try {
    if (__me_ctrl[0] | __me_bp[3]) __me_hit(3, (k) => eval(k));
    this.frameCount += 1;
    if (__me_ctrl[0] | __me_bp[4]) __me_hit(4, (k) => eval(k));
    const rawDelta = Math.round(this.speed * dt * 1000) / 1000;
    if (__me_ctrl[0] | __me_bp[5]) __me_hit(5, (k) => eval(k));
    __me_site(5, (k) => eval(k));
    const applied = clampStep(rawDelta, this.maxStep);
    ...
  } catch (__me_e) {
    __me_on_exc(__me_f, __me_e);
    throw __me_e;
  } finally {
    __me_leave(__me_f);
  }
}
```

- **零分配快路径保证**：`__me_ctrl`（长度 `1` 的 `Uint8Array`，`0 = 正常运行`，`1 = 单步或请求异步暂停`）与 `__me_bp`（按全局 `site_id` 索引的 `Uint8Array`，`0 = 无断点`，`1 = 已设断点`）常驻 `globalThis`。未命中且非单步时仅执行两次 `Uint8Array` 字节读取与按位或，**不分配箭头闭包、不跨越 Rust FFI**。
- **`debugger;` 关键字恢复**：`DebugRewritePass` 将源码中的 `debugger;` 语句改写为无条件调用 `__me_hit(site_id, (k) => eval(k), true);`，补齐 QuickJS-NG `0.18.0` 缺失的原生 `debugger;` 语义。
- **条件断点与命中计数**：`setBreakpoints` 若附带 `condition` 表达式或 `hitCondition`，对应 `site_id` 仍在 `__me_bp[site_id]` 置 `1`；进入 `__me_hit` 后先在当前帧闭包内以 `10 ms` 子看门狗求值 `condition`，结果为真才触发暂停，为假或抛错则记一次调试控制台提示并立即继续执行。

---

## 4. VS Code 本地 DAP 会话、暂停检视与恢复状态机

### 4.1 本地网络绑定、安全边界与 VS Code 配置

1. **安全监听规则**：
   - `me-script-dap` **仅允许绑定 `127.0.0.1:<port>`**（传入非回环 IP 直接返回 `DapError::NonLoopbackForbidden`）。默认端口 `9229`；Editor 支持 `--dap-port <u16>`（传 `0` 时由操作系统分配空闲临时端口）。
   - TCP 监听建立后立即对服务端及接入的 `TcpStream` 启用 **`set_nodelay(true)`**（消除 Windows 回环 Nagle 40 ms 延迟），并将当前会话连接元数据写入 `<project>/Library/Temp/dap-session.json`（含 `pid`、`host: "127.0.0.1"`、`port`、`protocol: "dap"`；Editor 退出或关闭调试开关时删除该文件；`Library/` 已在 `.gitignore` 中忽略）。
   - 单实例连接策略：同一时刻仅接受 `1` 个活动 DAP 客户端连接；已有活动连接时新连接在读取握手前收到明确繁忙拒绝并关闭，旧连接断开后立即重新接受新连接。
2. **`me-cli new` 与工程模板生成的 `.vscode/launch.json` 标准配置**：
   ```json
   {
     "version": "0.2.0",
     "configurations": [
       {
         "name": "Attach to MEngine Editor",
         "type": "mengine-js",
         "request": "attach",
         "debugServer": 9229,
         "localRoot": "${workspaceFolder}"
       }
     ]
   }
   ```
   > [!NOTE]
   > VS Code 1.148.0 先检查 `mengine-js` 类型注册，再使用标准 `debugServer` 连接回环服务。仓内 [最小调试类型声明](../../scripts/vscode/mengine-js/package.json) 通过 `contributes.debuggers` 注册该类型，VS Code 直接建立 TCP 连接。隔离 profile 的复验入口见 [测试台账](../testing-batches.md#脚本调试器--dap-传输-subtask_2f4548dd)。若客户端发起 `request: "launch"`，服务端返回 `"MEngine scripts run inside me-editor; use request: \"attach\" with debugServer"`。

### 4.2 DAP 会话与 Play／Stop／断连状态机

```mermaid
stateDiagram-v2
    [*] --> Disabled : 默认关闭（Player 永久处于此态）
    Disabled --> ListeningIdle : Editor 开启 Script Debug（绑定 127.0.0.1:port）
    ListeningIdle --> AttachedEdit : VS Code attach（Edit 态缓存 PendingBreakpoints）
    ListeningIdle --> RunningPlay : 点击 Play（DebugInstrumented 编译，__me_ctrl=0）
    AttachedEdit --> RunningPlay : 点击 Play（绑定断点并回推 breakpoint verified 事件）
    RunningPlay --> RunningPlay : 动态 setBreakpoints（直接更新 __me_bp 字节表）
    RunningPlay --> PausedAtSite : 命中 __me_bp / 单步 / pause / debugger / 异常
    PausedAtSite --> PausedAtSite : stackTrace / scopes / variables / evaluate(只读)
    PausedAtSite --> RunningPlay : continue / next / stepIn / stepOut（补偿看门狗耗时）
    PausedAtSite --> RunningPlay : VS Code 断连 / disconnect（清空 __me_ctrl 与 __me_bp，自动恢复运行）
    PausedAtSite --> AttachedEdit : 点击 Editor Stop 或 DAP terminate（中断退栈 -> 销毁 VM -> 还原编辑快照）
    RunningPlay --> AttachedEdit : 点击 Editor Stop（保留 TCP 连接供下一轮 Play 复用）
    RunningPlay --> ListeningIdle : VS Code 断连（Play 继续无损运行）
```

### 4.3 调用栈、作用域、变量分页与安全求值规则

| DAP 请求 | 响应与边界契约 |
| --- | --- |
| `threads` | 固定返回单线程 `[{ id: 1, name: "MEngine Script Main" }]`。 |
| `stackTrace` | 从 Rust 影栈顶向底按 `[startFrame .. startFrame + levels]` 切片返回 `StackFrame`：包含稳定 `id`、函数名（如 `"clampStep"`、`"onUpdate"`）、映射后的原文件绝对路径 `source.path` 及 `1`-based `line` / `column`。 |
| `scopes` | 对任意有效栈帧 `frameId`（含顶层帧与全部调用者帧）依次返回：<br/>1) **`Locals`**：当前帧形参及当前块可见的 `let / const / var` 局部变量（尚未执行初始化的绑定捕获 `ReferenceError` 后显示为 `"<uninitialized (TDZ)>"`，绝不使调试器报错）；<br/>2) **`Instance (this)`**：当前生命周期实例 `this` 对象（含已合并的序列化字段如 `speed`、`maxStep` 及运行期挂载属性）；<br/>3) **`Global (ME)`**：只读展示 `ctx.time` 与 `ME` 宿主摘要。 |
| `variables` | 基本类型直接格式化值与 `type`；`Object`、`Array`、`Map`、`Set` 在当前暂停周期内分配递增 `variablesReference: u32`（恢复执行时一次性清空句柄池防止 `Persistent` 内存泄漏）。<br/>**大数组与 TypedArray 保护**：普通对象属性单次最多返回 `256` 项；`Array` 与 `ArrayBuffer` / `TypedArray`（如批处理 `Float32Array`）设置 `indexedVariables = length`，支持按 `[start, count]`（默认每页 `100` 项）分页读取。 |
| `evaluate` | 在目标 `frameId` 的词法闭包内求值表达式：<br/>- **安全写屏障**：暂停期求值临时开启 `HostApiReadOnlyGuard`，若表达式试图调用 `ctx.setPosition / setText / setActive` 等写接口，拒绝入队并返回 `"Error: World mutation is disabled during debugger evaluation"`，确保悬停查看变量绝不污染 ECS 状态；<br/>- **独立求值子超时**：单次 `evaluate` 武装独立的 `25 ms` 中断预算，防止在 Watch 面板误写死循环卡死暂停会话。 |

### 4.4 看门狗计时豁免、窗口保活与异常退栈保证

1. **暂停期 `50 ms` 看门狗精确扣除**：
   - `ScriptWatchdog` 维护 `active_deadline: Option<Instant>` 与原子标志 `paused_in_debugger: AtomicBool`。
   - 进入 `on_breakpoint_or_step` 或 `on_exception_thrown` 阻塞循环前：先置 `paused_in_debugger = true` 并记录 `pause_entered = Instant::now()`（此时即使 QuickJS 触发中断轮询也立即返回 `false`）。
   - 收到恢复命令退出阻塞循环前：计算 `paused_elapsed = pause_entered.elapsed()`，将外层回调的 `active_deadline` 顺延 `+ paused_elapsed`，再置 `paused_in_debugger = false`（并对 `evaluate` 子求值临时保存／恢复外层截止时刻）。因此开发者在断点处停留数分钟甚至数小时，恢复后仍享有完整的剩余纯 JS 执行时间配额；而一旦恢复后落入真死循环，仍在 `50 ms` 纯执行时间内准时熔断。
2. **断点暂停期 Editor 界面保活与 `Stop` 退栈**：
   - 主线程阻塞等待 DAP 指令期间，以 `16 ms` 超时轮询 `mpsc::Receiver::recv_timeout`：每次超时回调编辑器的受限保活钩子（重绘冻结的 `Game` 视口顶部横幅 `⏸ PAUSED IN DEBUGGER (<file>:<line>) · [F5 Continue] [F10 Step Over] [Stop]`，仅响应调试控制按钮与顶栏 `Stop` 按钮，屏蔽场景编辑与重入 `app.tick`）。
   - 若暂停期间用户点击 Editor **`Stop`**（或发送 DAP `terminate`）：钩子置位 `abort_for_stop = true` 并使 `JSInterruptHandler` 立即返回 `1`，利用 QuickJS 不可捕获中断在 `< 1 ms` 内干净退栈（跳过 `StagedScriptOps` 提交与后续生命周期回调），立即销毁运行期 `QuickJsVm` 并从 `edit_snapshot` 完整恢复作者态变换、UI 文本、撤销栈及 `scene_dirty`；同时保持 TCP 监听或已挂接的 DAP 连接不断开（向客户端发送线程退出事件或在下一次 `Play` 重新激活），无需每次 `Stop` 后在 VS Code 手工重连。
3. **VS Code 意外断连恢复**：
   - 若暂停期间或运行期间 TCP 连接断开（进程崩溃、网络关闭或用户点击 VS Code `Disconnect`），I/O 线程投递 `ClientDisconnected`：调试钩子立即清零 `__me_ctrl[0] = 0` 与整张 `__me_bp` 表、顺延看门狗并解除阻塞，当前 `Play` 会话无缝恢复全速实时运行。

---

## 5. 双端可复现验收夹具、断言与延迟测量方案

实现任务须提供夹具 `assets/script-debugger-mvp/`（配齐全部 `.meta` 并通过 `npm run check:asset-meta`）及 Editor 无窗口自检入口 `--nographics --verify-script-debugger <输出目录>`。所有日志、DAP 报文记录、耗时统计与截图统一输出至 `tmp/docs-artifacts/testing-batches/script-debugger/`，严禁写入 `docs/`。

### 5.1 固定验收夹具（`assets/script-debugger-mvp/`，行号严格固定）

1. **`assets/script-debugger-mvp/Scripts/MathHelper.js`**（4 行，检验跨模块 JS 调用栈与 `Step Into / Step Out`）：
   ```javascript
   export function clampStep(rawDelta, maxStep) {
     const clamped = rawDelta > maxStep ? maxStep : rawDelta;
     return clamped;
   }
   ```
2. **`assets/script-debugger-mvp/Scripts/DebugMover.ts`**（27 行，检验 TS 类型擦除、非可执行行断点吸附、SourceMap 行号还原、局部变量与 TDZ）：
   ```typescript
   import { clampStep } from "./MathHelper.js";

   export interface MoveStats {
     readonly frame: number;
     readonly appliedDelta: number;
   }

   export default {
     fields: {
       speed: { type: "f32", default: 2.0 },
       maxStep: { type: "f32", default: 0.4 },
       hudLabel: { type: "entity" },
     },
     onStart(ctx: ScriptContext): void {
       this.frameCount = 0;
     },
     onUpdate(ctx: ScriptContext, dt: number): void {
       type LocalVec = [number, number, number];
       this.frameCount += 1;
       const rawDelta: number = Math.round(this.speed * dt * 1000) / 1000;
       const applied: number = clampStep(rawDelta, this.maxStep);
       const stats: MoveStats = { frame: this.frameCount, appliedDelta: applied };
       const pos: LocalVec = ctx.getTransform().position;
       ctx.setPosition(ctx.entity, [pos[0] + stats.appliedDelta, pos[1], pos[2]]);
       ctx.setText(this.hudLabel, `TS:F${stats.frame}:D${stats.appliedDelta.toFixed(2)}`);
     },
   };
   ```
3. **场景 `assets/script-debugger-mvp/scenes/Main.mscene.ron`**（`1280 × 720`，正交相机 `size = 5.0`，固定步／帧步长 `dt = 1.0 / 60.0`）：
   - `DebugActor`（`stable_id = 2`）：初始位置 `(-2.0, 0.0, 0.0)`，挂载 `DebugMover.ts`，场景覆写字段 **`speed = 30.0`**、**`maxStep = 0.25`**、`hudLabel = Entity(11)`（故每帧 `rawDelta = 0.5`，经 `clampStep(0.5, 0.25)` 后精确返回 **`0.25`**）。
   - `HudStatusText`（`stable_id = 11`）：`ScreenSpaceOverlay` Canvas 下的 `UiText`，编辑态初值 `"TS:Edit"`。

### 5.2 断点位置、单步轨迹、变量预期值与恢复测试矩阵

`--verify-script-debugger` 启动内置回环 TCP DAP 客户端（`127.0.0.1:0` 自动分配端口，`TCP_NODELAY = true`），按以下顺序执行真实 TCP JSON-RPC 往返并逐项断言：

| 步骤 | 操作与断点／命令 | 预期停止位置（原文件路径与 `1`-based 行号） | 栈帧与变量／状态精确断言 |
| --- | --- | --- | --- |
| **S1 · Edit 态预挂接与非执行行吸附** | Edit 态连接 DAP，发送 `setBreakpoints` 在 `DebugMover.ts` 的 **第 18 行**（纯类型声明 `type LocalVec`）与 **第 21 行**，再点击 `Play` | 收到 `breakpoint` 事件或响应：第 18 行自动吸附为 **`verified: true, line: 19`**；第 21 行 **`verified: true, line: 21`**；第 1 帧首先停在 `DebugMover.ts:19` | `frame[0]` 为 `onUpdate`（`DebugMover.ts:19`）；`this.speed == 30`、`this.maxStep == 0.25`、`this.frameCount == 0`、`rawDelta == "<uninitialized (TDZ)>"`。 |
| **S2 · 继续至同行第二断点** | 发送 `continue` | 停在 `DebugMover.ts:21`（调用 `clampStep` 前） | `this.frameCount == 1`、`rawDelta == 0.5`、`applied == "<uninitialized (TDZ)>"`。 |
| **S3 · 跨模块 `Step Into` 与双帧检视** | 发送 `stepIn` | 跨文件进入 `MathHelper.js:2` | 调用栈共 **2 帧**：<br/>- `frame[0]`：`clampStep` @ `MathHelper.js:2`，`rawDelta == 0.5`, `maxStep == 0.25`, `clamped == "<uninitialized (TDZ)>"`；<br/>- `frame[1]`：`onUpdate` @ `DebugMover.ts:21`，`rawDelta == 0.5`, `this.frameCount == 1`。 |
| **S4 · 函数内 `Step Over`** | 发送 `next` | 停在 `MathHelper.js:3`（`return clamped;`） | `frame[0]` 中 `clamped == 0.25`。 |
| **S5 · 跨模块 `Step Out`** | 发送 `stepOut` | 返回调用者并停在 `DebugMover.ts:22` | `frame[0]`（`onUpdate` @ `DebugMover.ts:22`）中 `applied == 0.25`，`stats == "<uninitialized (TDZ)>"`。 |
| **S6 · 对象展开与只读 `evaluate` 写屏障** | 发送 `next` 停在 `DebugMover.ts:23`；展开 `stats` 的子 `variablesReference`；执行 `evaluate("stats.appliedDelta * 4")` 与 `evaluate("ctx.setText(this.hudLabel, 'HACK')")` | 仍停在 `DebugMover.ts:23` | `stats` 展开含 `frame == 1`、`appliedDelta == 0.25`；首个 `evaluate` 返回 `"1"`；第二个写操作被只读屏障拦截返回错误，且 `HudStatusText` 保持 `"TS:Edit"` 未被篡改。 |
| **S7 · 长时间暂停豁免看门狗 + `Continue`** | 在 `DebugMover.ts:23` 保持暂停睡眠 **`250 ms`**（`5×` 于 `50 ms` 看门狗上限），随后移除第 19 行断点并发送 `continue` 完成第 1 帧 | 第 1 帧无超时错误正常完成 | `DebugActor` 位置变为 `(-1.75, 0.0, 0.0)`，`HudStatusText == "TS:F1:D0.25"`，零 `ExecutionTimeout` 报错。 |
| **S8 · 暂停中断连自动恢复（Disconnect）** | 推进第 2 帧停在 `DebugMover.ts:21`（`this.frameCount == 2`），客户端直接关闭 TCP 连接模拟 VS Code 崩溃断连 | 编辑器自动解除断点阻塞并跑完第 2 帧 | `DebugActor` 位置变为 `(-1.50, 0.0, 0.0)`，`HudStatusText == "TS:F2:D0.25"`。 |
| **S9 · 重连与暂停期点击 `Stop` 恢复** | 客户端重新连接 DAP 并设第 21 行断点；推进第 3 帧停在 `DebugMover.ts:21`（`this.frameCount == 3`）；**在保持暂停状态下触发 Editor `Stop`** | `< 50 ms` 内无死锁退栈，DAP 收到会话结束通知，Editor 退回编辑态 | `DebugActor` 还原为编辑初值 `(-2.0, 0.0, 0.0)`，`HudStatusText == "TS:Edit"`，`scene_dirty == false`，撤销栈完整保留。 |

### 5.3 断点命中到变量可读延迟（Hit-to-Variables Latency）测量方法

为客观验证路线图 Phase 3A **`断点命中与变量检视延迟 < 50 ms`** 准出标准，`--verify-script-debugger` 内置标准化端到端计时环：

1. **起止打点定义（同一单调时钟 `std::time::Instant`）**：
   - **起点 $t_{\text{hit}}$**：脚本主线程进入 `__me_hit` 确认需要暂停、尚未向 TCP 通道写出 `stopped` 事件之前的精确时刻（以单调纳秒偏移随测试诊断结构记录）。
   - **终点 $t_{\text{vars}}$**：独立回环 TCP DAP 客户端线程完整走完标准四步串行协议——① 从 socket 读取并反序列化 `event: "stopped"` → ② 发送 `request: "stackTrace"` 并收到栈帧列表 → ③ 对 `frame[0]` 发送 `request: "scopes"` 并收到 `Locals` 的 `variablesReference` → ④ 发送 `request: "variables"` 并解析完 `frame[0]` 全部局部变量 JSON 负载后的精确时刻。
   - 单次端到端延迟定义为 $\Delta t = t_{\text{vars}} - t_{\text{hit}}$（涵盖 Rust 钩子挂起、跨线程唤醒、4 次真实 TCP 回环往返与 JSON 编解码、QuickJS 词法闭包求值及变量序列化全链路）。
2. **采样轮次与准出门禁**：
   - 在 Release 构建下连续执行 `20` 帧断点命中—四步读取—`continue` 循环（丢弃首帧冷启动连接样本或同时记录首帧值），向 `<输出目录>/latency-report.ron` 输出全部样本及 `first_ms / min_ms / median_ms / p95_ms / max_ms`。
   - **硬性准出门禁**：断言每次读取的变量值精确匹配且 **`p95_ms < 50.0`**。

### 5.4 双端无窗口复现命令与 Player 回归

在仓库根目录执行以下 PowerShell 脚本（产物全部位于 `tmp/docs-artifacts/testing-batches/script-debugger/`）：

```powershell
$base = 'tmp/docs-artifacts/testing-batches/script-debugger'
$run = Join-Path $base ([guid]::NewGuid().ToString('N'))
New-Item -ItemType Directory -Force -Path $run | Out-Null

function Invoke-CheckedNative {
    param([string]$Exe, [string[]]$Arguments)
    & $Exe @Arguments 2>&1
    if ($LASTEXITCODE -ne 0) { throw "$Exe exited with $LASTEXITCODE" }
}

# 1. 架构红线（验证 me-script 零 serde_json 且单文件 <= 600 行）与单元测试
Invoke-CheckedNative -Exe 'python' -Arguments @('scripts/check-arch.py')
Invoke-CheckedNative -Exe 'cargo' -Arguments @('test','--locked','-p','me-asset','-p','me-script','-p','me-script-dap','-p','me-editor','-p','me-player')
Invoke-CheckedNative -Exe 'cargo' -Arguments @('build','--locked','--release','-p','me-editor','-p','me-player')

$editor = '.\target\release\me-editor.exe'
$player = '.\target\release\me-player.exe'
Get-FileHash -Algorithm SHA256 $editor, $player | Tee-Object -FilePath "$run/hashes.txt"

# 2. Editor 无窗口 DAP 全链路验收（S1..S9 + 20 轮延迟测量 p95 < 50ms + 非法 TS 语法拦截）
Invoke-CheckedNative -Exe $editor -Arguments @('--nographics','--verify-script-debugger',"$run/editor") |
    Tee-Object -FilePath "$run/editor-dap.log"

# 3. 独立 Player 运行同一 TS 场景（验证未插桩 TS 转译执行、零网络监听与第 4 帧结果 TS:F4:D0.25 / x=-1.0）
Invoke-CheckedNative -Exe $player -Arguments @(
    '--project', "$run/editor/project",
    '--scene', 'assets/script-debugger-mvp/scenes/Main.mscene.ron',
    '--width', '1280', '--height', '720', '--frames', '4',
    '--headless-capture', "$run/player-ts-f4.png"
) | Tee-Object -FilePath "$run/player-ts.log"

# 4. 上游 JS 生命周期夹具与 Canvas 2D MVP 零退化回归
Invoke-CheckedNative -Exe $editor -Arguments @('--nographics','--verify-script-lifecycle',"$run/reg-lifecycle")
Invoke-CheckedNative -Exe $editor -Arguments @('--nographics','--verify-canvas-editor',"$run/reg-canvas")
```

实现任务完成后，按仓库《测试批次与任务交付》规范在 [testing-batches.md](../testing-batches.md) 登记涉及路径、待测命令与风险，达到 3 任务批次门槛时合并执行并归档实测 `p95_ms` 延迟、退出码与回归证据。
