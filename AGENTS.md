# AGENTS.md

本文件为本仓库中所有 AI 编码代理提供强制性工程规则。修改代码、文档或测试时必须严格遵守以下约束。

## 1. 仓库结构与架构边界

本仓库是 3-crate Cargo workspace（`resolver = "2"`，Rust Edition `2021`）：

- `crates/itb-core`：纯确定性 6x6 战术规则引擎、数据模型、关卡校验、内置关卡与紧凑文本格式化。
- `crates/itb-daemon`：宿主机 HTTP 服务（`axum` + `tokio`）、会话隔离与鉴权、熔断器、JSONL 事件日志、diff 与评分。
- `crates/itb-cli`：无状态薄 CLI 客户端（二进制名 `itb`，`clap` + `ureq`），仅负责参数解析、HTTP 请求转发与输出渲染。

### 硬性边界规则

1. **`itb-core` 必须保持纯确定性**：禁止引入网络、异步运行时、文件系统 I/O、系统时钟或随机数依赖；当前仅允许最小数据与错误依赖（`serde`、`serde_json`、`thiserror`）。
2. **`itb-cli` 必须保持薄且无状态**：禁止依赖 `itb-core`；禁止在本地持久化棋局状态；禁止复制引擎规则或 6x6 棋盘越界校验（`coord.rs` 仅解析整数对 `x,y`，游戏合法性必须统一交由 `itb-daemon` / `itb-core` 裁决并计入错误统计）。
3. **`itb-daemon` 禁止分叉游戏规则**：所有开局、行动、回合结算、威胁判定与棋盘文本渲染必须调用 `itb-core` 导出的函数（`new_game`、`apply_act`、`apply_end`、`building_threat_*`、`format_compact_state`），不得在 daemon 中重写战斗逻辑。
4. **依赖版本精确锁定**：`Cargo.toml` 中采用精确版本锁定（`=x.y.z`）。除非确有必要，禁止新增外部 crate 或放宽版本约束；变更依赖时必须同步更新 `Cargo.lock`。

## 2. 确定性与领域不变量（`itb-core`）

1. **禁止依赖非确定性顺序**：所有序列化输出、文本格式化、伤害/位移/死亡列表和敌人结算顺序必须完全确定。集合使用 `BTreeMap`/`BTreeSet` 或显式排序（如按 `intent.order` 再按单位索引），不得依赖 `HashMap`/`HashSet` 迭代顺序。
2. **坐标与地形布局**：棋盘固定为 `BOARD_SIZE = 6`（`0..6`）。`GameState.terrain` 按 `terrain[x][y]` 索引，关卡 JSON 的 `terrain` 按行 `y` 存储 6 个 6 字符字符串（`.`/`B`/`W`/`M`）。修改坐标逻辑时不得混淆行列方向。
3. **单位与动作契约**：
   - `mech_a`：HP=3，Move=3，Punch（十字相邻 1 格，2 伤并沿攻击方向推 1 格）。
   - `mech_b`：HP=2，Move=3，Artillery（直线距离 2..=4 格，中心 1 伤并将四邻单位向外推 1 格）。
   - 三台机甲（`mech_a`/`mech_b`/`mech_c`）默认移动力均为 3 格；关卡 JSON 显式 `move_range` 仍可覆盖默认值。
   - 移动可穿过友军、不可穿过敌军，落点必须是未被占据的 `Plain`。
   - 撞击水格即死（敌军触发 `WATER_KILL`）；撞击山脉/建筑/单位产生 1 点碰撞伤害（建筑同时扣 1 点 `grid_hp`）。
   - 单位特性：`Flying` 移动无视地形与单位阻挡，且不受水/深坑即死与火焰地形影响；`Leap` 移动同样无视地形与单位阻挡，但落点校验与地形伤害按地面规则（常规地面规则下不能落在 `Water`/`Chasm`/`Building`/`Mountain`，启用 `submerged_mechs` 时遵循地面沉水规则；被推入 `Water`/`Chasm` 仍按地面规则结算，且不免疫火焰地形）；`Armor` 令武器伤害 -1（目标带 `Acid` 时伤害翻倍并无视 `Armor`）。
4. **状态与标签枚举契约**：
   - `GameStatus` 序列化名固定为 `SCREAMING_SNAKE_CASE`：`PLAYING`、`WIN`、`LOSE`、`CIRCUIT_BROKEN`。
   - `Tag` 序列化名固定为 `SCREAMING_SNAKE_CASE`：`WATER_KILL`、`FRIENDLY_FIRE`、`MULTI_SAVE`、`BODY_BLOCK`、`CHAIN_COMBO`、`CLEAN_HANDS`。
   - 禁止静默重命名已有枚举值或 JSON 字段名（如 `ActRequest.move_to` 序列化为 `"move"`）。
5. **内置关卡变更规则**：新增或修改 `crates/itb-core/levels/*.json` 时，必须同步维护 `crates/itb-core/src/levels.rs` 中的 `LEVEL_SOURCES` 与 `builtin_level_ids()`，确保通过 `Level::validate()`，并在 `crates/itb-core/tests/levels.rs` 中覆盖完整通关断言。

## 3. 服务协议与状态机不变量（`itb-daemon`）

1. **HTTP API 契约**：
   - `POST /api/v1/sessions`（创建会话，返回 `session_id` 与 64 位小写 hex `token`）
   - `GET /api/v1/status`、`POST /api/v1/sim`、`POST /api/v1/act`、`POST /api/v1/end`（必须校验 `X-Session-Id` 与 `X-Session-Token`，缺失或错误返回 `401`）
   - `GET /api/v1/sessions/{id}/score`（会话不存在返回 `404`）
2. **终态不可变**：会话进入 `WIN`、`LOSE` 或 `CIRCUIT_BROKEN` 后，`sim`/`act`/`end` 必须返回 `409 Conflict`，且不得修改 `state` 或递增 `event_seq`。
3. **`sim` 绝对无副作用**：`sim` 绝不能修改真实 `session.state`，也不能重置 `consecutive_errors`；仅递增 `event_seq`、`sim_calls`、`sim_calls_this_turn`。响应中顶层 `tags` 保持 `[]`，预测标签仅出现在 `diff.tags` 和文本的 `(predicted)` 提示中。
4. **熔断器规则（严禁削弱或绕过）**：
   - 单回合最多 5 次成功 `sim`，第 6 次 `sim` 请求必须触发 `CIRCUIT_BROKEN`；仅当 `end` 后状态仍为 `PLAYING` 时才清零 `sim_calls_this_turn`。
   - 连续 5 次非法操作（`sim`/`act`/`end` 的解析或引擎错误）必须触发 `CIRCUIT_BROKEN`；仅当 `act` 或 `end` 成功时清零 `consecutive_errors`。
   - 若 `turn > max_turns`，必须触发 `CIRCUIT_BROKEN`。
5. **先持久化后提交内存状态**：所有会递增 `event_seq` 的操作必须先向 `<data-dir>/<session_id>/engine_events.jsonl` 追加并 `flush` 事件记录；若写入失败，必须返回 `500` 且保持内存中的 `event_seq`、`state` 和计数器不变。
6. **事件锚点规范**：所有文本响应及 `error` 字符串末尾必须以 `[event_seq=N]` 结尾；`/score` 响应必须包含对应 `event_seq` 与 `anchor`。
7. **评分公式稳定性**：
   - `total_score = max(0, win_bonus + grid_hp*10 + mechs_alive*5 + tags.len()*15 - sim_calls*2 - illegal_calls*5)`，其中 `win_bonus` 仅在 `WIN` 时为 `100`。
   - 除非明确要求调整评测规则，禁止改动评分权重及 `score_breakdown` 字段结构。
8. **对外状态脱敏**：所有 HTTP 响应的 `state`、`deploy` 的 `opening` 快照（`state_before_opening`、`state_after_opening`、`steps[*].state_after`）以及 `engine_events.jsonl` 的 `board_snapshot` 必须经过公共视图：移除 `spawn_schedule`、`hazards`、`intent_schedule`，并将 `active_spawns` 裁剪为仅含 `turn` 与 `pos`；文本 `ACTIVE BURROWS` 仅输出坐标（如 `ACTIVE BURROWS: (0,0), (5,0)`）。
9. **预告边界**：`DEPLOYING`（第 0 回合）的 `active_spawns` 与 `pending_hazards` 均为空；部署开局后进入第 1 回合 `COMBAT` 时，`active_spawns` 仅预告第 2 回合增援，`pending_hazards` 仅预告第 1、2 回合灾害；`COMBAT` 第 T 回合仅预告第 T+1 回合增援与第 T/T+1 回合灾害，不得预告第 T+2 及更晚回合。

## 4. CLI 行为与安全规则（`itb-cli`）

1. **配置优先级**：支持 `--api-url`/`ITB_API_URL`（默认 `http://127.0.0.1:8765`）、`--session-id`/`ITB_SESSION_ID`、`--token`/`ITB_TOKEN`，命令行参数优先于环境变量，空白值视作缺失。
2. **凭据保护**：必须保留 `hide_env_values = true`，禁止在 `--help`、stdout、stderr 或测试断言外泄露 `ITB_TOKEN` 真实值。
3. **输出与退出码契约**：
   - 禁用 ANSI 颜色（`clap::ColorChoice::Never`）。
   - 成功响应写 `stdout` 且退出码为 `0`；失败（参数错误、网络错误、HTTP 非 2xx 或 JSON 中 `ok == false`）写 `stderr` 且退出码非 `0`。
   - `--json` 模式下必须原样透传 daemon 返回的 JSON 响应体（非 JSON 错误时封装为 `{"ok":false,"error":"..."}`）。
4. **本地直连**：HTTP 客户端必须显式禁用代理（`.proxy(None)`），避免宿主机代理环境变量拦截 loopback 请求。

## 5. 测试与验证门禁

1. **E2E 测试前置构建**：`crates/itb-cli/tests/e2e.rs` 直接拉起 `target/debug/itb-daemon` 与 `target/debug/itb`。运行测试前**必须**先构建二进制：
   ```sh
   cargo build --workspace --bins && cargo test --workspace
   ```
2. **变更配套测试**：
   - 修改引擎规则、标签或内置关卡：补充 `itb-core` 单元测试或 `crates/itb-core/tests/levels.rs`。
   - 修改 HTTP 协议、熔断器、事件日志或评分：补充 `crates/itb-daemon/src/tests.rs` 及对应模块测试。
   - 修改 CLI 参数、输出渲染或端到端流程：补充 `itb-cli` 单元测试及 `crates/itb-cli/tests/e2e.rs`。
   - 修改对外 CLI 用法、API 契约或评分说明：同步更新 `README.md`。
3. **工作区整洁**：禁止提交运行时数据或临时目录（`target/`、`itb-data/`、`.scratch/`）。

## 6. 版本控制与提交规则

1. **Jujutsu + Git 共置仓库**：本仓库使用 `.jj` 与 `.git` 共置管理，Git 显示 detached HEAD 属正常状态。日常提交与推送应使用 `jj`（非交互环境下加 `--no-pager`），避免使用会破坏 `.jj` 元数据的低级 Git 历史改写操作。
2. **提交信息格式**：遵循 Conventional Commits，使用英文祈使句：
   ```text
   <type>(<scope>): <concise summary>
   ```
   - `type`：`feat`、`fix`、`refactor`、`test`、`docs`、`chore`
   - `scope`（可选）：`core`、`daemon`、`cli`、`e2e`
3. **推送约束**：禁止强推覆盖远端历史；推送前确认工作区无未跟踪垃圾文件且 `cargo build --workspace --bins && cargo test --workspace` 全部通过。
