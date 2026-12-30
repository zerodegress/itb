---
name: itb-local-eval
description: >-
  Evaluate a local LLM on all 5 built-in ITB tactical endgame levels by
  orchestrating the host itb-daemon, Debian-based smolvm sandboxes, the pi
  agent harness, L3 host circuit breakers, dual-stream replay merging, and
  structured Markdown/JSON reporting. Use when the user specifies a local LLM
  model name and inference service URL to benchmark on itb.
---

# `itb-local-eval` — 本地小模型 ITB 战术评测 Skill

本 Skill 用于自动化评测本地部署的小模型（Ollama、llama.cpp、vLLM、LM Studio 等 OpenAI/Anthropic 兼容推理服务）在 `itb` 全部 5 个内置残局关卡上的战术规划、工具使用与指令遵循能力：

1. `01_water_kill`（水格推杀）
2. `02_friendly_fire`（敌军误伤）
3. `03_artillery_split`（火炮分推多救）
4. `04_body_block`（机甲挡弹）
5. `05_chain_combo`（双机甲连锁击杀）

## 目录结构

```text
skills/itb-local-eval/
├── SKILL.md                          # 核心 Skill 说明、触发条件、执行步骤与排错指南
├── templates/
│   └── player_system_prompt.md       # 喂给被测小模型（pi）的极简标准化 System Prompt
└── scripts/
    ├── run_eval.py                   # 宿主机主调度脚本（环境检查、建局、启停 smolvm、L3 熔断）
    └── merge_replay.py               # 双流日志合并脚本（engine_events.jsonl + pi_session.jsonl -> replay.jsonl）
```

## 架构与三层熔断机制

```text
Host (Linux + KVM)
├── itb-daemon (127.0.0.1:<port>) ──▶ engine_events.jsonl + /score
├── Local LLM Server (e.g. :11434/v1)
└── run_eval.py (L3 Watchdog + Report)
      └── smolvm machine run (Debian: node:22-bookworm-slim, ephemeral per level)
            ├── /opt/itb/itb (ro, 仅挂载薄 CLI)
            ├── /eval/config/{models.json,system_prompt.md} (ro)
            ├── /eval/sessions/*.jsonl (rw, 实时落盘 pi 会话树日志)
            └── pi --provider local-eval --model <MODEL> --tools bash -p "..."
```

- **L1（引擎/daemon 层）**：单回合最多 5 次成功 `sim`（第 6 次立即 `CIRCUIT_BROKEN`）；连续 5 次非法操作触发 `CIRCUIT_BROKEN`；`turn > max_turns` 触发 `CIRCUIT_BROKEN`。
- **L2（沙盒/Harness 层）**：每关使用独立临时 Debian `smolvm` 微虚拟机（默认 `--cpus 2 --mem 1024 --storage 4 --timeout 180s --no-workspace`）；`pi` 仅开启 `--tools bash`；仅只读挂载单文件 `itb` 二进制，不暴露宿主机仓库、`itb-daemon` 或事件日志；`ITB_TOKEN` 与 `LLM_API_KEY` 通过 `--secret-env` 注入。
- **L3（宿主机调度层 `run_eval.py`）**：
  - `level_timeout`（默认 180s）：单关硬墙钟超时强杀进程组。
  - `idle_timeout`（默认 90s）：`event_seq` 与沙盒日志均无进展时判定卡死并熔断。
  - `post_terminal_grace`（默认 20s）：棋局已进入 `WIN`/`LOSE`/`CIRCUIT_BROKEN` 后若模型仍不退出 `pi`，宽限期满后自动终止沙盒并保留已达成的成绩与日志。
  - `output_limit`（默认 4 MiB）：防止模型失控刷屏撑爆磁盘。
  - `total_timeout`（默认 900s）：整套 5 关总时长上限。

---

## 触发条件

当用户提出类似以下请求时激活本 Skill：
- “用 `itb` 评测本地模型 `<model_name>`，接口地址 `<llm_base_url>`”
- “跑一遍 `itb-local-eval`，模型是 `qwen2.5:7b-instruct`，Ollama 在 `http://127.0.0.1:11434/v1`”
- “把某次 `itb` 评测的 `engine_events.jsonl` 和 `pi_session.jsonl` 合并成 `replay.jsonl`”

---

## 执行步骤

### Step 1：确认必要参数

向用户确认或从输入中提取以下信息（未提供时仅询问缺失项）：
- **必填**：`--model`（推理服务识别的模型 ID，如 `qwen2.5:7b-instruct`、`Qwen/Qwen3-4B`）
- **必填**：`--llm-base-url`（宿主机可访问的推理 API 基地址，如 `http://127.0.0.1:11434/v1`、`http://127.0.0.1:8080/v1`）
- **可选**：
  - `--llm-api`：协议类型，默认 `openai-completions`（支持 `openai-completions`、`openai-responses`、`anthropic-messages`、`google-generative-ai`）
  - `--api-key`：推理服务鉴权 Key（本地服务默认 `local-eval`，也可通过环境变量 `ITB_EVAL_API_KEY` 提供）
  - `--seed`：对局种子，默认 `42`
  - `--debian-image`：Debian 基础镜像，默认 `node:22-bookworm-slim`（如需自定义或离线 `.smolmachine` 包可用 `--smolmachine`）
  - `--output-dir`：产物目录，默认 `./itb-data/eval-<UTC时间戳>-<model>`（已位于 `.gitignore` 忽略目录内，不污染工作区）

### Step 2：确保宿主机 Rust 二进制已构建

检查 `target/release/itb` 与 `target/release/itb-daemon` 是否存在；若缺失或代码有更新，先在仓库根目录构建：

```sh
cargo build --release --workspace
```

### Step 3：运行前置环境检查与 Dry-Run

先执行 `--check-only` 验证 `smolvm`、`/dev/kvm`、Rust 二进制、`player_system_prompt.md` 及本地 LLM 端点连通性：

```sh
python3 skills/itb-local-eval/scripts/run_eval.py \
  --model "<MODEL_NAME>" \
  --llm-base-url "<LLM_BASE_URL>" \
  --check-only
```

如需在不启动 VM 的情况下核对生成的 `models.json`、宿主机回环地址改写（`127.0.0.1` -> `host.docker.internal`）及 `smolvm` 完整命令，可运行：

```sh
python3 skills/itb-local-eval/scripts/run_eval.py \
  --model "<MODEL_NAME>" \
  --llm-base-url "<LLM_BASE_URL>" \
  --dry-run
```

### Step 4：执行全部 5 关批量评测

```sh
python3 skills/itb-local-eval/scripts/run_eval.py \
  --model "<MODEL_NAME>" \
  --llm-base-url "<LLM_BASE_URL>" \
  --seed 42
```

常用进阶参数：
- **指定自定义协议 / 鉴权**：`--llm-api openai-responses --api-key "$MY_KEY"`
- **仅重跑指定关卡**：`--levels 03_artillery_split,05_chain_combo`
- **使用预打包的离线 Debian+pi 镜像（免联网安装 `pi`）**：
  ```sh
  smolvm pack create --image node:22-bookworm-slim \
    --init "npm install -g --no-audit --no-fund @mariozechner/pi-coding-agent" \
    -o ./itb-data/debian-pi
  python3 skills/itb-local-eval/scripts/run_eval.py \
    --model "<MODEL_NAME>" \
    --llm-base-url "<LLM_BASE_URL>" \
    --smolmachine ./itb-data/debian-pi.smolmachine \
    --network-mode localhost-only
  ```
- **调整 L3 熔断阈值**（针对推理较慢的本地小模型）：
  `--level-timeout 300 --idle-timeout 120 --post-terminal-grace 25 --total-timeout 1500`

### Step 5：校验产出并向用户汇报

运行结束后，产物目录 `<output_dir>/` 包含：

```text
<output_dir>/
├── report.md                      # 人类可读的汇总评测报告（含总分、胜率、单关明细与诊断）
├── summary.json                   # 机器可读全量评测汇总
├── daemon-data/                   # 托管 itb-daemon 原始会话日志
├── daemon-logs/                   # itb-daemon stdout/stderr
└── <level_id>/                    # 每个关卡独立目录（01_water_kill .. 05_chain_combo）
    ├── score.json                 # GET /api/v1/sessions/{id}/score 权威评分
    ├── engine_events.jsonl        # itb-daemon 权威状态流
    ├── pi_session.jsonl           # pi 思维链与工具调用流
    ├── replay.jsonl               # merge_replay.py 合并后的双流回放
    ├── pi_stdout.log / pi_stderr.log
    └── level_result.json
```

向用户汇报时，直接展示 `report.md` 中的核心指标表（胜率、总分、各关状态/标签/`sim` 与 `illegal` 次数、L1/L3 熔断原因）以及 `<output_dir>/report.md` 与 `<level_id>/replay.jsonl` 的路径。

### 独立运行双流日志合并脚本

如需对单次会话重新合并或排查回放，可直接调用 [`merge_replay.py`](./scripts/merge_replay.py)：

```sh
python3 skills/itb-local-eval/scripts/merge_replay.py \
  --engine-events <output_dir>/01_water_kill/engine_events.jsonl \
  --pi-session <output_dir>/01_water_kill/pi_session.jsonl \
  --score <output_dir>/01_water_kill/score.json \
  --output <output_dir>/01_water_kill/replay.jsonl \
  --print-summary
```

合并规则说明：
- 以 `itb-daemon` 响应末尾的 `[event_seq=N]` 锚点为主键，将每条 `engine_event` 精确插在触发它的 `toolCall` 与对应的 `toolResult` 之间（包含同一请求产生的 `error` + `circuit_break` 双事件）。
- 利用已匹配锚点对估算宿主机与 Guest VM 的时钟偏移中位数（`clock_offset_ms`），消除微虚拟机时钟漂移导致的乱序。
- 即使 `pi_session.jsonl` 缺失或因 L3 强杀未落盘完整，`merge_replay.py` 仍会保底输出完整的 `engine_events` 并在 `replay_summary` 中标记未匹配事件。

---

## 排错指南

### 1. `/dev/kvm` 不可访问或权限不足
- **现象**：`--check-only` 报错 `/dev/kvm is not readable/writable`。
- **处理**：检查 `ls -l /dev/kvm`，将当前用户加入 `kvm` 组并重新登录：
  ```sh
  sudo usermod -aG kvm "$USER"
  ```

### 2. 沙盒内无法访问宿主机 `itb-daemon` 或本地 LLM
- **现象**：`pi_stderr.log` 中出现 `Connection refused`、`ECONNREFUSED` 或 `itb` 报网络错误。
- **排查**：
  1. `run_eval.py` 会自动把 `127.0.0.1` / `localhost` 改写为 `host.docker.internal` 供 Guest 访问；确认 `smolvm` 版本支持 `--allow-host-loopback` / `--outbound-localhost-only`（推荐 `smolvm >= 1.40`）。
  2. 若宿主机防火墙（ufw/nftables）拦截了虚拟网卡到宿主机回环的转发，或你的 LLM 服务监听在特定局域网 IP，确认 `--llm-base-url` 填写该可达 IP 并使用 `--network-mode net`。
  3. 检查 `daemon-logs/itb_daemon.stderr.log` 确认宿主机 `itb-daemon` 正常监听。

### 3. `itb` 在 Debian 沙盒内报 `GLIBC_2.xx not found`
- **现象**：宿主机是滚动发行版（如 Arch Linux）编译的动态链接 `itb`，若依赖了高于 Debian 容器内版本的 glibc 符号会启动失败。
- **排查与处理**：
  1. 检查符号需求：`objdump -T target/release/itb | grep -oE 'GLIBC_[0-9.]+' | sort -Vu | tail`（`node:22-bookworm-slim` 提供 glibc 2.36，`node:22-trixie-slim` 提供 glibc 2.41）。
  2. 若超过容器 glibc 版本，切换 `--debian-image node:22-trixie-slim`，或编译静态 musl 版本：
     ```sh
     rustup target add x86_64-unknown-linux-musl
     cargo build --release -p itb-cli --target x86_64-unknown-linux-musl
     python3 skills/itb-local-eval/scripts/run_eval.py \
       --itb-bin target/x86_64-unknown-linux-musl/release/itb \
       --model "<MODEL_NAME>" --llm-base-url "<LLM_BASE_URL>"
     ```

### 4. 首次运行安装 `pi` 较慢或处于离线环境
- **现象**：`smolvm` 首次执行 `--init "npm install -g @mariozechner/pi-coding-agent"` 耗时较长或无法访问 npm registry。
- **处理**：
  1. `smolvm` 默认会缓存 `image + init` 层，第 2 关及后续运行自动复用缓存。
  2. 若需完全离线且启用 `--network-mode localhost-only`，预先用 `smolvm pack create` 打包 `.smolmachine`（见 Step 4 示例），之后通过 `--smolmachine` 加载。
  3. 若公司/本地需要代理拉取镜像或 npm 包，可在宿主机配置好镜像或使用 `--pi-install-cmd` 指定自定义 registry。

### 5. 本地模型不支持 Tool Calling 或协议不匹配
- **现象**：`pi` 报错 `400/404/422`、输出原始 JSON 而不调用 `bash`、或 `engine_events.jsonl` 为空。
- **排查**：
  1. 查看 `<output_dir>/<level_id>/pi_stderr.log` 与 `pi_session.jsonl`。
  2. 确认推理服务开启了 OpenAI Tool Calling 支持（如 llama.cpp 的 `--jinja`，vLLM 的 `--enable-auto-tool-choice --tool-call-parser ...`，Ollama 使用支持 tools 的模型标签）。
  3. 确认 `--llm-api` 与服务端匹配（大多数本地服务为 `openai-completions`）。

### 6. L1 与 L3 熔断如何区分与分析
- **L1 熔断**（`score.json` 中 `status == "CIRCUIT_BROKEN"`）：打开 `replay.jsonl` 搜索 `engine_circuit_break`，查看 `payload.reason`（`sim_limit` / `consecutive_errors` / `max_turns_exceeded`），即可定位模型是在过度 `sim` 还是连续输错坐标。
- **L3 熔断**（`level_result.json` 中 `l3_triggered == true`）：
  - `post_terminal_hang`：棋局已结束但模型未按约束停止，仍保留有效 `score.json`，可适当调小 `--post-terminal-grace`。
  - `idle_timeout` / `level_timeout`：模型生成过慢或陷入长思维链循环，先查 `pi_stderr.log` 与本地推理服务吞吐，再按需放宽 `--idle-timeout` / `--level-timeout`。
