#!/usr/bin/env python3
"""Merge itb-daemon engine_events.jsonl and pi session JSONL into replay.jsonl.

Dual-stream alignment uses `[event_seq=N]` anchors emitted by itb-daemon and
captured in pi `toolResult` blocks, guaranteeing causal ordering even when
host and guest VM clocks drift.
"""

from __future__ import annotations

import argparse
import datetime as dt
import json
import re
import statistics
import sys
from pathlib import Path
from typing import Any

ANCHOR_RE = re.compile(r"\[event_seq=(\d+)\]")


def parse_timestamp_ms(value: Any) -> int | None:
    """Parse an integer millisecond timestamp or ISO-8601 string into epoch ms."""
    if value is None or isinstance(value, bool):
        return None
    if isinstance(value, (int, float)):
        ival = int(value)
        if ival <= 0:
            return None
        # Heuristic: treat 10-digit unix seconds as seconds, 13-digit as ms.
        return ival * 1000 if ival < 10_000_000_000 else ival
    if isinstance(value, str):
        text = value.strip()
        if not text:
            return None
        if text.isdigit():
            return parse_timestamp_ms(int(text))
        if text.endswith("Z"):
            text = text[:-1] + "+00:00"
        try:
            parsed = dt.datetime.fromisoformat(text)
            if parsed.tzinfo is None:
                parsed = parsed.replace(tzinfo=dt.timezone.utc)
            return int(parsed.timestamp() * 1000)
        except ValueError:
            return None
    return None


def read_jsonl(path: Path) -> tuple[list[dict[str, Any]], list[dict[str, Any]]]:
    """Read JSONL file, returning (parsed_records, parse_errors)."""
    records: list[dict[str, Any]] = []
    errors: list[dict[str, Any]] = []
    if not path.exists():
        return records, errors
    with path.open("r", encoding="utf-8", errors="replace") as fh:
        for line_no, raw_line in enumerate(fh, start=1):
            stripped = raw_line.strip()
            if not stripped:
                continue
            try:
                obj = json.loads(stripped)
            except json.JSONDecodeError as exc:
                errors.append(
                    {
                        "file": str(path),
                        "line": line_no,
                        "error": str(exc),
                        "preview": stripped[:240],
                    }
                )
                continue
            if isinstance(obj, dict):
                obj["_line_no"] = line_no
                records.append(obj)
            else:
                errors.append(
                    {
                        "file": str(path),
                        "line": line_no,
                        "error": f"expected JSON object, got {type(obj).__name__}",
                        "preview": stripped[:240],
                    }
                )
    return records, errors


def extract_content_blocks(content: Any) -> dict[str, Any]:
    """Normalize pi message content (string or typed content block list)."""
    texts: list[str] = []
    thinkings: list[str] = []
    tool_calls: list[dict[str, Any]] = []
    other_blocks: list[dict[str, Any]] = []

    if isinstance(content, str):
        texts.append(content)
    elif isinstance(content, list):
        for item in content:
            if isinstance(item, str):
                texts.append(item)
                continue
            if not isinstance(item, dict):
                continue
            btype = str(item.get("type") or "")
            if btype == "text":
                text_val = item.get("text")
                if isinstance(text_val, str):
                    texts.append(text_val)
            elif btype in ("thinking", "reasoning"):
                tval = item.get("thinking") or item.get("text") or ""
                if isinstance(tval, str) and tval:
                    thinkings.append(tval)
            elif btype in ("toolCall", "tool_use", "tool_call"):
                args = item.get("arguments")
                if args is None:
                    args = item.get("input")
                tool_calls.append(
                    {
                        "id": item.get("id") or item.get("toolCallId"),
                        "name": item.get("name") or item.get("toolName"),
                        "arguments": args,
                    }
                )
            else:
                other_blocks.append(item)

    return {
        "text": "\n".join(texts),
        "thinking": "\n".join(thinkings),
        "tool_calls": tool_calls,
        "other_blocks": other_blocks,
    }


def extract_anchors(text: str) -> list[int]:
    """Return all integer event_seq anchors found in text."""
    return [int(m.group(1)) for m in ANCHOR_RE.finditer(text)]


def normalize_pi_record(raw: dict[str, Any], index: int) -> dict[str, Any]:
    """Convert a raw pi session JSONL line into a normalized intermediate event."""
    line_no = raw.pop("_line_no", index + 1)
    rtype = str(raw.get("type") or "unknown")
    raw_ts = parse_timestamp_ms(
        raw.get("timestamp") or raw.get("ts_ms") or raw.get("ts")
    )

    entry: dict[str, Any] = {
        "pi_index": index,
        "line_no": line_no,
        "raw_type": rtype,
        "entry_id": raw.get("id"),
        "parent_id": raw.get("parentId"),
        "raw_ts_ms": raw_ts,
        "kind": "pi_event",
        "role": None,
        "anchor_event_seq": None,
        "anchors": [],
        "tool_call_id": None,
        "tool_name": None,
        "tool_calls": [],
        "data": {},
    }

    if rtype == "session":
        entry["kind"] = "session_header"
        entry["data"] = {
            "session_id": raw.get("id"),
            "version": raw.get("version"),
            "cwd": raw.get("cwd"),
            "timestamp": raw.get("timestamp"),
        }
        return entry

    if rtype == "message" and isinstance(raw.get("message"), dict):
        msg = raw["message"]
        if raw_ts is None:
            entry["raw_ts_ms"] = parse_timestamp_ms(msg.get("timestamp"))
        role = str(msg.get("role") or "unknown")
        entry["role"] = role
        blocks = extract_content_blocks(msg.get("content"))

        if role == "toolResult":
            entry["kind"] = "tool_result"
            tool_call_id = msg.get("toolCallId") or msg.get("tool_call_id")
            tool_name = msg.get("toolName") or msg.get("tool_name")
            anchors = extract_anchors(blocks["text"])
            entry["tool_call_id"] = tool_call_id
            entry["tool_name"] = tool_name
            entry["anchors"] = anchors
            entry["anchor_event_seq"] = anchors[-1] if anchors else None
            entry["data"] = {
                "role": role,
                "tool_call_id": tool_call_id,
                "tool_name": tool_name,
                "is_error": bool(msg.get("isError") or msg.get("is_error") or False),
                "output": blocks["text"],
                "anchors": anchors,
            }
            return entry

        if role == "assistant":
            entry["kind"] = "assistant"
            entry["tool_calls"] = blocks["tool_calls"]
            entry["data"] = {
                "role": role,
                "thinking": blocks["thinking"] or None,
                "text": blocks["text"] or None,
                "tool_calls": blocks["tool_calls"],
                "model": msg.get("model"),
                "provider": msg.get("provider"),
                "stop_reason": msg.get("stopReason") or msg.get("stop_reason"),
                "usage": msg.get("usage"),
            }
            return entry

        if role == "user":
            entry["kind"] = "user"
            entry["data"] = {
                "role": role,
                "text": blocks["text"],
            }
            return entry

        entry["kind"] = f"message_{role}"
        entry["data"] = {
            "role": role,
            "text": blocks["text"] or None,
            "thinking": blocks["thinking"] or None,
            "tool_calls": blocks["tool_calls"],
            "raw_message": msg,
        }
        return entry

    # Support pi `--mode json` event stream fallback (e.g. tool_execution_end / message_end).
    if rtype == "tool_execution_end":
        entry["kind"] = "tool_result"
        result_obj = raw.get("result")
        if isinstance(result_obj, dict):
            blocks = extract_content_blocks(result_obj.get("content"))
            output_text = blocks["text"] or json.dumps(result_obj, ensure_ascii=False)
        else:
            output_text = str(result_obj or "")
        anchors = extract_anchors(output_text)
        entry["tool_call_id"] = raw.get("toolCallId") or raw.get("tool_call_id")
        entry["tool_name"] = raw.get("toolName") or raw.get("tool_name")
        entry["anchors"] = anchors
        entry["anchor_event_seq"] = anchors[-1] if anchors else None
        entry["data"] = {
            "role": "toolResult",
            "tool_call_id": entry["tool_call_id"],
            "tool_name": entry["tool_name"],
            "is_error": bool(raw.get("isError") or False),
            "output": output_text,
            "anchors": anchors,
        }
        return entry

    if rtype == "message_end" and isinstance(raw.get("message"), dict):
        wrapped = dict(raw)
        wrapped["type"] = "message"
        wrapped["_line_no"] = line_no
        return normalize_pi_record(wrapped, index)

    entry["data"] = raw
    return entry


def normalize_engine_record(
    raw: dict[str, Any], *, drop_snapshots: bool = False
) -> dict[str, Any]:
    """Normalize an engine_events.jsonl record."""
    line_no = raw.pop("_line_no", None)
    seq = int(raw.get("event_seq", 0))
    ts_ms = parse_timestamp_ms(raw.get("ts_ms"))
    data: dict[str, Any] = {
        "event_seq": seq,
        "ts_ms": ts_ms,
        "event_type": raw.get("event_type"),
        "payload": raw.get("payload"),
        "tags": raw.get("tags", []),
    }
    if not drop_snapshots and "board_snapshot" in raw:
        data["board_snapshot"] = raw["board_snapshot"]
    return {
        "line_no": line_no,
        "event_seq": seq,
        "ts_ms": ts_ms,
        "event_type": raw.get("event_type"),
        "data": data,
    }


def estimate_clock_offset_ms(
    pi_entries: list[dict[str, Any]],
    engine_by_seq: dict[int, dict[str, Any]],
) -> int:
    """Estimate (host_ts_ms - guest_ts_ms) using matched [event_seq=N] anchors."""
    diffs: list[int] = []
    for entry in pi_entries:
        seq = entry.get("anchor_event_seq")
        pi_ts = entry.get("raw_ts_ms")
        if seq is None or seq <= 0 or pi_ts is None:
            continue
        eng = engine_by_seq.get(seq)
        if eng is not None and eng.get("ts_ms") is not None:
            diffs.append(int(eng["ts_ms"]) - int(pi_ts))
    if not diffs:
        return 0
    return int(round(statistics.median(diffs)))


def merge_streams(
    engine_path: Path,
    pi_path: Path | None,
    *,
    score_data: dict[str, Any] | None = None,
    meta: dict[str, Any] | None = None,
    drop_snapshots: bool = False,
) -> tuple[list[dict[str, Any]], dict[str, Any]]:
    """Merge engine_events.jsonl and pi_session.jsonl into unified replay entries."""
    raw_engine, engine_parse_errors = read_jsonl(engine_path)
    engine_events = [
        normalize_engine_record(rec, drop_snapshots=drop_snapshots)
        for rec in raw_engine
    ]
    engine_events.sort(key=lambda e: (e["event_seq"], e["line_no"] or 0))
    engine_by_seq = {e["event_seq"]: e for e in engine_events}

    raw_pi: list[dict[str, Any]] = []
    pi_parse_errors: list[dict[str, Any]] = []
    pi_missing = True
    if pi_path is not None and pi_path.exists():
        pi_missing = False
        raw_pi, pi_parse_errors = read_jsonl(pi_path)

    pi_entries = [normalize_pi_record(rec, idx) for idx, rec in enumerate(raw_pi)]
    clock_offset_ms = estimate_clock_offset_ms(pi_entries, engine_by_seq)

    # Index tool_call_id -> command preview from assistant tool calls for correlation.
    tool_call_commands: dict[str, Any] = {}
    for entry in pi_entries:
        for tc in entry.get("tool_calls", []):
            tc_id = tc.get("id")
            if tc_id:
                tool_call_commands[str(tc_id)] = {
                    "name": tc.get("name"),
                    "arguments": tc.get("arguments"),
                }

    # Pre-index which engine_seq each tool_result anchors to (keep first tool_result per seq).
    seq_to_tool_call: dict[int, str] = {}
    for entry in pi_entries:
        if entry["kind"] == "tool_result":
            seq = entry.get("anchor_event_seq")
            tc_id = entry.get("tool_call_id")
            if seq is not None and seq > 0 and tc_id and seq not in seq_to_tool_call:
                seq_to_tool_call[seq] = str(tc_id)

    merged: list[dict[str, Any]] = []
    replay_seq = 0

    def emit(
        stream: str,
        kind: str,
        data: dict[str, Any],
        *,
        ts_ms: int | None = None,
        raw_ts_ms: int | None = None,
        event_seq: int | None = None,
        linked_tool_call_id: str | None = None,
    ) -> None:
        nonlocal replay_seq
        replay_seq += 1
        merged.append(
            {
                "replay_seq": replay_seq,
                "stream": stream,
                "kind": kind,
                "ts_ms": ts_ms,
                "raw_ts_ms": raw_ts_ms,
                "event_seq": event_seq,
                "anchor": f"[event_seq={event_seq}]" if event_seq is not None else None,
                "linked_tool_call_id": linked_tool_call_id,
                "data": data,
            }
        )

    meta_payload: dict[str, Any] = {
        "schema_version": 1,
        "engine_events_path": str(engine_path),
        "pi_session_path": str(pi_path) if pi_path is not None else None,
        "pi_session_missing": pi_missing,
        "clock_offset_ms": clock_offset_ms,
    }
    if meta:
        meta_payload.update(meta)
    if score_data:
        for key in ("session_id", "level_id", "model_name", "seed"):
            if key in score_data and key not in meta_payload:
                meta_payload[key] = score_data[key]
    emit("meta", "replay_meta", meta_payload)

    engine_cursor = 0
    matched_engine_seqs: set[int] = set()
    matched_anchors = 0

    def flush_engine_up_to(target_seq: int, tool_call_id: str | None) -> None:
        nonlocal engine_cursor
        while (
            engine_cursor < len(engine_events)
            and engine_events[engine_cursor]["event_seq"] <= target_seq
        ):
            eng = engine_events[engine_cursor]
            engine_cursor += 1
            seq = eng["event_seq"]
            linked_id = seq_to_tool_call.get(seq) or tool_call_id
            if linked_id:
                matched_engine_seqs.add(seq)
            eng_data = dict(eng["data"])
            if linked_id and linked_id in tool_call_commands:
                eng_data["linked_tool_call"] = tool_call_commands[linked_id]
            emit(
                "engine",
                f"engine_{eng['event_type'] or 'event'}",
                eng_data,
                ts_ms=eng["ts_ms"],
                raw_ts_ms=eng["ts_ms"],
                event_seq=seq,
                linked_tool_call_id=linked_id,
            )

    for entry in pi_entries:
        raw_ts = entry["raw_ts_ms"]
        aligned_ts = raw_ts + clock_offset_ms if raw_ts is not None else None
        anchor_seq = entry.get("anchor_event_seq")
        tc_id = entry.get("tool_call_id")

        if entry["kind"] == "tool_result" and anchor_seq is not None and anchor_seq > 0:
            if anchor_seq in engine_by_seq:
                matched_anchors += 1
            # Emit engine event(s) causally produced by this tool call right before its toolResult.
            flush_engine_up_to(anchor_seq, str(tc_id) if tc_id else None)

        pi_data = dict(entry["data"])
        pi_data["pi_line_no"] = entry["line_no"]
        if entry.get("entry_id") is not None:
            pi_data["entry_id"] = entry["entry_id"]
        if entry.get("parent_id") is not None:
            pi_data["parent_id"] = entry["parent_id"]
        if tc_id and str(tc_id) in tool_call_commands and entry["kind"] == "tool_result":
            pi_data["tool_call"] = tool_call_commands[str(tc_id)]

        emit(
            "pi",
            entry["kind"],
            pi_data,
            ts_ms=aligned_ts,
            raw_ts_ms=raw_ts,
            event_seq=anchor_seq,
            linked_tool_call_id=str(tc_id) if tc_id else None,
        )

    # Flush any trailing engine events not yet emitted (e.g., L3 kill before pi wrote toolResult).
    while engine_cursor < len(engine_events):
        eng = engine_events[engine_cursor]
        engine_cursor += 1
        seq = eng["event_seq"]
        emit(
            "engine",
            f"engine_{eng['event_type'] or 'event'}",
            dict(eng["data"]),
            ts_ms=eng["ts_ms"],
            raw_ts_ms=eng["ts_ms"],
            event_seq=seq,
            linked_tool_call_id=None,
        )

    unmatched_engine_seqs = [
        e["event_seq"]
        for e in engine_events
        if e["event_seq"] not in matched_engine_seqs
    ]
    summary: dict[str, Any] = {
        "pi_entries": len(pi_entries),
        "engine_events": len(engine_events),
        "matched_anchors": matched_anchors,
        "matched_engine_events": len(matched_engine_seqs),
        "unmatched_engine_seqs": unmatched_engine_seqs,
        "final_event_seq": engine_events[-1]["event_seq"] if engine_events else 0,
        "clock_offset_ms": clock_offset_ms,
        "pi_session_missing": pi_missing,
        "parse_errors": engine_parse_errors + pi_parse_errors,
    }
    if score_data:
        summary["score"] = score_data

    emit(
        "summary",
        "replay_summary",
        summary,
        event_seq=summary["final_event_seq"],
    )
    return merged, summary


def write_jsonl(path: Path | None, records: list[dict[str, Any]]) -> None:
    """Write records as compact JSONL to path (or stdout if path is None)."""
    lines = [json.dumps(rec, ensure_ascii=False, separators=(",", ":")) for rec in records]
    payload = "\n".join(lines) + ("\n" if lines else "")
    if path is None:
        sys.stdout.write(payload)
        sys.stdout.flush()
        return
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(payload, encoding="utf-8")


def build_parser() -> argparse.ArgumentParser:
    parser = argparse.ArgumentParser(
        description=(
            "Merge itb-daemon engine_events.jsonl and pi session JSONL into a "
            "causally aligned replay.jsonl."
        )
    )
    parser.add_argument(
        "--engine-events",
        required=True,
        type=Path,
        help="Path to engine_events.jsonl produced by itb-daemon",
    )
    parser.add_argument(
        "--pi-session",
        type=Path,
        default=None,
        help="Path to pi_session.jsonl produced by pi inside the sandbox",
    )
    parser.add_argument(
        "--output",
        required=True,
        help="Output path for replay.jsonl (use '-' for stdout)",
    )
    parser.add_argument(
        "--score",
        type=Path,
        default=None,
        help="Optional path to score.json to embed in replay metadata/summary",
    )
    parser.add_argument(
        "--drop-snapshots",
        action="store_true",
        help="Omit board_snapshot from engine events to produce a smaller replay file",
    )
    parser.add_argument(
        "--print-summary",
        action="store_true",
        help="Print merge summary JSON to stderr",
    )
    return parser


def main(argv: list[str] | None = None) -> int:
    parser = build_parser()
    args = parser.parse_args(argv)

    if not args.engine_events.exists():
        print(
            f"merge_replay: engine events file not found: {args.engine_events}",
            file=sys.stderr,
        )
        return 2

    score_data: dict[str, Any] | None = None
    if args.score is not None:
        if not args.score.exists():
            print(
                f"merge_replay: score file not found: {args.score}",
                file=sys.stderr,
            )
            return 2
        score_data = json.loads(args.score.read_text(encoding="utf-8"))

    merged, summary = merge_streams(
        args.engine_events,
        args.pi_session,
        score_data=score_data,
        drop_snapshots=args.drop_snapshots,
    )

    out_path = None if args.output == "-" else Path(args.output)
    write_jsonl(out_path, merged)

    if args.print_summary:
        print(json.dumps(summary, ensure_ascii=False, indent=2), file=sys.stderr)
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
