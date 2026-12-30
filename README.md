# itb

`Into the Breach` 启发的 6x6 确定性回合制战术沙盒，用于本地 LLM 的规划评测。纯 Rust 核心 `itb-core`、宿主机 HTTP daemon `itb-daemon` 与无状态薄 CLI `itb-cli`（命令 `itb`）。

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

`--help` 查看参数；事件日志写入 `<data-dir>/<session_id>/engine_events.jsonl`。

## 创建会话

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

## 手动游玩 `01_water_kill`

```sh
export ITB=./target/release/itb
$ITB status
$ITB sim mech_a --move 2,1 --attack 2,2
$ITB act mech_a --move 2,1 --attack 2,2 --thought "punch bug_1 south into the water"
$ITB end --thought "resolve the turn"
curl -sS "$ITB_API_URL/api/v1/sessions/$ITB_SESSION_ID/score"
```

`sim` 不改变真实棋局，但计入本回合 sim 次数，且评分中每次扣 2 分。预期结果：`STATUS: WIN`、Grid HP 3/3、标签 `WATER_KILL` 与 `CLEAN_HANDS`；执行过上面 1 次 `sim` 时 `total_score` 为 168（跳过 `sim` 则为 170）。

## 回放播放器

本地评测（`skills/itb-local-eval/SKILL.md`）会为每关自动生成 `replay.html`。已有 `replay.jsonl` 也可手动渲染为离线自包含 HTML，直接打开：

```sh
mise exec -- python skills/itb-local-eval/scripts/render_replay.py \
  --replay <path>/replay.jsonl \
  --output <path>/replay.html \
  --title "01_water_kill · local-llm"
```

播放器是 3D 体素回放：把 three.js、12 组体素资产、回放数据和五个内置关卡演示都内联进单个 HTML，不请求网络。关卡下拉框包含当前回放及 `01_water_kill`、`02_friendly_fire`、`03_artillery_split`、`04_body_block`、`05_chain_combo` 的演示，也可导入 `replay.jsonl` 或回放 JSON。界面提供单屏/四视角、时间轴、本帧详情、棋盘单位名册、敌方意图与危险路径、Tactical Tags、模型思考与工具调用；可拖拽旋转、滚轮缩放镜头，并可用键盘 `Space`、`Left`/`Right`、`Home`/`End`、`Q`/`E`/`R`。

工具栏的「● 导出录像」会按 1x 自动播放当前回放，只录 3D 画布（自动隐藏工具栏、HUD 与面板），完成后自动下载视频（优先 WebM/VP9）。

## CLI 参考

```text
itb status [--json]
itb sim <unit_id> [--move X,Y] [--attack X,Y] [--json]
itb act <unit_id> [--move X,Y] [--attack X,Y] [--thought TEXT] [--json]
itb end [--thought TEXT] [--json]
```

环境变量 `ITB_API_URL`（默认 `http://127.0.0.1:8765`）、`ITB_SESSION_ID`、`ITB_TOKEN`；`--api-url`、`--session-id`、`--token` 覆盖对应环境变量，`--json` 输出原始 JSON。默认输出紧凑文本并以 `[event_seq=N]` 结尾；错误写入 stderr 且退出码非 0。`itb --help` 或 `itb <command> --help` 查看详情。

每回合最多 5 次成功 `sim`，第 6 次 `sim` 请求会触发 `CIRCUIT_BROKEN`；连续 5 次非法请求也会触发 `CIRCUIT_BROKEN`。
