#!/usr/bin/env python3
"""Host-side orchestrator for evaluating a local LLM on all 10 built-in ITB levels.

Coordinates:
  1. Preflight checks (smolvm, KVM, itb binaries, local LLM endpoint)
  2. Host itb-daemon lifecycle and per-level session creation
  3. Isolated Debian-based smolvm sandboxes running the `pi` harness
  4. L3 host-side circuit breakers (wall-clock, idle stall, post-terminal hang, output cap)
  5. Dual-stream replay merging (`merge_replay.py`), HTML replay rendering (`render_replay.py`), and JSON/Markdown report generation
"""

from __future__ import annotations

import argparse
import datetime as dt
import json
import os
import re
import shutil
import signal
import socket
import subprocess
import sys
import threading
import time
import urllib.error
import urllib.parse
import urllib.request
from pathlib import Path
from typing import Any

def _detect_repo_root(start: Path) -> Path:
    for parent in (start, *start.parents):
        if (parent / "Cargo.toml").is_file() and (parent / "crates").is_dir():
            return parent
    return start.parent.parent


SCRIPT_DIR = Path(__file__).resolve().parent
SKILL_DIR = SCRIPT_DIR.parent
DEFAULT_REPO_ROOT = _detect_repo_root(SKILL_DIR)
DEFAULT_SYSTEM_PROMPT = SKILL_DIR / "templates" / "player_system_prompt.md"

BUILTIN_LEVELS: tuple[str, ...] = (
    "01_water_kill",
    "02_friendly_fire",
    "03_artillery_split",
    "04_body_block",
    "05_chain_combo",
    "06_spawn_block",
    "07_web_and_smoke",
    "08_fire_acid_chain",
    "09_three_mech_defense",
    "10_swarm_siege",
)

TERMINAL_STATUSES = {"WIN", "LOSE", "CIRCUIT_BROKEN"}
LOOPBACK_HOSTS = {"127.0.0.1", "localhost", "::1", "0.0.0.0"}

DEFAULT_DEBIAN_IMAGE = "node:22-bookworm-slim"
DEFAULT_PI_INSTALL_INIT = (
    "command -v pi >/dev/null 2>&1 || "
    "npm install -g --no-audit --no-fund @mariozechner/pi-coding-agent"
)
DEFAULT_USER_PROMPT = (
    "Start this ITB tactical puzzle now. First run `itb status`, then analyze "
    "enemy intents and execute your actions until STATUS is WIN, LOSE, or CIRCUIT_BROKEN."
)

# Import sibling merge_replay module directly for in-process merging.
sys.path.insert(0, str(SCRIPT_DIR))
import merge_replay  # noqa: E402
import render_replay  # noqa: E402


def utc_now_iso() -> str:
    return dt.datetime.now(dt.timezone.utc).strftime("%Y-%m-%dT%H:%M:%SZ")


def sanitize_slug(text: str) -> str:
    slug = re.sub(r"[^A-Za-z0-9._-]+", "-", text.strip()).strip("-.")
    return slug[:48] or "model"


def http_json(
    method: str,
    url: str,
    *,
    body: dict[str, Any] | None = None,
    headers: dict[str, str] | None = None,
    timeout: float = 10.0,
) -> tuple[int, dict[str, Any] | None, str]:
    """Perform a direct (no-proxy) HTTP request and decode JSON if possible."""
    req_headers = {"Accept": "application/json"}
    if headers:
        req_headers.update(headers)
    data_bytes: bytes | None = None
    if body is not None:
        data_bytes = json.dumps(body).encode("utf-8")
        req_headers["Content-Type"] = "application/json"

    req = urllib.request.Request(
        url=url,
        data=data_bytes,
        headers=req_headers,
        method=method.upper(),
    )
    opener = urllib.request.build_opener(urllib.request.ProxyHandler({}))
    try:
        with opener.open(req, timeout=timeout) as resp:
            raw = resp.read().decode("utf-8", errors="replace")
            status = resp.status
    except urllib.error.HTTPError as err:
        raw = err.read().decode("utf-8", errors="replace")
        status = err.code
    except Exception as exc:
        raise RuntimeError(f"HTTP {method} {url} failed: {exc}") from exc

    parsed: dict[str, Any] | None = None
    try:
        val = json.loads(raw)
        if isinstance(val, dict):
            parsed = val
    except json.JSONDecodeError:
        parsed = None
    return status, parsed, raw


def is_loopback_url(url: str) -> bool:
    parsed = urllib.parse.urlsplit(url)
    host = (parsed.hostname or "").lower()
    return host in LOOPBACK_HOSTS


def rewrite_url_for_guest(url: str, guest_host_alias: str) -> str:
    """Rewrite host loopback addresses so a smolvm guest reaches the host."""
    parsed = urllib.parse.urlsplit(url)
    host = (parsed.hostname or "").lower()
    if host not in LOOPBACK_HOSTS:
        return url
    userinfo = ""
    if parsed.username:
        userinfo = parsed.username
        if parsed.password is not None:
            userinfo += f":{parsed.password}"
        userinfo += "@"
    port_part = f":{parsed.port}" if parsed.port is not None else ""
    netloc = f"{userinfo}{guest_host_alias}{port_part}"
    return urllib.parse.urlunsplit(
        (parsed.scheme, netloc, parsed.path, parsed.query, parsed.fragment)
    )


def pick_free_port(host: str = "127.0.0.1") -> int:
    with socket.socket(socket.AF_INET, socket.SOCK_STREAM) as sock:
        sock.bind((host, 0))
        return int(sock.getsockname()[1])


def resolve_binary(
    explicit: Path | None,
    name: str,
    repo_root: Path,
) -> Path | None:
    if explicit is not None:
        return explicit.resolve() if explicit.exists() else None
    candidates = [
        repo_root / "target" / "release" / name,
        repo_root / "target" / "debug" / name,
    ]
    for cand in candidates:
        if cand.is_file() and os.access(cand, os.X_OK):
            return cand.resolve()
    found = shutil.which(name)
    return Path(found).resolve() if found else None


def check_llm_endpoint(
    llm_base_url: str,
    api_key: str,
    llm_api: str,
    timeout: float = 5.0,
) -> tuple[bool, str]:
    """Check whether the local LLM inference server responds."""
    base = llm_base_url.rstrip("/")
    headers: dict[str, str] = {}
    if api_key:
        if llm_api == "anthropic-messages":
            headers["x-api-key"] = api_key
        else:
            headers["Authorization"] = f"Bearer {api_key}"

    probe_urls = [f"{base}/models", base]
    last_err = ""
    for probe in probe_urls:
        try:
            status, payload, _ = http_json("GET", probe, headers=headers, timeout=timeout)
            if 200 <= status < 500:
                model_hint = ""
                if isinstance(payload, dict) and isinstance(payload.get("data"), list):
                    ids = [
                        str(m.get("id"))
                        for m in payload["data"][:5]
                        if isinstance(m, dict) and m.get("id")
                    ]
                    if ids:
                        model_hint = f" (models sample: {', '.join(ids)})"
                return True, f"reachable via {probe} [HTTP {status}]{model_hint}"
            last_err = f"{probe} returned HTTP {status}"
        except Exception as exc:
            last_err = str(exc)
    return False, last_err


def run_preflight(args: argparse.Namespace, repo_root: Path) -> dict[str, Any]:
    """Validate host dependencies and binaries before launching evaluations."""
    errors: list[str] = []
    warnings: list[str] = []
    info: dict[str, Any] = {}

    # 1. smolvm
    smolvm_bin = shutil.which(args.smolvm_bin)
    if not smolvm_bin:
        errors.append(f"smolvm binary not found: {args.smolvm_bin}")
    else:
        info["smolvm_bin"] = smolvm_bin
        try:
            ver = subprocess.run(
                [smolvm_bin, "--version"],
                capture_output=True,
                text=True,
                timeout=10,
                check=False,
            )
            info["smolvm_version"] = (ver.stdout or ver.stderr).strip()
        except Exception as exc:
            warnings.append(f"failed to query smolvm --version: {exc}")

    # 2. KVM check on Linux
    if sys.platform.startswith("linux"):
        kvm_path = Path("/dev/kvm")
        if not kvm_path.exists():
            errors.append("/dev/kvm does not exist (smolvm requires KVM on Linux)")
        elif not os.access(kvm_path, os.R_OK | os.W_OK):
            errors.append(
                "/dev/kvm is not readable/writable by current user "
                "(add user to kvm group: sudo usermod -aG kvm $USER)"
            )
        else:
            info["kvm"] = "ok (/dev/kvm rw)"

    # 3. itb CLI binary
    itb_bin = resolve_binary(args.itb_bin, "itb", repo_root)
    if not itb_bin:
        errors.append(
            "itb binary not found; build it with `cargo build --release --workspace` "
            "or pass --itb-bin"
        )
    else:
        info["itb_bin"] = str(itb_bin)

    # 4. itb-daemon binary (unless connecting to an external daemon)
    daemon_bin: Path | None = None
    if args.daemon_url:
        info["daemon_mode"] = "external"
        info["daemon_url"] = args.daemon_url.rstrip("/")
    else:
        daemon_bin = resolve_binary(args.daemon_bin, "itb-daemon", repo_root)
        if not daemon_bin:
            errors.append(
                "itb-daemon binary not found; build it with `cargo build --release --workspace` "
                "or pass --daemon-bin / --daemon-url"
            )
        else:
            info["daemon_mode"] = "managed"
            info["daemon_bin"] = str(daemon_bin)

    # 5. System prompt template
    prompt_path = args.system_prompt.resolve()
    if not prompt_path.is_file():
        errors.append(f"system prompt template not found: {prompt_path}")
    else:
        info["system_prompt"] = str(prompt_path)

    # 6. Smolmachine pack (optional)
    if args.smolmachine is not None:
        pack_path = args.smolmachine.resolve()
        if not pack_path.exists():
            errors.append(f"smolmachine artifact not found: {pack_path}")
        else:
            info["smolmachine"] = str(pack_path)

    # 7. LLM endpoint reachability
    if not args.skip_llm_check:
        ok, detail = check_llm_endpoint(
            args.llm_base_url, args.api_key, args.llm_api
        )
        info["llm_probe"] = detail
        if not ok:
            errors.append(
                f"local LLM endpoint unreachable at {args.llm_base_url}: {detail} "
                "(use --skip-llm-check to bypass)"
            )

    return {
        "ok": len(errors) == 0,
        "errors": errors,
        "warnings": warnings,
        "info": info,
        "itb_bin": itb_bin,
        "daemon_bin": daemon_bin,
        "smolvm_bin": smolvm_bin,
    }


class ManagedDaemon:
    """Lifecycle wrapper for host-side `itb-daemon`."""

    def __init__(
        self,
        daemon_bin: Path,
        host: str,
        port: int,
        data_dir: Path,
        log_dir: Path,
    ) -> None:
        self.daemon_bin = daemon_bin
        self.host = host
        self.port = port
        self.data_dir = data_dir
        self.log_dir = log_dir
        self.proc: subprocess.Popen[bytes] | None = None
        self._stdout_fh: Any = None
        self._stderr_fh: Any = None

    @property
    def base_url(self) -> str:
        return f"http://{self.host}:{self.port}"

    def start(self, startup_timeout: float = 10.0) -> None:
        self.data_dir.mkdir(parents=True, exist_ok=True)
        self.log_dir.mkdir(parents=True, exist_ok=True)
        self._stdout_fh = (self.log_dir / "itb_daemon.stdout.log").open("wb")
        self._stderr_fh = (self.log_dir / "itb_daemon.stderr.log").open("wb")
        cmd = [
            str(self.daemon_bin),
            "--bind",
            f"{self.host}:{self.port}",
            "--data-dir",
            str(self.data_dir),
        ]
        self.proc = subprocess.Popen(
            cmd,
            stdout=self._stdout_fh,
            stderr=self._stderr_fh,
            start_new_session=True,
        )
        deadline = time.monotonic() + startup_timeout
        while time.monotonic() < deadline:
            if self.proc.poll() is not None:
                err_text = (self.log_dir / "itb_daemon.stderr.log").read_text(
                    encoding="utf-8", errors="replace"
                )
                raise RuntimeError(
                    f"itb-daemon exited early (rc={self.proc.returncode}): {err_text.strip()}"
                )
            try:
                status, _, _ = http_json(
                    "GET",
                    f"{self.base_url}/api/v1/sessions/healthcheck/score",
                    timeout=1.0,
                )
                if status in (200, 404):
                    return
            except Exception:
                time.sleep(0.1)
        self.stop()
        raise RuntimeError(
            f"itb-daemon failed to become ready on {self.base_url} within {startup_timeout}s"
        )

    def stop(self) -> None:
        if self.proc is not None and self.proc.poll() is None:
            try:
                os.killpg(self.proc.pid, signal.SIGTERM)
                self.proc.wait(timeout=5.0)
            except Exception:
                try:
                    os.killpg(self.proc.pid, signal.SIGKILL)
                    self.proc.wait(timeout=2.0)
                except Exception:
                    pass
        self.proc = None
        for fh in (self._stdout_fh, self._stderr_fh):
            if fh is not None:
                try:
                    fh.close()
                except Exception:
                    pass
        self._stdout_fh = None
        self._stderr_fh = None


def create_session(
    daemon_url: str,
    level_id: str,
    model_name: str,
    seed: int,
) -> dict[str, Any]:
    status, payload, raw = http_json(
        "POST",
        f"{daemon_url.rstrip('/')}/api/v1/sessions",
        body={
            "level_id": level_id,
            "model_name": model_name,
            "seed": seed,
        },
        timeout=10.0,
    )
    if status != 200 or not payload or not payload.get("ok"):
        raise RuntimeError(
            f"failed to create session for {level_id} (HTTP {status}): {raw}"
        )
    return payload


def fetch_score(daemon_url: str, session_id: str) -> dict[str, Any]:
    status, payload, raw = http_json(
        "GET",
        f"{daemon_url.rstrip('/')}/api/v1/sessions/{session_id}/score",
        timeout=10.0,
    )
    if status != 200 or not payload:
        raise RuntimeError(
            f"failed to fetch score for {session_id} (HTTP {status}): {raw}"
        )
    return payload


def build_models_json(
    *,
    model_name: str,
    guest_llm_base_url: str,
    llm_api: str,
    api_key_env: str = "LLM_API_KEY",
    context_window: int = 32768,
    max_tokens: int = 4096,
) -> dict[str, Any]:
    """Build pi models.json registering the local LLM provider."""
    return {
        "providers": {
            "local-eval": {
                "baseUrl": guest_llm_base_url,
                "api": llm_api,
                "apiKey": api_key_env,
                "models": [
                    {
                        "id": model_name,
                        "name": model_name,
                        "reasoning": True,
                        "input": ["text"],
                        "contextWindow": context_window,
                        "maxTokens": max_tokens,
                    }
                ],
            }
        }
    }


def prepare_sandbox_bin_dir(run_dir: Path, itb_bin: Path) -> Path:
    """Create a read-only staging directory holding ONLY the `itb` CLI binary."""
    bin_dir = run_dir / ".sandbox-bin"
    bin_dir.mkdir(parents=True, exist_ok=True)
    target = bin_dir / "itb"
    shutil.copy2(itb_bin, target)
    target.chmod(0o755)
    return bin_dir


def resolve_network_flags(
    args: argparse.Namespace,
    daemon_url: str,
    needs_init_internet: bool,
) -> list[str]:
    """Determine smolvm network flags based on network mode and endpoint locality."""
    if args.network_mode == "localhost-only":
        return ["--outbound-localhost-only"]
    if args.network_mode == "net":
        return ["--net", "--allow-host-loopback"]
    # auto mode:
    both_local = is_loopback_url(daemon_url) and is_loopback_url(args.llm_base_url)
    if both_local and not needs_init_internet:
        return ["--outbound-localhost-only"]
    return ["--net", "--allow-host-loopback"]


def build_smolvm_command(
    *,
    smolvm_bin: str,
    args: argparse.Namespace,
    sandbox_bin_dir: Path,
    pi_config_dir: Path,
    pi_sessions_dir: Path,
    guest_daemon_url: str,
    session_id: str,
    network_flags: list[str],
) -> list[str]:
    """Construct the `smolvm machine run` command for one evaluation level."""
    cmd: list[str] = [smolvm_bin, "machine", "run"]

    if args.smolmachine is not None:
        cmd.extend(["--from", str(args.smolmachine.resolve())])
    else:
        cmd.extend(["--image", args.debian_image])
        if args.oci_cache:
            cmd.append("--oci-cache")
        if not args.skip_pi_install:
            init_cmd = args.pi_install_cmd or DEFAULT_PI_INSTALL_INIT
            cmd.extend(["--init", init_cmd])

    cmd.extend(network_flags)
    cmd.extend(
        [
            "--cpus",
            str(args.cpus),
            "--mem",
            str(args.mem_mib),
            "--storage",
            str(args.storage_gib),
            "--timeout",
            f"{args.level_timeout}s",
            "--no-workspace",
            "-w",
            "/tmp",
            "-v",
            f"{sandbox_bin_dir.resolve()}:/opt/itb:ro",
            "-v",
            f"{pi_config_dir.resolve()}:/eval/config:ro",
            "-v",
            f"{pi_sessions_dir.resolve()}:/eval/sessions:rw",
            "-e",
            "PATH=/opt/itb:/usr/local/sbin:/usr/local/bin:/usr/sbin:/usr/bin:/sbin:/bin",
            "-e",
            f"ITB_API_URL={guest_daemon_url}",
            "-e",
            f"ITB_SESSION_ID={session_id}",
            "--secret-env",
            "ITB_TOKEN=ITB_TOKEN",
            "--secret-env",
            "LLM_API_KEY=LLM_API_KEY",
            "-e",
            f"EVAL_MODEL={args.model}",
            "-e",
            f"EVAL_PROMPT={args.user_prompt}",
            "-e",
            f"PI_EXTRA_ARGS={args.pi_extra_args}",
        ]
    )

    guest_script = (
        "set -eu\n"
        "mkdir -p /tmp/pi-agent /eval/sessions\n"
        "cp /eval/config/models.json /tmp/pi-agent/models.json\n"
        "export PI_CODING_AGENT_DIR=/tmp/pi-agent\n"
        "export PI_CODING_AGENT_SESSION_DIR=/eval/sessions\n"
        "SYS_PROMPT=$(cat /eval/config/system_prompt.md)\n"
        "set -- --provider local-eval "
        "--model \"$EVAL_MODEL\" "
        "--tools bash "
        "--session-dir /eval/sessions "
        "--system-prompt \"$SYS_PROMPT\" "
        "--mode text\n"
        "if [ -n \"${PI_EXTRA_ARGS:-}\" ]; then\n"
        "  # shellcheck disable=SC2086\n"
        "  set -- \"$@\" $PI_EXTRA_ARGS\n"
        "fi\n"
        "exec pi \"$@\" -p \"$EVAL_PROMPT\"\n"
    )
    cmd.extend(["--", "/bin/sh", "-c", guest_script])
    return cmd


def terminate_process_group(proc: subprocess.Popen[bytes], grace: float = 5.0) -> None:
    if proc.poll() is not None:
        return
    try:
        os.killpg(proc.pid, signal.SIGTERM)
    except ProcessLookupError:
        return
    except Exception:
        try:
            proc.terminate()
        except Exception:
            pass
    deadline = time.monotonic() + grace
    while time.monotonic() < deadline:
        if proc.poll() is not None:
            return
        time.sleep(0.1)
    try:
        os.killpg(proc.pid, signal.SIGKILL)
    except ProcessLookupError:
        return
    except Exception:
        try:
            proc.kill()
        except Exception:
            pass
    try:
        proc.wait(timeout=3.0)
    except Exception:
        pass


def dir_total_bytes(path: Path) -> int:
    total = 0
    if not path.exists():
        return 0
    for item in path.rglob("*"):
        if item.is_file():
            try:
                total += item.stat().st_size
            except OSError:
                pass
    return total


def find_latest_pi_session(pi_sessions_dir: Path) -> Path | None:
    """Locate the JSONL session file written by pi inside pi_sessions_dir."""
    if not pi_sessions_dir.exists():
        return None
    candidates = [
        p for p in pi_sessions_dir.rglob("*.jsonl") if p.is_file()
    ]
    if not candidates:
        return None
    candidates.sort(key=lambda p: (p.stat().st_size, p.stat().st_mtime), reverse=True)
    return candidates[0]


def run_level_with_l3(
    *,
    cmd: list[str],
    child_env: dict[str, str],
    daemon_url: str,
    session_id: str,
    level_dir: Path,
    pi_sessions_dir: Path,
    level_timeout: int,
    idle_timeout: int,
    post_terminal_grace: int,
    max_output_bytes: int,
    poll_interval: float = 1.0,
) -> dict[str, Any]:
    """Execute smolvm subprocess while enforcing host-side L3 circuit breakers."""
    stdout_path = level_dir / "pi_stdout.log"
    stderr_path = level_dir / "pi_stderr.log"

    started_at = time.monotonic()
    last_activity_at = started_at
    terminal_seen_at: float | None = None
    last_event_seq = -1
    last_byte_count = 0

    l3_triggered = False
    l3_reason: str | None = None
    l3_detail: str | None = None

    with stdout_path.open("wb") as out_fh, stderr_path.open("wb") as err_fh:
        proc = subprocess.Popen(
            cmd,
            env=child_env,
            stdout=out_fh,
            stderr=err_fh,
            start_new_session=True,
        )

        stop_event = threading.Event()

        def watch() -> None:
            nonlocal last_activity_at, terminal_seen_at, last_event_seq, last_byte_count
            nonlocal l3_triggered, l3_reason, l3_detail

            while not stop_event.wait(poll_interval):
                if proc.poll() is not None:
                    return
                now = time.monotonic()
                elapsed = now - started_at

                # 1. Output flood check
                out_bytes = (
                    (stdout_path.stat().st_size if stdout_path.exists() else 0)
                    + (stderr_path.stat().st_size if stderr_path.exists() else 0)
                )
                session_bytes = dir_total_bytes(pi_sessions_dir)
                total_bytes = out_bytes + session_bytes

                if max_output_bytes > 0 and out_bytes > max_output_bytes:
                    l3_triggered = True
                    l3_reason = "output_limit"
                    l3_detail = (
                        f"sandbox stdout+stderr ({out_bytes} B) exceeded "
                        f"max_output_bytes ({max_output_bytes} B)"
                    )
                    terminate_process_group(proc)
                    return

                # 2. Poll itb-daemon for event_seq progress and terminal status
                try:
                    score = fetch_score(daemon_url, session_id)
                    seq = int(score.get("event_seq", 0))
                    status = str(score.get("status", "PLAYING"))
                    if seq != last_event_seq:
                        last_event_seq = seq
                        last_activity_at = now
                    if status in TERMINAL_STATUSES and terminal_seen_at is None:
                        terminal_seen_at = now
                except Exception:
                    pass

                if total_bytes != last_byte_count:
                    last_byte_count = total_bytes
                    last_activity_at = now

                # 3. Post-terminal hang guard (model failed to exit after WIN/LOSE/CIRCUIT_BROKEN)
                if (
                    terminal_seen_at is not None
                    and post_terminal_grace > 0
                    and (now - terminal_seen_at) >= post_terminal_grace
                ):
                    l3_triggered = True
                    l3_reason = "post_terminal_hang"
                    l3_detail = (
                        f"game reached terminal state but sandbox did not exit within "
                        f"{post_terminal_grace}s grace period"
                    )
                    terminate_process_group(proc)
                    return

                # 4. Hard level wall-clock timeout
                if level_timeout > 0 and elapsed >= level_timeout:
                    l3_triggered = True
                    l3_reason = "level_timeout"
                    l3_detail = f"level wall-clock duration exceeded {level_timeout}s"
                    terminate_process_group(proc)
                    return

                # 5. Idle / stall timeout
                if idle_timeout > 0 and (now - last_activity_at) >= idle_timeout:
                    l3_triggered = True
                    l3_reason = "idle_timeout"
                    l3_detail = (
                        f"no event_seq or sandbox output activity for {idle_timeout}s"
                    )
                    terminate_process_group(proc)
                    return

        watcher = threading.Thread(target=watch, daemon=True)
        watcher.start()
        try:
            exit_code = proc.wait()
        except KeyboardInterrupt:
            l3_triggered = True
            l3_reason = "interrupted"
            l3_detail = "received KeyboardInterrupt on host"
            terminate_process_group(proc)
            raise
        finally:
            stop_event.set()
            watcher.join(timeout=3.0)

    duration_s = round(time.monotonic() - started_at, 3)
    return {
        "exit_code": exit_code,
        "duration_s": duration_s,
        "l3_triggered": l3_triggered,
        "l3_reason": l3_reason,
        "l3_detail": l3_detail,
        "stdout_log": str(stdout_path),
        "stderr_log": str(stderr_path),
    }


def render_markdown_report(summary: dict[str, Any]) -> str:
    """Render a concise Markdown benchmark report from summary.json."""
    agg = summary["aggregate"]
    lines: list[str] = [
        f"# ITB Local LLM Evaluation Report — `{summary['model']}`",
        "",
        "## Run Metadata",
        "",
        f"- **Model**: `{summary['model']}`",
        f"- **LLM Endpoint**: `{summary['llm_base_url']}` (guest: `{summary['guest_llm_base_url']}`, api: `{summary['llm_api']}`)",
        f"- **Sandbox Image**: `{summary['sandbox_image']}`",
        f"- **Seed**: `{summary['seed']}`",
        f"- **Started / Finished (UTC)**: `{summary['started_at']}` → `{summary['finished_at']}` (`{summary['total_duration_s']:.1f}s`)",
        f"- **Output Directory**: `{summary['output_dir']}`",
        "",
        "## Aggregate Metrics",
        "",
        "| Metric | Value |",
        "| --- | --- |",
        f"| Levels Completed | {agg['levels_run']} / {agg['levels_requested']} |",
        f"| Win Rate | {agg['wins']} / {agg['levels_requested']} ({agg['win_rate_pct']:.1f}%) |",
        f"| Total Score | {agg['total_score']} (avg {agg['avg_score']:.1f}) |",
        f"| Total `sim` Calls | {agg['total_sim_calls']} |",
        f"| Total `illegal` Calls | {agg['total_illegal_calls']} |",
        f"| L1 Circuit Breaks (`CIRCUIT_BROKEN`) | {agg['l1_circuit_breaks']} |",
        f"| L3 Host Circuit Breaks | {agg['l3_circuit_breaks']} |",
        f"| Unique Tactical Tags | {', '.join(agg['unique_tags']) if agg['unique_tags'] else '(none)'} |",
        "",
        "## Per-Level Results",
        "",
        "| Level | Status | Grid HP | Mechs | Score | Sim | Illegal | Tags | Duration | L3 | Replay Events |",
        "| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |",
    ]

    for item in summary["levels"]:
        sc = item.get("score") or {}
        tags = ", ".join(sc.get("tags", [])) or "-"
        grid_str = (
            f"{sc.get('grid_hp', '-')}/{sc.get('grid_hp_max', '-')}"
            if sc
            else "-"
        )
        mechs_str = (
            f"{sc.get('mechs_alive', '-')}/{sc.get('mechs_total', '-')}"
            if sc
            else "-"
        )
        l3_str = item["l3_reason"] if item.get("l3_triggered") else "ok"
        rep = item.get("replay_summary") or {}
        rep_str = (
            f"eng={rep.get('engine_events', 0)}, pi={rep.get('pi_entries', 0)}"
            if rep
            else "-"
        )
        lines.append(
            f"| `{item['level_id']}` | **{sc.get('status', item.get('error', 'ERROR'))}** "
            f"| {grid_str} | {mechs_str} | {sc.get('total_score', 0)} "
            f"| {sc.get('sim_calls', 0)} | {sc.get('illegal_calls', 0)} "
            f"| {tags} | {item.get('duration_s', 0):.1f}s | `{l3_str}` | {rep_str} |"
        )

    notes: list[str] = []
    for item in summary["levels"]:
        sc = item.get("score") or {}
        status = sc.get("status")
        if status != "WIN" or item.get("l3_triggered") or item.get("error") or item.get("replay_html_error"):
            detail_parts = []
            if status and status != "WIN":
                detail_parts.append(f"engine status=`{status}`")
            if item.get("l3_triggered"):
                detail_parts.append(
                    f"L3=`{item['l3_reason']}` ({item.get('l3_detail', '')})"
                )
            if item.get("error"):
                detail_parts.append(f"error=`{item['error']}`")
            if item.get("replay_html_error"):
                detail_parts.append(f"replay_html_error=`{item['replay_html_error']}`")
            detail_parts.append(f"replay=`{item.get('replay_path', '-')}`")
            notes.append(f"- **`{item['level_id']}`**: " + "; ".join(detail_parts))

    if notes:
        lines.extend(["", "## Diagnostic Notes", ""])
        lines.extend(notes)

    lines.append("")
    return "\n".join(lines)


def build_parser() -> argparse.ArgumentParser:
    parser = argparse.ArgumentParser(
        description=(
            "Run the 10-level ITB tactical benchmark against a local LLM using "
            "host itb-daemon, Debian smolvm sandboxes, and the pi harness."
        )
    )
    parser.add_argument(
        "--model",
        required=True,
        help="Evaluated LLM model ID (passed to pi --model and itb-daemon model_name)",
    )
    parser.add_argument(
        "--llm-base-url",
        required=True,
        help="Local LLM inference base URL on host (e.g. http://127.0.0.1:11434/v1)",
    )
    parser.add_argument(
        "--llm-api",
        default="openai-completions",
        choices=(
            "openai-completions",
            "openai-responses",
            "anthropic-messages",
            "google-generative-ai",
        ),
        help="Provider API protocol for pi models.json (default: openai-completions)",
    )
    parser.add_argument(
        "--api-key",
        default=os.environ.get("ITB_EVAL_API_KEY", "local-eval"),
        help="API key for local LLM endpoint (default: ITB_EVAL_API_KEY or 'local-eval')",
    )
    parser.add_argument(
        "--context-window",
        type=int,
        default=32768,
        help="Context window declared in pi models.json (default: 32768)",
    )
    parser.add_argument(
        "--max-tokens",
        type=int,
        default=4096,
        help="Max output tokens declared in pi models.json (default: 4096)",
    )
    parser.add_argument(
        "--levels",
        default=",".join(BUILTIN_LEVELS),
        help="Comma-separated level IDs to evaluate (default: all 10 built-in levels)",
    )
    parser.add_argument(
        "--seed",
        type=int,
        default=42,
        help="Session seed sent to itb-daemon (default: 42)",
    )
    parser.add_argument(
        "--output-dir",
        type=Path,
        default=None,
        help="Artifact output directory (default: <repo>/itb-data/eval-<ts>-<model>)",
    )
    parser.add_argument(
        "--repo-root",
        type=Path,
        default=DEFAULT_REPO_ROOT,
        help="Path to itb-cli repository root",
    )
    parser.add_argument(
        "--itb-bin",
        type=Path,
        default=None,
        help="Path to host-compiled `itb` CLI binary (auto-detected if omitted)",
    )
    parser.add_argument(
        "--daemon-bin",
        type=Path,
        default=None,
        help="Path to host-compiled `itb-daemon` binary (auto-detected if omitted)",
    )
    parser.add_argument(
        "--daemon-url",
        default=None,
        help="Use an already running itb-daemon URL instead of spawning one",
    )
    parser.add_argument(
        "--daemon-data-dir",
        type=Path,
        default=None,
        help=(
            "Data dir of external --daemon-url (required to locate engine_events.jsonl "
            "when using --daemon-url; defaults to <repo>/itb-data)"
        ),
    )
    parser.add_argument(
        "--daemon-port",
        type=int,
        default=0,
        help="Port for managed itb-daemon (0 = auto-select free port; default: 0)",
    )
    parser.add_argument(
        "--smolvm-bin",
        default="smolvm",
        help="smolvm binary name or path (default: smolvm)",
    )
    parser.add_argument(
        "--debian-image",
        default=DEFAULT_DEBIAN_IMAGE,
        help=f"Debian container image for smolvm (default: {DEFAULT_DEBIAN_IMAGE})",
    )
    parser.add_argument(
        "--smolmachine",
        type=Path,
        default=None,
        help="Optional pre-packed .smolmachine Debian+pi artifact (overrides --debian-image)",
    )
    parser.add_argument(
        "--skip-pi-install",
        action="store_true",
        help="Skip --init pi installation (use when image already includes `pi`)",
    )
    parser.add_argument(
        "--pi-install-cmd",
        default=None,
        help="Custom --init shell command to install `pi` inside Debian smolvm",
    )
    parser.add_argument(
        "--oci-cache",
        action="store_true",
        default=True,
        help="Pass --oci-cache to smolvm machine run (default: enabled)",
    )
    parser.add_argument(
        "--no-oci-cache",
        dest="oci_cache",
        action="store_false",
        help="Disable --oci-cache on smolvm machine run",
    )
    parser.add_argument(
        "--network-mode",
        choices=("auto", "localhost-only", "net"),
        default="auto",
        help="smolvm network isolation mode (default: auto)",
    )
    parser.add_argument(
        "--guest-host-alias",
        default="host.docker.internal",
        help="Hostname guests use to reach host loopback (default: host.docker.internal)",
    )
    parser.add_argument(
        "--cpus",
        type=int,
        default=2,
        help="vCPUs per smolvm sandbox (default: 2)",
    )
    parser.add_argument(
        "--mem-mib",
        type=int,
        default=1024,
        help="RAM in MiB per smolvm sandbox (default: 1024)",
    )
    parser.add_argument(
        "--storage-gib",
        type=int,
        default=4,
        help="Writable storage cap in GiB per smolvm sandbox (default: 4)",
    )
    parser.add_argument(
        "--system-prompt",
        type=Path,
        default=DEFAULT_SYSTEM_PROMPT,
        help="Path to player system prompt markdown template",
    )
    parser.add_argument(
        "--user-prompt",
        default=DEFAULT_USER_PROMPT,
        help="Initial user prompt passed to `pi -p`",
    )
    parser.add_argument(
        "--pi-extra-args",
        default="",
        help="Extra CLI flags forwarded to `pi` inside the sandbox",
    )
    # L3 Circuit Breaker parameters
    parser.add_argument(
        "--level-timeout",
        type=int,
        default=180,
        help="L3 per-level hard wall-clock timeout in seconds (default: 180)",
    )
    parser.add_argument(
        "--idle-timeout",
        type=int,
        default=90,
        help="L3 per-level inactivity/stall timeout in seconds (default: 90)",
    )
    parser.add_argument(
        "--post-terminal-grace",
        type=int,
        default=20,
        help="L3 grace seconds after WIN/LOSE/CIRCUIT_BROKEN before terminating sandbox (default: 20)",
    )
    parser.add_argument(
        "--total-timeout",
        type=int,
        default=900,
        help="L3 total benchmark wall-clock timeout in seconds (default: 900)",
    )
    parser.add_argument(
        "--max-output-bytes",
        type=int,
        default=4 * 1024 * 1024,
        help="L3 max stdout+stderr bytes per level before kill (default: 4194304)",
    )
    parser.add_argument(
        "--skip-llm-check",
        action="store_true",
        help="Skip preflight HTTP probe to --llm-base-url",
    )
    parser.add_argument(
        "--check-only",
        action="store_true",
        help="Run preflight environment checks and exit",
    )
    parser.add_argument(
        "--dry-run",
        action="store_true",
        help="Print resolved plan and sample smolvm command without launching VMs",
    )
    return parser


def main(argv: list[str] | None = None) -> int:
    parser = build_parser()
    args = parser.parse_args(argv)
    repo_root = args.repo_root.resolve()

    levels = [lvl.strip() for lvl in args.levels.split(",") if lvl.strip()]
    if not levels:
        print("run_eval: --levels must specify at least one level ID", file=sys.stderr)
        return 2
    unknown_levels = [lvl for lvl in levels if lvl not in BUILTIN_LEVELS]
    if unknown_levels:
        print(
            f"run_eval: unknown level(s): {', '.join(unknown_levels)} "
            f"(available: {', '.join(BUILTIN_LEVELS)})",
            file=sys.stderr,
        )
        return 2

    preflight = run_preflight(args, repo_root)
    if args.check_only:
        print(
            json.dumps(
                {
                    "ok": preflight["ok"],
                    "info": preflight["info"],
                    "warnings": preflight["warnings"],
                    "errors": preflight["errors"],
                },
                ensure_ascii=False,
                indent=2,
            )
        )
        return 0 if preflight["ok"] else 1

    if not preflight["ok"]:
        for err in preflight["errors"]:
            print(f"[preflight error] {err}", file=sys.stderr)
        return 1
    for warn in preflight["warnings"]:
        print(f"[preflight warning] {warn}", file=sys.stderr)

    run_stamp = dt.datetime.now(dt.timezone.utc).strftime("%Y%m%dT%H%M%SZ")
    output_dir = (
        args.output_dir.resolve()
        if args.output_dir is not None
        else (repo_root / "itb-data" / f"eval-{run_stamp}-{sanitize_slug(args.model)}")
    )

    guest_llm_base_url = rewrite_url_for_guest(
        args.llm_base_url, args.guest_host_alias
    )
    needs_init_internet = args.smolmachine is None and not args.skip_pi_install

    if args.dry_run:
        sample_daemon_url = args.daemon_url or f"http://127.0.0.1:{args.daemon_port or 8765}"
        guest_daemon_url = rewrite_url_for_guest(
            sample_daemon_url, args.guest_host_alias
        )
        net_flags = resolve_network_flags(args, sample_daemon_url, needs_init_internet)
        sample_cmd = build_smolvm_command(
            smolvm_bin=preflight["smolvm_bin"],
            args=args,
            sandbox_bin_dir=output_dir / ".sandbox-bin",
            pi_config_dir=output_dir / levels[0] / "pi_config",
            pi_sessions_dir=output_dir / levels[0] / "pi_sessions",
            guest_daemon_url=guest_daemon_url,
            session_id="sess_example",
            network_flags=net_flags,
        )
        plan = {
            "dry_run": True,
            "model": args.model,
            "levels": levels,
            "seed": args.seed,
            "output_dir": str(output_dir),
            "llm_base_url": args.llm_base_url,
            "guest_llm_base_url": guest_llm_base_url,
            "guest_daemon_url": guest_daemon_url,
            "network_flags": net_flags,
            "models_json": build_models_json(
                model_name=args.model,
                guest_llm_base_url=guest_llm_base_url,
                llm_api=args.llm_api,
                context_window=args.context_window,
                max_tokens=args.max_tokens,
            ),
            "sample_smolvm_cmd": sample_cmd,
        }
        print(json.dumps(plan, ensure_ascii=False, indent=2))
        return 0

    output_dir.mkdir(parents=True, exist_ok=True)
    sandbox_bin_dir = prepare_sandbox_bin_dir(output_dir, preflight["itb_bin"])
    system_prompt_text = args.system_prompt.resolve().read_text(encoding="utf-8")

    managed_daemon: ManagedDaemon | None = None
    if args.daemon_url:
        daemon_url = args.daemon_url.rstrip("/")
        daemon_data_dir = (
            args.daemon_data_dir.resolve()
            if args.daemon_data_dir is not None
            else (repo_root / "itb-data").resolve()
        )
    else:
        daemon_port = args.daemon_port or pick_free_port("127.0.0.1")
        daemon_data_dir = output_dir / "daemon-data"
        managed_daemon = ManagedDaemon(
            daemon_bin=preflight["daemon_bin"],
            host="127.0.0.1",
            port=daemon_port,
            data_dir=daemon_data_dir,
            log_dir=output_dir / "daemon-logs",
        )
        managed_daemon.start()
        daemon_url = managed_daemon.base_url

    guest_daemon_url = rewrite_url_for_guest(daemon_url, args.guest_host_alias)
    net_flags = resolve_network_flags(args, daemon_url, needs_init_internet)

    started_iso = utc_now_iso()
    suite_start = time.monotonic()
    level_results: list[dict[str, Any]] = []

    try:
        for idx, level_id in enumerate(levels, start=1):
            elapsed_total = time.monotonic() - suite_start
            if args.total_timeout > 0 and elapsed_total >= args.total_timeout:
                print(
                    f"[L3] total timeout ({args.total_timeout}s) reached; skipping {level_id}",
                    file=sys.stderr,
                )
                level_results.append(
                    {
                        "level_id": level_id,
                        "skipped": True,
                        "l3_triggered": True,
                        "l3_reason": "total_timeout",
                        "l3_detail": f"suite wall-clock exceeded {args.total_timeout}s",
                        "duration_s": 0.0,
                        "score": None,
                        "replay_summary": None,
                    }
                )
                continue

            print(
                f"[{idx}/{len(levels)}] Running level {level_id} (model={args.model})...",
                file=sys.stderr,
            )
            level_dir = output_dir / level_id
            pi_config_dir = level_dir / "pi_config"
            pi_sessions_dir = level_dir / "pi_sessions"
            pi_config_dir.mkdir(parents=True, exist_ok=True)
            pi_sessions_dir.mkdir(parents=True, exist_ok=True)

            models_cfg = build_models_json(
                model_name=args.model,
                guest_llm_base_url=guest_llm_base_url,
                llm_api=args.llm_api,
                context_window=args.context_window,
                max_tokens=args.max_tokens,
            )
            (pi_config_dir / "models.json").write_text(
                json.dumps(models_cfg, ensure_ascii=False, indent=2) + "\n",
                encoding="utf-8",
            )
            (pi_config_dir / "system_prompt.md").write_text(
                system_prompt_text, encoding="utf-8"
            )

            session_info = create_session(daemon_url, level_id, args.model, args.seed)
            session_id = str(session_info["session_id"])
            session_token = str(session_info["token"])

            smolvm_cmd = build_smolvm_command(
                smolvm_bin=preflight["smolvm_bin"],
                args=args,
                sandbox_bin_dir=sandbox_bin_dir,
                pi_config_dir=pi_config_dir,
                pi_sessions_dir=pi_sessions_dir,
                guest_daemon_url=guest_daemon_url,
                session_id=session_id,
                network_flags=net_flags,
            )

            child_env = os.environ.copy()
            child_env["ITB_TOKEN"] = session_token
            child_env["LLM_API_KEY"] = args.api_key

            remaining_suite = (
                max(5, int(args.total_timeout - (time.monotonic() - suite_start)))
                if args.total_timeout > 0
                else args.level_timeout
            )
            effective_level_timeout = min(args.level_timeout, remaining_suite)

            run_info = run_level_with_l3(
                cmd=smolvm_cmd,
                child_env=child_env,
                daemon_url=daemon_url,
                session_id=session_id,
                level_dir=level_dir,
                pi_sessions_dir=pi_sessions_dir,
                level_timeout=effective_level_timeout,
                idle_timeout=args.idle_timeout,
                post_terminal_grace=args.post_terminal_grace,
                max_output_bytes=args.max_output_bytes,
            )

            # Fetch final authoritative score from itb-daemon
            score = fetch_score(daemon_url, session_id)
            score_path = level_dir / "score.json"
            score_path.write_text(
                json.dumps(score, ensure_ascii=False, indent=2) + "\n",
                encoding="utf-8",
            )

            # Copy engine_events.jsonl into the level directory
            src_engine_log = daemon_data_dir / session_id / "engine_events.jsonl"
            dst_engine_log = level_dir / "engine_events.jsonl"
            if src_engine_log.exists():
                shutil.copy2(src_engine_log, dst_engine_log)
            else:
                dst_engine_log.write_text("", encoding="utf-8")

            # Locate pi session JSONL and normalize as pi_session.jsonl
            found_pi_session = find_latest_pi_session(pi_sessions_dir)
            dst_pi_log = level_dir / "pi_session.jsonl"
            if found_pi_session is not None:
                shutil.copy2(found_pi_session, dst_pi_log)
                pi_log_for_merge: Path | None = dst_pi_log
            else:
                pi_log_for_merge = None

            # Merge dual streams -> replay.jsonl
            replay_path = level_dir / "replay.jsonl"
            merged_records, replay_summary = merge_replay.merge_streams(
                dst_engine_log,
                pi_log_for_merge,
                score_data=score,
                meta={
                    "l3_triggered": run_info["l3_triggered"],
                    "l3_reason": run_info["l3_reason"],
                    "exit_code": run_info["exit_code"],
                    "duration_s": run_info["duration_s"],
                },
            )
            merge_replay.write_jsonl(replay_path, merged_records)

            replay_html_path = level_dir / "replay.html"
            replay_html_error: str | None = None
            try:
                render_replay.write_player_html(
                    replay_html_path,
                    merged_records,
                    title=f"{level_id} · {score.get('model_name') or args.model}",
                )
            except Exception as exc:
                replay_html_error = f"{type(exc).__name__}: {exc}"
                print(
                    f"    -> replay HTML rendering failed: {replay_html_error}",
                    file=sys.stderr,
                )
                try:
                    replay_html_path.unlink(missing_ok=True)
                except OSError:
                    pass

            result_entry: dict[str, Any] = {
                "level_id": level_id,
                "session_id": session_id,
                "score": score,
                "score_path": str(score_path),
                "engine_events_path": str(dst_engine_log),
                "pi_session_path": str(dst_pi_log) if pi_log_for_merge else None,
                "replay_path": str(replay_path),
                "replay_html_path": str(replay_html_path) if replay_html_error is None else None,
                "replay_html_error": replay_html_error,
                "replay_summary": replay_summary,
                **run_info,
            }
            (level_dir / "level_result.json").write_text(
                json.dumps(result_entry, ensure_ascii=False, indent=2) + "\n",
                encoding="utf-8",
            )
            level_results.append(result_entry)

            print(
                f"    -> status={score.get('status')} score={score.get('total_score')} "
                f"sim={score.get('sim_calls')} illegal={score.get('illegal_calls')} "
                f"tags={score.get('tags')} l3={run_info['l3_reason'] or 'ok'} "
                f"({run_info['duration_s']:.1f}s)",
                file=sys.stderr,
            )
    finally:
        if managed_daemon is not None:
            managed_daemon.stop()

    finished_iso = utc_now_iso()
    total_duration_s = round(time.monotonic() - suite_start, 3)

    scores = [r["score"] for r in level_results if isinstance(r.get("score"), dict)]
    wins = sum(1 for sc in scores if sc.get("win") is True)
    total_score = sum(int(sc.get("total_score", 0)) for sc in scores)
    total_sim = sum(int(sc.get("sim_calls", 0)) for sc in scores)
    total_illegal = sum(int(sc.get("illegal_calls", 0)) for sc in scores)
    l1_breaks = sum(1 for sc in scores if sc.get("status") == "CIRCUIT_BROKEN")
    l3_breaks = sum(1 for r in level_results if r.get("l3_triggered"))
    unique_tags = sorted(
        {str(t) for sc in scores for t in (sc.get("tags") or [])}
    )

    summary = {
        "schema_version": 1,
        "model": args.model,
        "llm_base_url": args.llm_base_url,
        "guest_llm_base_url": guest_llm_base_url,
        "llm_api": args.llm_api,
        "sandbox_image": (
            str(args.smolmachine.resolve())
            if args.smolmachine is not None
            else args.debian_image
        ),
        "seed": args.seed,
        "started_at": started_iso,
        "finished_at": finished_iso,
        "total_duration_s": total_duration_s,
        "output_dir": str(output_dir),
        "aggregate": {
            "levels_requested": len(levels),
            "levels_run": len(scores),
            "wins": wins,
            "win_rate_pct": (100.0 * wins / len(levels)) if levels else 0.0,
            "total_score": total_score,
            "avg_score": (total_score / len(levels)) if levels else 0.0,
            "total_sim_calls": total_sim,
            "total_illegal_calls": total_illegal,
            "l1_circuit_breaks": l1_breaks,
            "l3_circuit_breaks": l3_breaks,
            "unique_tags": unique_tags,
        },
        "levels": level_results,
    }

    summary_path = output_dir / "summary.json"
    summary_path.write_text(
        json.dumps(summary, ensure_ascii=False, indent=2) + "\n",
        encoding="utf-8",
    )

    report_md = render_markdown_report(summary)
    report_path = output_dir / "report.md"
    report_path.write_text(report_md, encoding="utf-8")

    print(report_md)
    print(f"\nArtifacts saved to: {output_dir}", file=sys.stderr)
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
