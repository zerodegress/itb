#!/usr/bin/env python3
"""Render a self-contained HTML replay player from replay.jsonl."""

from __future__ import annotations

import argparse
import html
import json
import re
import sys
from pathlib import Path
from typing import Any

SCRIPT_DIR = Path(__file__).resolve().parent
SKILL_DIR = SCRIPT_DIR.parent
DEFAULT_TEMPLATE = SKILL_DIR / "templates" / "replay_player.html"
DEFAULT_ASSETS = SKILL_DIR / "assets" / "json" / "all_assets.json"
DEFAULT_DEMOS = SKILL_DIR / "templates" / "demo_replays.json"
DEFAULT_THREE = SKILL_DIR / "templates" / "vendor" / "three.min.js"
PLACEHOLDER_RE = re.compile(
    r"__(ITB_REPLAY_TITLE|ITB_REPLAY_DATA|ITB_REPLAY_CSS|ITB_REPLAY_JS|ITB_REPLAY_DEMOS|ITB_REPLAY_ASSETS|ITB_REPLAY_THREE)__"
)
REQUIRED_VOXEL_ASSETS = (
    "mech_a",
    "mech_b",
    "enemy_melee",
    "enemy_projectile",
    "tile_plain",
    "tile_water",
    "tile_building",
    "tile_mountain",
    "vfx_melee_intent",
    "vfx_projectile_intent",
    "vfx_impact_burst",
    "vfx_water_splash",
)
COMPACT_HEADER_RE = re.compile(
    r"^\[TURN (\d+)/(\d+) \| GRID_HP: (\d+)/(\d+) \| STATUS: ([A-Z_]+)\]$"
)
COMPACT_TERRAIN_RE = re.compile(r"^TERRAIN: (.+)$")
COMPACT_MECH_RE = re.compile(
    r"^- (.+?) \((Punch|Artillery), HP=(\d+)(?:/(\d+))?, Move=\d+\) at \((\d+),(\d+)\) \[(READY|ACTED)\]$"
)
COMPACT_ENEMY_RE = re.compile(
    r"^(\d+)\. (.+?) \((Melee|Projectile), HP=(\d+)(?:/(\d+))?, Dmg=(\d+)\) at \((\d+),(\d+)\) -> Intent: (.+) \[(SAFE|THREAT: [A-Z]+!)\]$"
)
COMPACT_COORD_RE = re.compile(r"\((\d+),(\d+)\)")
COMPACT_EVENT_SEQ_RE = re.compile(r"^\[event_seq=\d+\]$")


class ReplayRenderError(Exception):
    """Raised when replay data cannot be rendered."""


def _as_dict(value: Any) -> dict[str, Any]:
    return value if isinstance(value, dict) else {}


def _as_list(value: Any) -> list[Any]:
    return value if isinstance(value, list) else []


def _text(value: Any) -> str:
    return value.strip() if isinstance(value, str) else ""


def _is_int(value: Any) -> bool:
    return isinstance(value, int) and not isinstance(value, bool)


def _preview(value: Any, limit: int = 96) -> str:
    text = " ".join(_text(value).split())
    if len(text) <= limit:
        return text
    return text[: max(1, limit - 1)].rstrip() + "…"


def _coord(value: Any) -> str | None:
    pos = _as_dict(value)
    x = pos.get("x")
    y = pos.get("y")
    if _is_int(x) and _is_int(y):
        return f"({x},{y})"
    return None


def _looks_like_board(state: Any) -> bool:
    if not isinstance(state, dict):
        return False
    terrain = state.get("terrain")
    units = state.get("units")
    if not isinstance(terrain, list) or len(terrain) != 6 or not isinstance(units, list):
        return False
    if not all(isinstance(column, list) and len(column) == 6 for column in terrain):
        return False
    return True


def _parse_compact_terrain(text: str) -> list[list[str]] | None:
    terrain = [["plain" for _ in range(6)] for _ in range(6)]
    if text == "none":
        return terrain
    labels = {"Water": "water", "Mountain": "mountain", "Building": "building"}
    seen: set[str] = set()
    for chunk in text.split(" | "):
        if "=" not in chunk:
            return None
        label, values = chunk.split("=", 1)
        key = labels.get(label.strip())
        if key is None or key in seen:
            return None
        seen.add(key)
        leftover = COMPACT_COORD_RE.sub("", values).replace(",", "").strip()
        if leftover:
            return None
        matches = list(COMPACT_COORD_RE.finditer(values))
        if not matches:
            return None
        for match in matches:
            x, y = int(match.group(1)), int(match.group(2))
            if not (0 <= x < 6 and 0 <= y < 6):
                return None
            terrain[x][y] = key
    return terrain


def _parse_compact_status(output: str) -> dict[str, Any] | None:
    try:
        return _parse_compact_status_impl(output)
    except (TypeError, ValueError):
        return None


def _parse_compact_status_impl(output: str) -> dict[str, Any] | None:
    lines = [line.strip() for line in output.splitlines() if line.strip()]
    if len(lines) < 5:
        return None
    header = COMPACT_HEADER_RE.match(lines[0])
    terrain_match = COMPACT_TERRAIN_RE.match(lines[1])
    if header is None or terrain_match is None or lines[2] != "MECHS:":
        return None
    try:
        enemy_index = lines.index("ENEMIES (resolve in order):", 3)
    except ValueError:
        return None
    if enemy_index <= 3:
        return None
    terrain = _parse_compact_terrain(terrain_match.group(1))
    if terrain is None:
        return None
    mech_lines = lines[3:enemy_index]
    enemy_lines = lines[enemy_index + 1 :]
    if enemy_lines and COMPACT_EVENT_SEQ_RE.match(enemy_lines[-1]):
        enemy_lines = enemy_lines[:-1]
    if not mech_lines or not enemy_lines:
        return None
    turn, max_turns, grid_hp, grid_hp_max, status = header.groups()
    units: list[dict[str, Any]] = []
    for line in mech_lines:
        if line == "- none":
            continue
        match = COMPACT_MECH_RE.match(line)
        if match is None:
            return None
        unit_id, weapon, hp_text, max_hp_text, x_text, y_text, marker = match.groups()
        hp = int(hp_text)
        max_hp = int(max_hp_text) if max_hp_text is not None else hp
        x, y = int(x_text), int(y_text)
        if max_hp <= 0 or hp < 0 or hp > max_hp or not (0 <= x < 6 and 0 <= y < 6):
            return None
        units.append(
            {
                "id": unit_id,
                "side": "mech",
                "kind": "mech_a" if weapon == "Punch" else "mech_b",
                "hp": hp,
                "max_hp": max_hp,
                "pos": {"x": x, "y": y},
                "acted": marker == "ACTED",
                "intent": None,
            }
        )
    for line in enemy_lines:
        if line == "- none":
            continue
        match = COMPACT_ENEMY_RE.match(line)
        if match is None:
            return None
        order_text, unit_id, kind_text, hp_text, max_hp_text, damage_text, x_text, y_text, description, _threat = match.groups()
        hp = int(hp_text)
        max_hp = int(max_hp_text) if max_hp_text is not None else hp
        x, y = int(x_text), int(y_text)
        if max_hp <= 0 or hp < 0 or hp > max_hp or not (0 <= x < 6 and 0 <= y < 6):
            return None
        intent: dict[str, Any] | None = None
        if description != "none":
            direction = description.split(" ", 1)[0].lower()
            if direction not in {"north", "east", "south", "west"}:
                return None
            intent = {
                "order": int(order_text),
                "kind": "projectile" if kind_text == "Projectile" else "melee",
                "damage": int(damage_text),
                "dir": direction,
            }
        units.append(
            {
                "id": unit_id,
                "side": "enemy",
                "kind": "enemy",
                "hp": hp,
                "max_hp": max_hp,
                "pos": {"x": x, "y": y},
                "acted": False,
                "intent": intent,
            }
        )
    state = {
        "turn": int(turn),
        "max_turns": int(max_turns),
        "grid_hp": int(grid_hp),
        "grid_hp_max": int(grid_hp_max),
        "status": status,
        "tags": [],
        "terrain": terrain,
        "units": units,
    }
    return state if _looks_like_board(state) else None


def _action_parts(payload: dict[str, Any]) -> list[str]:
    parts: list[str] = []
    move = _coord(payload.get("move"))
    attack = _coord(payload.get("attack"))
    if move is not None:
        parts.append(f"move {move}")
    if attack is not None:
        parts.append(f"attack {attack}")
    return parts


def _action_text(payload: dict[str, Any]) -> str:
    unit = _text(payload.get("unit_id"))
    parts = _action_parts(payload)
    if not parts:
        parts = ["no action specified"]
    return " · ".join([part for part in [unit, *parts] if part])


def _engine_label_subtitle(event_type: str, payload: dict[str, Any]) -> tuple[str, str]:
    unit = _text(payload.get("unit_id"))
    parts = _action_parts(payload)
    if event_type == "sim":
        label = f"SIM · {unit}" if unit else "SIM"
        return label, ", ".join(parts) if parts else "no action specified"
    if event_type == "act":
        label = f"ACT · {unit}" if unit else "ACT"
        return label, ", ".join(parts) if parts else "no action specified"
    if event_type == "end":
        outcome = _text(payload.get("outcome"))
        return "END · turn", f"outcome {outcome}" if outcome else "turn resolved"
    if event_type == "error":
        endpoint = _text(payload.get("endpoint"))
        label = f"ERROR · {endpoint}" if endpoint else "ERROR"
        return label, _preview(payload.get("message") or "request rejected", 100)
    if event_type == "circuit_break":
        reason = _text(payload.get("reason"))
        message = _preview(payload.get("message") or reason or "session terminated", 100)
        return "CIRCUIT BREAK", message
    label = event_type.replace("_", " ").upper() if event_type else "ENGINE EVENT"
    return label, _preview(payload.get("message") or "engine event", 100)


def _pi_label_subtitle(kind: str, data: dict[str, Any]) -> tuple[str, str]:
    if kind == "assistant":
        tool_names: list[str] = []
        for call in _as_list(data.get("tool_calls")):
            name = _text(_as_dict(call).get("name"))
            if name and name not in tool_names:
                tool_names.append(name)
        calls = "calls " + ", ".join(tool_names) if tool_names else ""
        preview = _preview(data.get("text") or data.get("thinking") or "", 88)
        subtitle = " · ".join(part for part in [calls, preview] if part) or "empty response"
        return "Model response", subtitle
    if kind == "tool_result":
        name = _text(data.get("tool_name")) or _text(_as_dict(data.get("tool_call")).get("name"))
        return (f"Tool result · {name}" if name else "Tool result"), ("error" if data.get("is_error") else "completed")
    if kind == "user":
        return "User prompt", _preview(data.get("text") or "prompt", 100)
    if kind == "session_header":
        return "Session started", _text(data.get("session_id")) or "pi session"
    label = kind.replace("_", " ").title() if kind else "pi event"
    raw_type = _text(data.get("raw_type"))
    return label, raw_type or "model event"


def _command_text(arguments: Any) -> str:
    if isinstance(arguments, str):
        return arguments
    if isinstance(arguments, list):
        return " ".join(item for item in arguments if isinstance(item, str))
    args = _as_dict(arguments)
    for key in ("command", "cmd"):
        value = args.get(key)
        if isinstance(value, str):
            return value
        if isinstance(value, list):
            return " ".join(item for item in value if isinstance(item, str))
    return ""


def _extract_initial_state(pi_data: dict[str, Any]) -> dict[str, Any] | None:
    tool_call = _as_dict(pi_data.get("tool_call"))
    command = _command_text(tool_call.get("arguments")).lower()
    if "status" not in command:
        return None
    output = _text(pi_data.get("output")).lstrip()
    if output.startswith("{"):
        try:
            parsed = json.loads(output, parse_constant=_reject_json_constant)
        except (TypeError, ValueError):
            return None
        if not isinstance(parsed, dict) or parsed.get("ok") is False:
            return None
        state = parsed.get("state")
        return state if _looks_like_board(state) else None
    return _parse_compact_status(output)


def _reject_json_constant(value: str) -> Any:
    raise ValueError(f"invalid JSON constant: {value}")


def load_replay_records(path: Path) -> tuple[list[dict[str, Any]], list[dict[str, Any]]]:
    """Read replay JSONL, returning (records, parse_errors)."""
    records: list[dict[str, Any]] = []
    errors: list[dict[str, Any]] = []
    with path.open("r", encoding="utf-8", errors="replace") as handle:
        for line_no, raw_line in enumerate(handle, start=1):
            stripped = raw_line.strip()
            if not stripped:
                continue
            try:
                obj = json.loads(stripped, parse_constant=_reject_json_constant)
            except (json.JSONDecodeError, ValueError) as exc:
                errors.append({"line": line_no, "error": str(exc), "preview": stripped[:200]})
                continue
            if not isinstance(obj, dict):
                errors.append({"line": line_no, "error": "expected JSON object", "preview": stripped[:200]})
                continue
            records.append(obj)
    return records, errors


def _build_overview(
    meta: dict[str, Any],
    score: dict[str, Any] | None,
    frames: list[dict[str, Any]],
    boards: list[dict[str, Any]],
) -> dict[str, Any]:
    score = score or {}
    latest_state: dict[str, Any] = {}
    for frame in reversed(frames):
        board_index = frame.get("board_index")
        if _is_int(board_index) and 0 <= board_index < len(boards):
            latest_state = _as_dict(_as_dict(boards[board_index]).get("state"))
            break
    engine_frames = [frame for frame in frames if frame.get("stream") == "engine"]
    event_types = [_text(_as_dict(frame.get("engine")).get("event_type")) for frame in engine_frames]
    sim_fallback = event_types.count("sim")
    illegal_fallback = event_types.count("error")
    sim_calls = score.get("sim_calls") if _is_int(score.get("sim_calls")) else sim_fallback
    illegal_calls = score.get("illegal_calls") if _is_int(score.get("illegal_calls")) else illegal_fallback
    if isinstance(score.get("tags"), list):
        tags = [str(tag) for tag in score["tags"]]
    elif isinstance(latest_state.get("tags"), list):
        tags = [str(tag) for tag in latest_state["tags"]]
    else:
        collected: list[str] = []
        for frame in engine_frames:
            for tag in _as_list(_as_dict(frame.get("engine")).get("tags")):
                if isinstance(tag, str) and tag not in collected:
                    collected.append(tag)
        tags = collected
    units = [_as_dict(unit) for unit in _as_list(latest_state.get("units"))]
    mechs_alive_fallback = sum(1 for unit in units if unit.get("side") == "mech")
    enemies_alive_fallback = sum(1 for unit in units if unit.get("side") == "enemy")
    status = _text(score.get("status")) or _text(latest_state.get("status")) or "UNKNOWN"
    win = score.get("win") if isinstance(score.get("win"), bool) else status == "WIN"
    def pick(source: dict[str, Any], key: str, fallback: Any = None) -> Any:
        value = source.get(key)
        return fallback if value is None else value
    grid_hp = score.get("grid_hp") if _is_int(score.get("grid_hp")) else latest_state.get("grid_hp")
    grid_hp_max = score.get("grid_hp_max") if _is_int(score.get("grid_hp_max")) else latest_state.get("grid_hp_max")
    mechs_alive = score.get("mechs_alive") if _is_int(score.get("mechs_alive")) else mechs_alive_fallback
    mechs_total = score.get("mechs_total") if _is_int(score.get("mechs_total")) else mechs_alive_fallback
    enemies_alive = score.get("enemies_alive") if _is_int(score.get("enemies_alive")) else enemies_alive_fallback
    total_score = score.get("total_score") if _is_int(score.get("total_score")) else None
    turns_used = score.get("turns_used") if _is_int(score.get("turns_used")) else latest_state.get("turn")
    max_turns = score.get("max_turns") if _is_int(score.get("max_turns")) else latest_state.get("max_turns")
    level_id = _text(score.get("level_id")) or _text(meta.get("level_id"))
    level_name = _text(latest_state.get("level_name")) or _text(score.get("level_name"))
    model_name = _text(score.get("model_name")) or _text(meta.get("model_name"))
    session_id = _text(score.get("session_id")) or _text(meta.get("session_id"))
    seed = score.get("seed") if score.get("seed") is not None else meta.get("seed")
    return {
        "level_id": level_id,
        "level_name": level_name,
        "model_name": model_name,
        "seed": seed,
        "session_id": session_id,
        "status": status,
        "win": win,
        "grid_hp": grid_hp,
        "grid_hp_max": grid_hp_max,
        "mechs_alive": mechs_alive,
        "mechs_total": mechs_total,
        "enemies_alive": enemies_alive,
        "tags": tags,
        "sim_calls": sim_calls,
        "illegal_calls": illegal_calls,
        "turns_used": turns_used,
        "max_turns": max_turns,
        "total_score": total_score,
        "score_available": bool(score),
        "engine_events": len(engine_frames),
        "pi_entries": sum(1 for frame in frames if frame.get("stream") == "pi"),
        "duration_s": meta.get("duration_s"),
        "l3_triggered": bool(meta.get("l3_triggered")),
        "l3_reason": _text(meta.get("l3_reason")),
        "clock_offset_ms": pick(_as_dict(meta), "clock_offset_ms"),
    }


def build_player_payload(records: list[dict[str, Any]], *, title: str | None = None) -> dict[str, Any]:
    if not isinstance(records, list):
        raise ReplayRenderError("replay records must be a list of JSON objects")
    meta_data: dict[str, Any] = {}
    summary_data: dict[str, Any] = {}
    for record in records:
        if not isinstance(record, dict):
            continue
        stream = record.get("stream")
        kind = record.get("kind")
        if not meta_data and (stream == "meta" or kind == "replay_meta"):
            meta_data = _as_dict(record.get("data"))
        if not summary_data and (stream == "summary" or kind == "replay_summary"):
            summary_data = _as_dict(record.get("data"))
    score = _as_dict(summary_data.get("score")) or None
    frames: list[dict[str, Any]] = []
    boards: list[dict[str, Any]] = []
    contexts: list[dict[str, Any]] = []
    call_context: dict[str, int] = {}
    last_context: int | None = None
    latest_board_index: int | None = None
    initial_board_index: int | None = None
    for record in records:
        if not isinstance(record, dict):
            continue
        stream = _text(record.get("stream"))
        kind = _text(record.get("kind"))
        if stream in ("meta", "summary") or kind in ("replay_meta", "replay_summary"):
            continue
        data = _as_dict(record.get("data"))
        frame_no = len(frames) + 1
        frame: dict[str, Any] = {
            "frame": frame_no,
            "replay_seq": record.get("replay_seq"),
            "stream": stream or "unknown",
            "kind": kind or "event",
            "label": kind or "event",
            "subtitle": "",
            "ts_ms": record.get("ts_ms"),
            "raw_ts_ms": record.get("raw_ts_ms"),
            "event_seq": record.get("event_seq"),
            "anchor": record.get("anchor"),
            "linked_tool_call_id": record.get("linked_tool_call_id"),
            "linked_tool_call": None,
            "board_index": latest_board_index,
            "board_changed": False,
            "engine": None,
            "pi": None,
            "agent_context_index": None,
        }
        if stream == "engine":
            event_type = _text(data.get("event_type")) or "event"
            payload = _as_dict(data.get("payload"))
            label, subtitle = _engine_label_subtitle(event_type, payload)
            frame["label"] = label
            frame["subtitle"] = subtitle
            frame["engine"] = {key: value for key, value in data.items() if key != "board_snapshot"}
            linked_call = data.get("linked_tool_call")
            if isinstance(linked_call, dict):
                frame["linked_tool_call"] = linked_call
            call_id = _text(record.get("linked_tool_call_id"))
            context_index = call_context.get(call_id) if call_id else None
            if context_index is None:
                context_index = last_context
            frame["agent_context_index"] = context_index
            snapshot = data.get("board_snapshot")
            if _looks_like_board(snapshot):
                boards.append({
                    "state": snapshot,
                    "origin": "event",
                    "event_seq": data.get("event_seq", record.get("event_seq")),
                    "frame": frame_no,
                })
                latest_board_index = len(boards) - 1
                frame["board_index"] = latest_board_index
                frame["board_changed"] = True
        elif stream == "pi":
            label, subtitle = _pi_label_subtitle(kind, data)
            frame["label"] = label
            frame["subtitle"] = subtitle
            pi_data = dict(data)
            if kind == "session_header":
                pi_data.pop("cwd", None)
            frame["pi"] = pi_data
            if kind == "assistant":
                tool_calls = _as_list(data.get("tool_calls"))
                thinking = _text(data.get("thinking")) or None
                text = _text(data.get("text")) or None
                if thinking or text or tool_calls:
                    context_index = len(contexts)
                    contexts.append({
                        "index": context_index,
                        "frame": frame_no,
                        "thinking": thinking,
                        "text": text,
                        "tool_calls": tool_calls,
                        "model": data.get("model"),
                        "usage": data.get("usage"),
                    })
                    for call in tool_calls:
                        call_id = _text(_as_dict(call).get("id"))
                        if call_id:
                            call_context[call_id] = context_index
                    last_context = context_index
                    frame["agent_context_index"] = context_index
            elif kind == "tool_result":
                tool_call = data.get("tool_call")
                if isinstance(tool_call, dict):
                    frame["linked_tool_call"] = tool_call
                call_id = _text(data.get("tool_call_id")) or _text(record.get("linked_tool_call_id"))
                context_index = call_context.get(call_id) if call_id else None
                if context_index is None:
                    context_index = last_context
                frame["agent_context_index"] = context_index
                if latest_board_index is None and initial_board_index is None:
                    initial_state = _extract_initial_state(data)
                    if initial_state is not None:
                        boards.append({
                            "state": initial_state,
                            "origin": "status",
                            "event_seq": frame.get("event_seq"),
                            "frame": frame_no,
                        })
                        initial_board_index = len(boards) - 1
                        latest_board_index = initial_board_index
                        frame["board_index"] = initial_board_index
        else:
            frame["label"] = kind or "record"
            frame["subtitle"] = "replay record"
        frame["board_index"] = latest_board_index if frame["board_index"] is None and not frame["board_changed"] else frame["board_index"]
        frames.append(frame)
    if not frames:
        raise ReplayRenderError("replay has no playable frames (only meta/summary or empty input)")
    if initial_board_index is not None:
        for frame in frames:
            if frame.get("board_index") is None:
                frame["board_index"] = initial_board_index
    meta_view = {key: value for key, value in meta_data.items() if key not in {"engine_events_path", "pi_session_path"}}
    summary_view = {key: value for key, value in summary_data.items() if key != "parse_errors"}
    parse_errors = summary_data.get("parse_errors")
    if isinstance(parse_errors, list) and parse_errors:
        summary_view["parse_error_count"] = len(parse_errors)
    overview = _build_overview(meta_view, score, frames, boards)
    title_text = title.strip() if isinstance(title, str) and title.strip() else "ITB Replay"
    return {
        "schema_version": 1,
        "title": title_text,
        "meta": meta_view,
        "summary": summary_view,
        "overview": overview,
        "contexts": contexts,
        "frames": frames,
        "boards": boards,
    }


def _json_for_script(payload: Any) -> str:
    try:
        text = json.dumps(payload, ensure_ascii=False, separators=(",", ":"), allow_nan=False)
    except (TypeError, ValueError) as exc:
        raise ReplayRenderError(f"replay payload is not valid JSON: {exc}") from exc
    return (
        text.replace("&", "\\u0026")
        .replace("<", "\\u003c")
        .replace(">", "\\u003e")
        .replace("\u2028", "\\u2028")
        .replace("\u2029", "\\u2029")
    )


def _load_json_asset(path: Path, label: str) -> Any:
    try:
        return json.loads(path.read_text(encoding="utf-8"), parse_constant=_reject_json_constant)
    except OSError as exc:
        raise ReplayRenderError(f"{label} not found: {path}: {exc}") from exc
    except (TypeError, ValueError) as exc:
        raise ReplayRenderError(f"{label} is not valid JSON: {path}: {exc}") from exc


def _validate_voxel_assets(assets: Any) -> dict[str, Any]:
    if not isinstance(assets, dict):
        raise ReplayRenderError("voxel assets must be a JSON object")
    missing = [key for key in REQUIRED_VOXEL_ASSETS if key not in assets]
    if missing:
        raise ReplayRenderError(f"voxel assets are missing models: {', '.join(missing)}")
    for key, data in assets.items():
        if not isinstance(data, dict):
            raise ReplayRenderError(f"voxel asset {key} must be an object")
        size = data.get("size")
        voxels = data.get("voxels")
        if not (isinstance(size, list) and len(size) == 3 and all(_is_int(value) for value in size)):
            raise ReplayRenderError(f"voxel asset {key} has an invalid size")
        if not isinstance(voxels, list) or not voxels:
            raise ReplayRenderError(f"voxel asset {key} has no voxels")
    return assets


def _load_voxel_assets(path: Path) -> dict[str, Any]:
    return _validate_voxel_assets(_load_json_asset(path, "voxel assets"))


def _validate_demo_bundle(bundle: Any) -> dict[str, Any]:
    if not isinstance(bundle, dict):
        raise ReplayRenderError("demo replays must be a JSON object")
    scenarios = bundle.get("scenarios")
    if not isinstance(scenarios, list) or not scenarios:
        raise ReplayRenderError("demo replays are missing scenarios")
    for entry in scenarios:
        if not isinstance(entry, dict) or not _text(entry.get("id")) or not _text(entry.get("title")):
            raise ReplayRenderError("demo scenario entries need id and title")
        payload = entry.get("payload")
        if not isinstance(payload, dict) or not isinstance(payload.get("frames"), list) or not payload["frames"]:
            raise ReplayRenderError(f"demo scenario {entry.get('id')} has no playable frames")
    return bundle


def _load_demo_bundle(path: Path) -> dict[str, Any]:
    return _validate_demo_bundle(_load_json_asset(path, "demo replays"))


def _load_three_source(path: Path) -> str:
    try:
        source = path.read_text(encoding="utf-8")
    except OSError as exc:
        raise ReplayRenderError(f"three.js bundle not found: {path}: {exc}") from exc
    if not source.strip() or "THREE" not in source:
        raise ReplayRenderError(f"three.js bundle is empty or invalid: {path}")
    if "</script" in source.lower():
        raise ReplayRenderError(f"three.js bundle contains a closing script tag: {path}")
    return source


def render_player_html(
    payload: dict[str, Any],
    *,
    template_path: Path | None = None,
    assets_path: Path | None = None,
    demos_path: Path | None = None,
    three_path: Path | None = None,
) -> str:
    template_file = Path(template_path) if template_path is not None else DEFAULT_TEMPLATE
    try:
        template = template_file.read_text(encoding="utf-8")
        css_text = template_file.with_suffix(".css").read_text(encoding="utf-8")
        js_text = template_file.with_suffix(".js").read_text(encoding="utf-8")
    except OSError as exc:
        raise ReplayRenderError(f"player assets not found for {template_file}: {exc}") from exc
    if not PLACEHOLDER_RE.search(template):
        raise ReplayRenderError(f"player template is missing placeholders: {template_file}")
    safe_title = html.escape(str(payload.get("title") or "ITB Replay"), quote=True)
    data_json = _json_for_script(payload)
    replacements = {
        "ITB_REPLAY_TITLE": safe_title,
        "ITB_REPLAY_DATA": data_json,
        "ITB_REPLAY_CSS": css_text,
        "ITB_REPLAY_JS": js_text,
    }
    if "__ITB_REPLAY_ASSETS__" in template:
        assets = _load_voxel_assets(Path(assets_path) if assets_path is not None else DEFAULT_ASSETS)
        replacements["ITB_REPLAY_ASSETS"] = _json_for_script(assets)
    if "__ITB_REPLAY_DEMOS__" in template:
        demos = _load_demo_bundle(Path(demos_path) if demos_path is not None else DEFAULT_DEMOS)
        replacements["ITB_REPLAY_DEMOS"] = _json_for_script(demos)
    if "__ITB_REPLAY_THREE__" in template:
        replacements["ITB_REPLAY_THREE"] = _load_three_source(
            Path(three_path) if three_path is not None else DEFAULT_THREE
        )
    def replace(match: re.Match[str]) -> str:
        return replacements[match.group(1)]
    rendered = PLACEHOLDER_RE.sub(replace, template)
    return rendered if rendered.endswith("\n") else rendered + "\n"


def write_player_html(
    output_path: Path | str,
    records: list[dict[str, Any]],
    *,
    title: str | None = None,
    template_path: Path | None = None,
    assets_path: Path | None = None,
    demos_path: Path | None = None,
    three_path: Path | None = None,
) -> dict[str, Any]:
    payload = build_player_payload(records, title=title)
    rendered = render_player_html(
        payload,
        template_path=template_path,
        assets_path=assets_path,
        demos_path=demos_path,
        three_path=three_path,
    )
    output = Path(output_path)
    output.parent.mkdir(parents=True, exist_ok=True)
    output.write_text(rendered, encoding="utf-8")
    return {
        "output_path": str(output),
        "title": payload["title"],
        "frames": len(payload["frames"]),
        "boards": len(payload["boards"]),
        "contexts": len(payload["contexts"]),
        "engine_events": sum(1 for frame in payload["frames"] if frame["stream"] == "engine"),
        "pi_entries": sum(1 for frame in payload["frames"] if frame["stream"] == "pi"),
        "html_bytes": len(rendered.encode("utf-8")),
    }


def build_parser() -> argparse.ArgumentParser:
    parser = argparse.ArgumentParser(
        description="Render a self-contained HTML replay player from a replay.jsonl file."
    )
    parser.add_argument("--replay", required=True, type=Path, help="Path to replay.jsonl produced by merge_replay.py")
    parser.add_argument("--output", type=Path, default=None, help="Output HTML path (default: replay.html next to the input)")
    parser.add_argument("--title", default=None, help="Player title (default: ITB Replay)")
    parser.add_argument("--print-summary", action="store_true", help="Print render summary JSON to stderr")
    return parser


def main(argv: list[str] | None = None) -> int:
    args = build_parser().parse_args(argv)
    replay_path: Path = args.replay
    if not replay_path.exists():
        print(f"render_replay: replay file not found: {replay_path}", file=sys.stderr)
        return 2
    try:
        records, parse_errors = load_replay_records(replay_path)
    except OSError as exc:
        print(f"render_replay: cannot read {replay_path}: {exc}", file=sys.stderr)
        return 1
    if parse_errors:
        print(f"render_replay: skipped {len(parse_errors)} malformed line(s) in {replay_path}", file=sys.stderr)
    output_path: Path = args.output if args.output is not None else replay_path.with_suffix(".html")
    try:
        summary = write_player_html(output_path, records, title=args.title)
    except (ReplayRenderError, OSError) as exc:
        print(f"render_replay: {exc}", file=sys.stderr)
        return 1
    if args.print_summary:
        printed = dict(summary)
        printed["parse_errors"] = parse_errors
        print(json.dumps(printed, ensure_ascii=False, indent=2), file=sys.stderr)
    print(f"render_replay: wrote {output_path} ({summary['frames']} frames, {summary['boards']} boards)")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
