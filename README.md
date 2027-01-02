# itb

`Into the Breach` 启发的 6x6 确定性多回合战术沙盒，用于本地 LLM 的规划评测。纯 Rust 核心 `itb-core`、宿主机 HTTP daemon `itb-daemon` 与无状态薄 CLI `itb-cli`（命令 `itb`）。

## 工具链

`mise.toml` 固定 Rust `stable` 与 Python `3.12`。首次使用执行 `mise install`；也可以启用 mise shell 集成后直接调用 `cargo` / `python`。

## 构建与测试

```sh
mise exec -- cargo build --release --workspace
mise exec -- cargo build --workspace --bins
mise exec -- cargo test --workspace
mise exec -- python -m unittest discover -s skills/itb-local-eval/tests -p 'test_*.py'
```

E2E 测试会直接启动 `target/debug/itb-daemon` 和 `target/debug/itb`，因此测试前需先执行 `mise exec -- cargo build --workspace --bins`。

## 启动 daemon

```sh
./target/release/itb-daemon --bind 127.0.0.1:8765 --data-dir ./itb-data
```

可选 `--levels-dir <PATH>` 额外加载目录内 `*.json` 外部关卡（内置关卡保留；启动时解析并校验，解析/校验失败或 ID 冲突则启动失败）。`--help` 查看参数；事件日志写入 `<data-dir>/<session_id>/engine_events.jsonl`。

## 创建会话与 HTTP API

```sh
curl -sS -X POST http://127.0.0.1:8765/api/v1/sessions \
  -H 'Content-Type: application/json' \
  -d '{"level_id":"01_water_kill","model_name":"local-llm","seed":7}'
```

响应包含 `session_id` 和 `token`：

```sh
export ITB_API_URL=http://127.0.0.1:8765
export ITB_SESSION_ID='<session_id from response>'
export ITB_TOKEN='<token from response>'
```

接口：

- `POST /api/v1/sessions`：创建会话。
- `GET /api/v1/status`、`POST /api/v1/sim`、`POST /api/v1/act`、`POST /api/v1/end`：查询状态、预测、行动与结束回合。`end` 的响应和 `end` 事件新增带版本号的 `resolution` 对象（当前版本 2，兼容旧版本 1），包含 `state_before_resolution` 与按结算顺序排列的 `steps`：`hazard`（灾害、`diff`、`state_after`）、`enemy`（`actor_id`、`intent`，`resolved` 时含 `diff` 与 `state_after`，`skipped` 时含 `skip_reason`）、`spawn`（`unit_id`、`pos`、`enemy_kind`，`spawned`/`blocked` 时含 `diff` 与 `state_after`，`blocked` 时另含 `occupant_id`，`skipped` 时含 `skip_reason`）、`burn`（`diff`、`state_after`）和 `start`（回合开始阶段实际改变状态的敌方非攻击动作，含 `actor_id`、`intent`、`diff`、`state_after`）。事件仍只记一条，`event_seq` 仅递增一次。
- `POST /api/v1/undo`：请求体 `{"unit_id":"..."}`，撤回本回合尚未行动的移动。
- `POST /api/v1/deploy`：请求体 `{"placements":{"mech_a":{"x":1,"y":2},...},"thought":"..."}`，仅在 `DEPLOYING` 阶段可用；一次原子请求放置全部机甲并立即执行一次开局开始阶段（先用落点刷新意图，再按 `intent.order` 逐个实际执行移动/结网等非攻击动作并清除 `move_to`，不再二次刷新意图，也不攻击）；攻击延后到第 1 回合结束时结算，保持第 1 回合与 `COMBAT`。响应和 `deploy` 事件新增带版本号的 `opening` 对象（当前版本 2，兼容旧版本 1），包含初始敌人、有序部署、`state_before_opening`/`state_after_opening` 状态快照、按序的 `resolved`/`skipped` 步骤（`resolved` 步骤含单步 `diff`）及 `final_status`；事件仍只记一条，`event_seq` 仅递增一次。开局阶段不产生伤害或标签，终态后的操作仍返回 409。`DEPLOYING` 阶段 `active_spawns`/`pending_hazards` 均为空；开局完成并进入第 1 回合 `COMBAT` 后，`active_spawns` 仅预告第 2 回合增援，`pending_hazards` 仅预告第 1、2 回合灾害。
- `GET /api/v1/sessions/{id}/score`：查看评分（会话不存在返回 404）。

`GET /api/v1/status`、`POST /api/v1/sim`、`POST /api/v1/act`、`POST /api/v1/end`、`POST /api/v1/undo`、`POST /api/v1/deploy` 需携带 `X-Session-Id` 与 `X-Session-Token` 请求头（缺失或错误返回 401）。`DEPLOYING` 阶段调用 `sim`/`act`/`end`/`undo` 返回 400；进入 `WIN`、`LOSE` 或 `CIRCUIT_BROKEN` 后，状态变更请求返回 409 且不修改状态或 `event_seq`。`deploy` 的开局开始阶段独立于 `end` 的结算阶段：前者只移动/结网，后者先结算灾害与当前攻击，再生成增援、灼烧并在继续游戏时执行下一回合开始阶段的移动/结网。`sim` 不改变真实棋局，顶层 `tags` 恒为 `[]`，预测标签仅出现在 `diff.tags` 与文本 `(predicted)` 中。文本响应与错误以 `[event_seq=N]` 结尾，`/score` 返回对应的 `event_seq` 与 `anchor`。评分公式：`max(0, win_bonus + grid_hp*10 + mechs_alive*5 + tags.len()*15 - sim_calls*2 - illegal_calls*5)`，`win_bonus` 仅在 `WIN` 时为 100。所有 HTTP 响应中的 `state`、`deploy` 的 `opening` 快照（`state_before_opening`、`state_after_opening`、`steps[*].state_after`）、`end` 的 `resolution` 快照（`state_before_resolution`、`steps[*].state_after`）以及 `engine_events.jsonl` 的 `board_snapshot` 均经过公共视图脱敏：移除 `spawn_schedule`、`hazards`、`intent_schedule`，`active_spawns` 仅保留 `turn` 与 `pos`；文本 `ACTIVE BURROWS` 仅列坐标（如 `ACTIVE BURROWS: (0,0), (5,0)`）。

## 手动游玩 `01_water_kill`

```sh
export ITB=./target/release/itb
$ITB status
$ITB deploy --pos mech_a=1,2 --pos mech_b=2,3 --pos mech_c=2,4 --thought "deploy for the opening"
$ITB sim mech_a --attack 2,2
$ITB act mech_a --attack 2,2 --thought "punch bug into the water"
$ITB act mech_b --move 0,3 --thought "reposition"
$ITB act mech_b --repair --thought "repair"
$ITB end --thought "resolve the turn"
$ITB act mech_a --move 1,0 --attack 0,0
$ITB end --thought "resolve the turn"
$ITB act mech_a --move 4,0 --attack 5,0
$ITB end --thought "resolve the turn"
curl -sS "$ITB_API_URL/api/v1/sessions/$ITB_SESSION_ID/score"
```

`deploy` 是原子操作，响应文本会包含 `OPENING:` 开局摘要。`sim` 不改变真实棋局，但计入本回合 sim 次数，且评分中每次扣 2 分。预期结果：`STATUS: WIN`、Grid HP 3/3、标签 `WATER_KILL` 与 `CLEAN_HANDS`；执行过上面 1 次 `sim` 时 `total_score` 为 173（跳过 `sim` 则为 175）。

## 多回合规则

- 每台机甲每回合可移动一次并攻击或维修一次，也可只执行其中一项；仅移动且尚未行动时可用 `undo` 撤回（被强制位移或原点被占据时不可撤回）。`--repair` 回复 1 HP 并清除 `OnFire`/`Acid`/`Frozen`，消耗攻击机会。
- 每回合固定顺序：回合开始先按 `intent.order` 实际执行敌方所有非攻击动作（移动到规划落点、Webber 对朝向相邻机甲结网，并清除已消费的 `move_to`），随后展示攻击意图；玩家完成所有机甲行动并结束回合后，只结算敌方攻击（从当前位置沿固定方向），不再移动或结网。
- 全部内置关卡以 `DEPLOYING` 阶段（第 0 回合）开始，用 `deploy` 一次放置全部机甲并立即执行一次开局开始阶段：刷新意图只做规划，敌人按 `intent.order` 逐个执行非攻击动作，不再二次刷新意图且不造成伤害，保持第 1 回合与 `COMBAT`；攻击留到第 1 回合结束时结算。`DEPLOYING`（第 0 回合）无增援与灾害预告；`COMBAT` 第 T 回合仅预告第 T+1 回合增援与第 T/T+1 回合灾害，不预告第 T+2 及更晚回合。
- 敌人优先使用当前回合的静态意图，其余由确定性 AI（`MeleeBug`、`Spitter`、`ArtilleryBug`、`Webber`）驱动；AI 优先攻击建筑、其次机甲，同档位下会避免命中友军；敌人意图包含规划落点 `move_to`（可选）与 `attack`（`false` 表示只移动不攻击），刷新意图不会提前移动敌人；意图展示后，开始阶段按 `intent.order` 执行非攻击动作，结束阶段按相同顺序只执行攻击；增援按回合到达，落点被占据时触发 `SPAWN_BLOCK` 并伤害占据者（机甲占据时记入同名标签），当前预告的落点通过 `active_spawns`（`turn`/`pos`）与文本 `ACTIVE BURROWS` 给出。三台机甲默认移动力均为 3 格（3/3/3，关卡 JSON 显式 `move_range` 可覆盖）；敌人移动力参考 `Into the Breach` 调整（近战/蛛网/炮虫 3 格、喷吐虫 2 格；第 10 关的飞行虫为 4 格），机动性调整后全部 10 个内置关卡仍可完美通关且建筑无损。
- 武器包括 `Punch`、`Cannon`、`Artillery`、`Grapple`、`Swap`、`Laser`、`SmokePulse`；单位特性包括 `Flying`（不受水/深坑即死与火焰地形影响）、`Leap`（移动时像 `Flying` 一样无视地形与单位阻挡，但落点校验与地形伤害按地面规则：常规地面规则下不能落在 `Water`/`Chasm`/`Building`/`Mountain`，启用 `submerged_mechs` 时遵循地面沉水规则；被推入 `Water`/`Chasm` 仍按地面规则结算，且不免疫火焰地形）与 `Armor`（令武器伤害 -1；目标带 `Acid` 时伤害翻倍并无视 `Armor`）。
- 地形与状态：`Forest` 受击后变 `Plain` 并起火，`Cracked` 受击后塌为 `Chasm`，`Mountain`/`CrackedMountain` 可被破坏，`Building` 拥有独立耐久且摧毁后变 `Plain`。地块状态 `Smoke`（烟中机甲不能攻击、敌军意图取消）、`Fire`（使非飞行单位 `OnFire`）、`Acid`（进入后附加 `Acid` 状态）；单位状态 `Shield`（抵挡一次伤害）、`Frozen`（无法移动或攻击，维修可解除）、`OnFire`（回合初受 1 点伤害）、`Acid`（武器伤害翻倍且无视 `Armor`）、`Webbed`（不能移动）。
- 关卡灾害（`Airstrike`、`TidalWave`）会在状态中通过 `HAZARD PREVIEW` 提前预告（`COMBAT` 第 T 回合仅预告第 T 与 T+1 回合，`DEPLOYING` 阶段不预告），并在指定回合结束时结算。

## 内置关卡

内置关卡共 10 个：`01_water_kill`、`02_friendly_fire`、`03_artillery_split`、`04_body_block`、`05_chain_combo`、`06_spawn_block`、`07_web_and_smoke`、`08_fire_acid_chain`、`09_three_mech_defense`、`10_swarm_siege`。全部 10 关都是使用经典 `Punch`/`Cannon`/`Artillery` 三机甲组合的完整部署关卡，并各自拥有完美解；`01_water_kill` 至 `08_fire_acid_chain` 最多 3 回合，`09_three_mech_defense` 最多 4 回合，`10_swarm_siege` 最多 6 回合：6 只初始虫加第 2-6 回合每回合 2 只共 10 只增援（全关 16 只），配合建筑、水域、森林、酸液、空袭与潮汐，存在全灭且三机甲存活、建筑零损伤的完美解。

## 回放播放器

本地评测（`skills/itb-local-eval/SKILL.md`）会为每关自动生成 `replay.html`。已有 `replay.jsonl` 也可手动渲染为离线自包含 HTML，直接打开：

```sh
mise exec -- python skills/itb-local-eval/scripts/render_replay.py \
  --replay <path>/replay.jsonl \
  --output <path>/replay.html \
  --title "01_water_kill · local-llm"
```

播放器是 3D 体素回放，支持部署阶段、新地形/地块状态、单位状态与特性、建筑耐久、增援与灾害预告等状态字段以及 `deploy`/`undo`/`repair` 等事件；森林/裂纹/裂纹山/深坑使用独立体素地块，烟/火/酸、护盾/蛛网、建筑加固、部署区、地洞、空袭与潮汐等以体素 VFX 覆盖层渲染；兼容旧回放与脱敏后的公共状态（`active_spawns` 仅含 `turn`/`pos`，`ACTIVE BURROWS` 仅含坐标）。对带有 `opening` 的 `deploy` 事件，播放器会依次演出开局现身 → 逐机部署轮廓 → 垂直降落 → 开局敌方开始阶段 → 交接；版本 2 的步骤逐个演出移动/结网，旧版本 1 的步骤按权威 `diff` 兼容播放攻击，`opening` 与 `sim` 预览也逐个移动/还原；旧回放缺少 `opening` 时回退到传统逐帧展示。对带有 `resolution` 的 `end` 事件，播放器按结算顺序逐步演出灾害、敌方攻击、增援生成或受阻撞击、灼烧，以及版本 2 的回合开始阶段移动/结网（`start` 步骤），并使用单步 `diff` 归因伤害与状态变化；受阻增援会在落点触发冲击后再伤害占据者，旧回放缺少 `resolution` 时回退到聚合 `diff` 推断。敌方意图起点按引擎可达落点判断，失效的 `move_to` 回退当前位置；敌方远程攻击前先转向目标，既有单位跨回合保留模型朝向，仅新创建的增援使用刷新后的意图朝向。它把 three.js、28 组体素资产、回放数据和内置关卡演示都内联进单个 HTML，不请求网络。关卡下拉框包含当前回放及 `01_water_kill`、`02_friendly_fire`、`03_artillery_split`、`04_body_block`、`05_chain_combo` 的演示，也可导入 `replay.jsonl` 或回放 JSON。界面提供单屏/四视角、时间轴、本帧详情、棋盘单位名册、敌方意图与危险路径、Tactical Tags、模型思考与工具调用；可拖拽旋转、滚轮缩放镜头，并可用键盘 `Space`、`Left`/`Right`、`Home`/`End`、`Q`/`E`/`R`。

工具栏的「● 导出录像」会按 1x 自动播放当前回放，只录 3D 画布（自动隐藏工具栏、HUD 与面板），完成后自动下载视频（优先 WebM/VP9）。

## CLI 参考

```text
itb status [--json]
itb sim <unit_id> [--move X,Y] [--attack X,Y] [--repair] [--json]
itb act <unit_id> [--move X,Y] [--attack X,Y] [--repair] [--thought TEXT] [--json]
itb undo <unit_id> [--json]
itb deploy --pos ID=X,Y ... [--thought TEXT] [--json]
itb end [--thought TEXT] [--json]
```

环境变量 `ITB_API_URL`（默认 `http://127.0.0.1:8765`）、`ITB_SESSION_ID`、`ITB_TOKEN`；`--api-url`、`--session-id`、`--token` 覆盖对应环境变量，`--json` 输出原始 JSON。默认输出紧凑文本并以 `[event_seq=N]` 结尾；错误写入 stderr 且退出码非 0。`itb --help` 或 `itb <command> --help` 查看详情。

`deploy` 仅在 `DEPLOYING` 阶段可用，一次放置全部机甲并执行一次开局开始阶段（移动/结网，不攻击），`--pos` 可重复（格式 `ID=X,Y`）；`--json` 输出包含 `opening` 对象。`undo` 撤回本回合尚未行动的移动，`--repair` 用于维修。

每回合最多 5 次成功 `sim`，第 6 次 `sim` 请求会触发 `CIRCUIT_BROKEN`；连续 5 次非法请求以及 `turn > max_turns` 也会触发 `CIRCUIT_BROKEN`。
