---
name: itb-local-eval
description: >-
  Evaluate a local LLM on all 10 built-in ITB tactical levels by
  orchestrating the host itb-daemon, Debian-based smolvm sandboxes, the pi
  agent harness, L3 host circuit breakers, dual-stream replay merging,
  self-contained HTML replay rendering, and structured Markdown/JSON reporting.
  Use when the user specifies a local LLM model name and inference service URL
  to benchmark on itb.
---

# `itb-local-eval` — Local Small LLM Tactical Evaluation Skill

This skill automates benchmarking locally hosted LLMs (Ollama, llama.cpp, vLLM, LM Studio, or any OpenAI/Anthropic-compatible inference server) across all 10 built-in `itb` tactical puzzles to measure tactical planning, tool calling, and instruction following:

1. `01_water_kill` (push enemy into water)
2. `02_friendly_fire` (redirect enemy attack onto another enemy)
3. `03_artillery_split` (multi-save via Artillery shockwave)
4. `04_body_block` (shield a building with a mech)
5. `05_chain_combo` (two-mech displacement + kill chain)
6. `06_spawn_block` (spawn-block a burrow with a mech)
7. `07_web_and_smoke` (Webber, SmokePulse, smoke control and web clearing)
8. `08_fire_acid_chain` (Forest ignition, Acid, destructible blocker opening a Laser line, Armor, Grapple/Laser)
9. `09_three_mech_defense` (Punch+Cannon+Artillery deployment with Flying enemies, ArtilleryBug, Airstrike and TidalWave)
10. `10_swarm_siege` (6-turn swarming siege: AI-driven MeleeBug/Spitter/Webber/ArtilleryBug horde, turn 2-6 reinforcements, SpawnBlock, BodyBlock, MultiSave, Airstrike and TidalWave)

## Directory Structure

```text
skills/itb-local-eval/
├── SKILL.md                          # Skill instructions, triggers, workflow, and troubleshooting
├── templates/                        # Model prompt and player assets inlined by render_replay.py
│   ├── player_system_prompt.md       # Minimal standardized system prompt for the evaluated model (pi)
│   ├── replay_player.html            # Self-contained 3D player shell with placeholders
│   ├── replay_player.css             # Player styles
│   ├── replay_player.js              # Player behavior, voxel animation, and canvas recording
│   ├── demo_replays.json             # Built-in demo payloads for five showcase levels
│   └── vendor/three.min.js           # Offline three.js r128 runtime (MIT)
├── assets/                           # Voxel model exports shared by the replay player
│   ├── json/all_assets.json          # Inlined by render_replay.py
│   ├── json/*.json                   # Per-model voxel exports
│   ├── vox/*.vox                     # MagicaVoxel sources
│   └── glb/*.glb                     # glTF binary exports
├── scripts/
│   ├── run_eval.py                   # Host orchestrator (preflight, sessions, smolvm, L3 circuit breaker)
│   ├── merge_replay.py               # Dual-stream log merger (engine_events.jsonl + pi_session.jsonl -> replay.jsonl)
│   └── render_replay.py              # replay.jsonl -> self-contained HTML replay player
└── tests/
    ├── fixtures/*_replay.jsonl        # Sanitized merged replay fixtures for all 5 levels
    └── test_render_replay.py         # Payload, multiturn format/state, offline assets, HTML safety, and CLI tests for the player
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
  - `total_timeout` (default `900s`): Hard wall-clock budget for the entire 10-level suite.

---

## Activation Triggers

Activate this skill when the user asks to:
- Benchmark or evaluate a local LLM `<model_name>` at `<llm_base_url>` on `itb`.
- Run `itb-local-eval` against a local inference server (e.g., Ollama at `http://127.0.0.1:11434/v1` or llama.cpp at `http://127.0.0.1:8080/v1`).
- Merge an `itb` session's `engine_events.jsonl` and `pi_session.jsonl` into a unified `replay.jsonl`.
- Render a merged `replay.jsonl` as a self-contained 3D HTML replay player for review.
- Save a replay as a 3D recording without the player UI.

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

Run host commands from the repository root with mise-managed tools (`mise install` once; `mise.toml` pins Rust `stable` and Python `3.12`). Verify that `target/release/itb` and `target/release/itb-daemon` exist; build them if missing or outdated:

```sh
mise exec -- cargo build --release --workspace
```

### Step 3: Run Preflight Check & Dry-Run

Run `--check-only` to verify `smolvm`, `/dev/kvm`, Rust binaries, `player_system_prompt.md`, and local LLM reachability:

```sh
mise exec -- python skills/itb-local-eval/scripts/run_eval.py \
  --model "<MODEL_NAME>" \
  --llm-base-url "<LLM_BASE_URL>" \
  --check-only
```

Optionally run `--dry-run` to inspect the generated `models.json`, guest loopback rewrite (`127.0.0.1` -> `host.docker.internal`), and exact `smolvm` invocation without launching a VM:

```sh
mise exec -- python skills/itb-local-eval/scripts/run_eval.py \
  --model "<MODEL_NAME>" \
  --llm-base-url "<LLM_BASE_URL>" \
  --dry-run
```

### Step 4: Execute the 9-Level Evaluation Suite

```sh
mise exec -- python skills/itb-local-eval/scripts/run_eval.py \
  --model "<MODEL_NAME>" \
  --llm-base-url "<LLM_BASE_URL>" \
  --seed 42
```

Common options:
- **Custom protocol / API key**: `--llm-api openai-responses --api-key "$MY_KEY"`
- **Run a subset of levels**: `--levels 05_chain_combo,09_three_mech_defense`
- **Offline / pre-packed Debian + `pi` image (no internet needed during eval)**:
  ```sh
  smolvm pack create --image node:22-bookworm-slim \
    --init "npm install -g --no-audit --no-fund @mariozechner/pi-coding-agent" \
    -o ./itb-data/debian-pi
  mise exec -- python skills/itb-local-eval/scripts/run_eval.py \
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
└── <level_id>/                    # Per-level directory (01_water_kill .. 10_swarm_siege)
    ├── score.json                 # Authoritative score from GET /api/v1/sessions/{id}/score
    ├── engine_events.jsonl        # Authoritative engine event stream from itb-daemon
    ├── pi_session.jsonl           # Model reasoning and tool-call session log from pi
    ├── replay.jsonl               # Merged dual-stream replay produced by merge_replay.py
    ├── replay.html                # Self-contained HTML replay player generated from replay.jsonl
    ├── pi_stdout.log / pi_stderr.log
    └── level_result.json
```

Present the key metrics table from `report.md` to the user (win rate, total/average score, per-level status, tactical tags, `sim`/`illegal` counts, and any L1/L3 circuit breaks), along with paths to `<output_dir>/report.md`, `<level_id>/replay.html`, and `<level_id>/replay.jsonl`.

### Standalone Dual-Stream Replay Merging

To re-merge or inspect an individual session manually, run [`merge_replay.py`](./scripts/merge_replay.py):

```sh
mise exec -- python skills/itb-local-eval/scripts/merge_replay.py \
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

### Replay HTML Player

`run_eval.py` renders `replay.html` in each level directory immediately after `replay.jsonl`. If rendering fails, evaluation continues and `level_result.json` records `replay_html_error`; the dashboard is auxiliary and never blocks scoring.

To render existing replay data manually:

```sh
mise exec -- python skills/itb-local-eval/scripts/render_replay.py \
  --replay <output_dir>/01_water_kill/replay.jsonl \
  --output <output_dir>/01_water_kill/replay.html \
  --title "01_water_kill · <MODEL_NAME>" \
  --print-summary
```

- The output is one self-contained file: CSS, JS, replay JSON, five built-in demo payloads, 28 voxel models, and three.js are inlined; no network requests. Open it directly in a browser.
- Renders the 6×6 voxel board with dedicated voxel tiles for Forest, Cracked, CrackedMountain, and Chasm; voxel VFX overlays for tile statuses (Smoke/Fire/Acid), unit statuses (Shield/Webbed), building durability, deploy zone, burrows, Airstrike/TidalWave hazards, and artillery push; plus animated movement/punch/artillery/cannon/laser attacks, repair, undo, enemy attacks, knockback, water kills, shattering units, intent danger paths, HP/status/trait badges, and Tactical Tags including `SPAWN_BLOCK`.
- The level selector offers the current replay plus demo replays for `01_water_kill`, `02_friendly_fire`, `03_artillery_split`, `04_body_block`, and `05_chain_combo`. The import control accepts merged `replay.jsonl`, replay JSON, or a JSON array of replay records.
- Single-screen and four-camera views; timeline, per-frame details (engine diff, thinking, tool calls), and per-board unit roster; clickable playback controls, speed `0.5x`–`4x`, draggable orbit camera, scroll zoom, camera presets, and keyboard controls (`Space`, `Left`/`Right`, `Home`/`End`, `Q`/`E`/`R`, `Esc`).
- The toolbar button "● 导出录像" replays the current scenario at 1x while recording only the 3D canvas; the toolbar, HUD, panels, and overlays are hidden and never captured. When playback finishes the video downloads automatically (WebM/VP9 preferred, with WebM/MP4 fallbacks).
- When no engine snapshot exists yet, the initial board is recovered from an `itb status` tool result (standard compact text including PHASE/DEPLOY ZONE/BUILDINGS_HP/TILE STATUS/ACTIVE BURROWS/HAZARD PREVIEW, or `--json`) and shared by earlier frames; if no board source exists at all, those frames show an explicit placeholder.
- Supports `deploy`, `undo`, and `repair` events and displays new diff fields (terrain, unit status, tile status, and spawned-unit changes) in frame details.
- `sim` frames leave the committed board unchanged and label the prediction; errors keep the latest committed board.
- Uses only standard-library Python to build the payload and render the HTML. Run the tests with `mise exec -- python -m unittest discover -s skills/itb-local-eval/tests -p 'test_*.py'`.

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
     mise exec -- rustup target add x86_64-unknown-linux-musl
     mise exec -- cargo build --release -p itb-cli --target x86_64-unknown-linux-musl
     mise exec -- python skills/itb-local-eval/scripts/run_eval.py \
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
- **L1 (`score.json` has `status == "CIRCUIT_BROKEN"`)**: Inspect `engine_circuit_break` in `replay.jsonl` or step through `replay.html`, and check `payload.reason` (`sim_limit`, `consecutive_errors`, or `max_turns_exceeded`) to see whether the model over-simulated or repeatedly sent invalid moves.
- **L3 (`level_result.json` has `l3_triggered == true`)**:
  - `post_terminal_hang`: The game finished (`WIN`/`LOSE`/`CIRCUIT_BROKEN`) and `score.json` is valid, but the model kept running instead of exiting `pi`.
  - `idle_timeout` / `level_timeout`: The model stalled or generated too slowly; inspect `pi_stderr.log` and server throughput, then increase `--idle-timeout` / `--level-timeout` if needed.
