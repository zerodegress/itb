---
name: itb-local-eval
description: >-
  Evaluate a local LLM on all 5 built-in ITB tactical endgame levels by
  orchestrating the host itb-daemon, Debian-based smolvm sandboxes, the pi
  agent harness, L3 host circuit breakers, dual-stream replay merging, and
  structured Markdown/JSON reporting. Use when the user specifies a local LLM
  model name and inference service URL to benchmark on itb.
---

# `itb-local-eval` — Local Small LLM Tactical Evaluation Skill

This skill automates benchmarking locally hosted LLMs (Ollama, llama.cpp, vLLM, LM Studio, or any OpenAI/Anthropic-compatible inference server) across all 5 built-in `itb` tactical endgame puzzles to measure tactical planning, tool calling, and instruction following:

1. `01_water_kill` (push enemy into water)
2. `02_friendly_fire` (redirect enemy attack onto another enemy)
3. `03_artillery_split` (multi-save via Artillery shockwave)
4. `04_body_block` (shield a building with a mech)
5. `05_chain_combo` (two-mech displacement + kill chain)

## Directory Structure

```text
skills/itb-local-eval/
├── SKILL.md                          # Skill instructions, triggers, workflow, and troubleshooting
├── templates/
│   └── player_system_prompt.md       # Minimal standardized system prompt for the evaluated model (pi)
└── scripts/
    ├── run_eval.py                   # Host orchestrator (preflight, sessions, smolvm, L3 circuit breaker)
    └── merge_replay.py               # Dual-stream log merger (engine_events.jsonl + pi_session.jsonl -> replay.jsonl)
```

## Architecture & Three-Layer Circuit Breakers

```text
Host (Linux + KVM)
├── itb-daemon (127.0.0.1:<port>) ──▶ engine_events.jsonl + /score
├── Local LLM Server (e.g. :11434/v1)
└── run_eval.py (L3 Watchdog + Report)
      └── smolvm machine run (Debian: node:22-bookworm-slim, ephemeral per level)
            ├── /opt/itb/itb (ro, thin CLI binary only)
            ├── /eval/config/{models.json,system_prompt.md} (ro)
            ├── /eval/sessions/*.jsonl (rw, live pi session tree log)
            └── pi --provider local-eval --model <MODEL> --tools bash -p "..."
```

- **L1 (Engine / `itb-daemon` layer)**: At most 5 successful `sim` calls per turn (the 6th triggers `CIRCUIT_BROKEN`); 5 consecutive illegal calls trigger `CIRCUIT_BROKEN`; `turn > max_turns` triggers `CIRCUIT_BROKEN`.
- **L2 (Sandbox / Harness layer)**: Each level runs inside a fresh ephemeral Debian `smolvm` microVM (defaults: `--cpus 2 --mem 1024 --storage 4 --timeout 180s --no-workspace`); `pi` is restricted to `--tools bash`; only the standalone `itb` CLI binary is mounted read-only (no host repo, `itb-daemon`, or event logs exposed); `ITB_TOKEN` and `LLM_API_KEY` are injected via `--secret-env`.
- **L3 (Host Orchestrator layer — `run_eval.py`)**:
  - `level_timeout` (default `180s`): Hard per-level wall-clock limit that terminates the sandbox process group.
  - `idle_timeout` (default `90s`): Triggers when neither `event_seq` nor sandbox logs advance.
  - `post_terminal_grace` (default `20s`): Once the game reaches `WIN`, `LOSE`, or `CIRCUIT_BROKEN`, cleanly terminates the sandbox if the model fails to exit `pi`, preserving the final score and logs.
  - `output_limit` (default `4 MiB`): Caps runaway stdout/stderr flooding.
  - `total_timeout` (default `900s`): Hard wall-clock budget for the entire 5-level suite.

---

## Activation Triggers

Activate this skill when the user asks to:
- Benchmark or evaluate a local LLM `<model_name>` at `<llm_base_url>` on `itb`.
- Run `itb-local-eval` against a local inference server (e.g., Ollama at `http://127.0.0.1:11434/v1` or llama.cpp at `http://127.0.0.1:8080/v1`).
- Merge an `itb` session's `engine_events.jsonl` and `pi_session.jsonl` into a unified `replay.jsonl`.

---

## Execution Steps

### Step 1: Collect Required Parameters

Extract from the user's request (and ask only for missing required values):
- **Required**: `--model` — Model ID recognized by the inference server (e.g., `qwen2.5:7b-instruct`, `Qwen/Qwen3-4B`).
- **Required**: `--llm-base-url` — Host-reachable inference API base URL (e.g., `http://127.0.0.1:11434/v1`, `http://127.0.0.1:8080/v1`).
- **Optional**:
  - `--llm-api`: Provider API protocol, default `openai-completions` (supports `openai-completions`, `openai-responses`, `anthropic-messages`, `google-generative-ai`).
  - `--api-key`: API key for the inference endpoint (defaults to `ITB_EVAL_API_KEY` env var or `"local-eval"`).
  - `--seed`: Session seed, default `42`.
  - `--debian-image`: Base Debian image, default `node:22-bookworm-slim` (or `--smolmachine` for a pre-packed artifact).
  - `--output-dir`: Output directory, default `./itb-data/eval-<UTC-timestamp>-<model>` (already gitignored under `/itb-data/`).

### Step 2: Ensure Host Rust Binaries Are Built

Verify that `target/release/itb` and `target/release/itb-daemon` exist; build them from the repository root if missing or outdated:

```sh
cargo build --release --workspace
```

### Step 3: Run Preflight Check & Dry-Run

Run `--check-only` to verify `smolvm`, `/dev/kvm`, Rust binaries, `player_system_prompt.md`, and local LLM reachability:

```sh
python3 skills/itb-local-eval/scripts/run_eval.py \
  --model "<MODEL_NAME>" \
  --llm-base-url "<LLM_BASE_URL>" \
  --check-only
```

Optionally run `--dry-run` to inspect the generated `models.json`, guest loopback rewrite (`127.0.0.1` -> `host.docker.internal`), and exact `smolvm` invocation without launching a VM:

```sh
python3 skills/itb-local-eval/scripts/run_eval.py \
  --model "<MODEL_NAME>" \
  --llm-base-url "<LLM_BASE_URL>" \
  --dry-run
```

### Step 4: Execute the 5-Level Evaluation Suite

```sh
python3 skills/itb-local-eval/scripts/run_eval.py \
  --model "<MODEL_NAME>" \
  --llm-base-url "<LLM_BASE_URL>" \
  --seed 42
```

Common options:
- **Custom protocol / API key**: `--llm-api openai-responses --api-key "$MY_KEY"`
- **Run a subset of levels**: `--levels 03_artillery_split,05_chain_combo`
- **Offline / pre-packed Debian + `pi` image (no internet needed during eval)**:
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
- **Relax L3 timeouts for slower local models**:
  `--level-timeout 300 --idle-timeout 120 --post-terminal-grace 25 --total-timeout 1500`

### Step 5: Verify Artifacts & Report Results

After completion, `<output_dir>/` contains:

```text
<output_dir>/
├── report.md                      # Human-readable Markdown benchmark report
├── summary.json                   # Machine-readable aggregate and per-level summary
├── daemon-data/                   # Managed itb-daemon raw session logs
├── daemon-logs/                   # itb-daemon stdout/stderr
└── <level_id>/                    # Per-level directory (01_water_kill .. 05_chain_combo)
    ├── score.json                 # Authoritative score from GET /api/v1/sessions/{id}/score
    ├── engine_events.jsonl        # Authoritative engine event stream from itb-daemon
    ├── pi_session.jsonl           # Model reasoning and tool-call session log from pi
    ├── replay.jsonl               # Merged dual-stream replay produced by merge_replay.py
    ├── pi_stdout.log / pi_stderr.log
    └── level_result.json
```

Present the key metrics table from `report.md` to the user (win rate, total/average score, per-level status, tactical tags, `sim`/`illegal` counts, and any L1/L3 circuit breaks), along with paths to `<output_dir>/report.md` and `<level_id>/replay.jsonl`.

### Standalone Dual-Stream Replay Merging

To re-merge or inspect an individual session manually, run [`merge_replay.py`](./scripts/merge_replay.py):

```sh
python3 skills/itb-local-eval/scripts/merge_replay.py \
  --engine-events <output_dir>/01_water_kill/engine_events.jsonl \
  --pi-session <output_dir>/01_water_kill/pi_session.jsonl \
  --score <output_dir>/01_water_kill/score.json \
  --output <output_dir>/01_water_kill/replay.jsonl \
  --print-summary
```

How alignment works:
- Uses `[event_seq=N]` anchors from `itb-daemon` responses captured inside `pi` `toolResult` blocks to insert each `engine_event` causally between its originating `toolCall` and `toolResult` (including paired `error` + `circuit_break` events emitted by a single HTTP request).
- Estimates the median host-vs-guest clock offset (`clock_offset_ms`) across matched anchors so VM clock drift does not corrupt ordering.
- Falls back gracefully if `pi_session.jsonl` is missing or truncated (e.g. after an L3 kill), still emitting the full authoritative engine stream and recording unmatched events in `replay_summary`.

---

## Troubleshooting Guide

### 1. `/dev/kvm` Permission Denied
- **Symptom**: `--check-only` reports `/dev/kvm is not readable/writable`.
- **Fix**: Inspect `ls -l /dev/kvm`, add the current user to the `kvm` group, and re-login:
  ```sh
  sudo usermod -aG kvm "$USER"
  ```

### 2. Guest Cannot Reach Host `itb-daemon` or Local LLM
- **Symptom**: `pi_stderr.log` shows `Connection refused` / `ECONNREFUSED` or `itb` fails to connect.
- **Checks**:
  1. `run_eval.py` automatically rewrites `127.0.0.1` / `localhost` to `host.docker.internal` for the guest; ensure `smolvm` supports `--allow-host-loopback` / `--outbound-localhost-only` (`smolvm >= 1.40` recommended).
  2. If a host firewall (`ufw`/`nftables`) blocks VM-to-host loopback traffic, or your LLM server listens on a LAN interface, pass that reachable IP in `--llm-base-url` with `--network-mode net`.
  3. Check `daemon-logs/itb_daemon.stderr.log` to confirm `itb-daemon` is listening cleanly.

### 3. `itb` Fails Inside Debian Sandbox With `GLIBC_2.xx not found`
- **Symptom**: A dynamically linked `itb` built on a rolling-release host (e.g., Arch Linux) requires a newer glibc symbol than the Debian container provides.
- **Checks & Fix**:
  1. Inspect required symbols: `objdump -T target/release/itb | grep -oE 'GLIBC_[0-9.]+' | sort -Vu | tail` (`node:22-bookworm-slim` provides glibc 2.36; `node:22-trixie-slim` provides glibc 2.41).
  2. Switch to `--debian-image node:22-trixie-slim`, or build a static musl `itb` binary:
     ```sh
     rustup target add x86_64-unknown-linux-musl
     cargo build --release -p itb-cli --target x86_64-unknown-linux-musl
     python3 skills/itb-local-eval/scripts/run_eval.py \
       --itb-bin target/x86_64-unknown-linux-musl/release/itb \
       --model "<MODEL_NAME>" --llm-base-url "<LLM_BASE_URL>"
     ```

### 4. Slow First-Run `pi` Installation or Air-Gapped Host
- **Symptom**: First boot spends time running `--init "npm install -g @mariozechner/pi-coding-agent"` or cannot reach the npm registry.
- **Fix**:
  1. `smolvm` caches the `image + init` layer automatically so level 2+ and future runs reuse it.
  2. For fully air-gapped runs with `--network-mode localhost-only`, pre-pack a `.smolmachine` artifact with `smolvm pack create` (see Step 4) and pass `--smolmachine`.
  3. Override the install command with `--pi-install-cmd` if using a mirror registry.

### 5. Local Model Does Not Support Tool Calling or Protocol Mismatch
- **Symptom**: `pi` exits with HTTP `400`/`404`/`422`, prints raw JSON instead of invoking `bash`, or `engine_events.jsonl` stays empty.
- **Checks**:
  1. Inspect `<output_dir>/<level_id>/pi_stderr.log` and `pi_session.jsonl`.
  2. Ensure tool calling is enabled on the inference server (e.g., `--jinja` in `llama-server`, `--enable-auto-tool-choice --tool-call-parser ...` in vLLM, or a tool-capable model tag in Ollama).
  3. Match `--llm-api` to the server protocol (`openai-completions` for most local servers).

### 6. Distinguishing L1 vs. L3 Circuit Breaks
- **L1 (`score.json` has `status == "CIRCUIT_BROKEN"`)**: Inspect `engine_circuit_break` in `replay.jsonl` and check `payload.reason` (`sim_limit`, `consecutive_errors`, or `max_turns_exceeded`) to see whether the model over-simulated or repeatedly sent invalid moves.
- **L3 (`level_result.json` has `l3_triggered == true`)**:
  - `post_terminal_hang`: The game finished (`WIN`/`LOSE`/`CIRCUIT_BROKEN`) and `score.json` is valid, but the model kept running instead of exiting `pi`.
  - `idle_timeout` / `level_timeout`: The model stalled or generated too slowly; inspect `pi_stderr.log` and server throughput, then increase `--idle-timeout` / `--level-timeout` if needed.
