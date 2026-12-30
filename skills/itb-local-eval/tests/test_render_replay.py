from __future__ import annotations

import contextlib
import copy
import io
import json
import re
import sys
import tempfile
import unittest
from pathlib import Path

TESTS_DIR = Path(__file__).resolve().parent
SCRIPTS_DIR = TESTS_DIR.parent / "scripts"
FIXTURE = TESTS_DIR / "fixtures" / "01_water_kill_replay.jsonl"
sys.path.insert(0, str(SCRIPTS_DIR))

import render_replay  # noqa: E402

DATA_SCRIPT_RE = re.compile(
    r'<script id="replay-data" type="application/json">(.*?)</script>',
    re.DOTALL,
)
TITLE_RE = re.compile(r"<title>(.*?)</title>", re.DOTALL)
EXTERNAL_ASSET_RE = re.compile(
    r'<link\b|<script[^>]+\bsrc\s*=|@import|url\(\s*["\']?https?://',
    re.IGNORECASE,
)
PLACEHOLDER_TOKENS = (
    "__ITB_REPLAY_TITLE__",
    "__ITB_REPLAY_DATA__",
    "__ITB_REPLAY_CSS__",
    "__ITB_REPLAY_JS__",
    "__ITB_REPLAY_DEMOS__",
    "__ITB_REPLAY_ASSETS__",
    "__ITB_REPLAY_THREE__",
)

COMPACT_STATUS_LEVEL_02 = """[TURN 1/1 | GRID_HP: 3/3 | STATUS: PLAYING]
TERRAIN: Building=(1,1),(1,2)
MECHS:
- mech_a (Punch, HP=3, Move=3) at (5,5) [READY]
- mech_b (Artillery, HP=2, Move=2) at (2,5) [READY]
ENEMIES (resolve in order):
1. bug_2 (Projectile, HP=3, Dmg=2) at (1,3) -> Intent: East (clear) [SAFE]
2. bug_1 (Melee, HP=2, Dmg=1) at (2,2) -> Intent: West to (1,2) [THREAT: BUILDING!]
[event_seq=0]
"""

COMPACT_STATUS_MIXED = """[TURN 2/3 | GRID_HP: 2/3 | STATUS: PLAYING]
TERRAIN: Water=(0,0) | Mountain=(5,5) | Building=(1,1)
MECHS:
- mech_a (Punch, HP=2/3, Move=3) at (2,2) [ACTED]
- mech_b (Artillery, HP=2, Move=2) at (3,3) [READY]
ENEMIES (resolve in order):
1. bug_1 (Projectile, HP=2/3, Dmg=2) at (0,5) -> Intent: North hitting mech_a at (2,2) [THREAT: MECH!]
0. bug_2 (Melee, HP=1/2, Dmg=0) at (4,4) -> Intent: none [SAFE]
[event_seq=9]
"""

COMPACT_STATUS_EMPTY = """[TURN 1/1 | GRID_HP: 0/3 | STATUS: CIRCUIT_BROKEN]
TERRAIN: none
MECHS:
- none
ENEMIES (resolve in order):
- none
[event_seq=3]
"""


def load_fixture_records():
    records, errors = render_replay.load_replay_records(FIXTURE)
    assert errors == []
    return records


def make_record(
    stream,
    kind,
    data,
    *,
    replay_seq=1,
    ts_ms=1_000,
    event_seq=None,
    anchor=None,
    linked_tool_call_id=None,
):
    return {
        "replay_seq": replay_seq,
        "stream": stream,
        "kind": kind,
        "ts_ms": ts_ms,
        "raw_ts_ms": ts_ms,
        "event_seq": event_seq,
        "anchor": anchor,
        "linked_tool_call_id": linked_tool_call_id,
        "data": data,
    }


def make_board_state(*, status="PLAYING", tags=None, units=None, turn=1, grid_hp=3):
    terrain = [
        ["water" if (x == 2 and y == 3) else "plain" for y in range(6)]
        for x in range(6)
    ]
    return {
        "level_id": "synthetic_level",
        "level_name": "Synthetic Level",
        "turn": turn,
        "max_turns": 3,
        "grid_hp": grid_hp,
        "grid_hp_max": 3,
        "status": status,
        "tags": list(tags or []),
        "units": list(units or []),
        "terrain": terrain,
    }


def make_unit(unit_id="mech_a", side="mech", kind="mech_a", hp=3, x=0, y=0, intent=None):
    return {
        "id": unit_id,
        "side": side,
        "kind": kind,
        "hp": hp,
        "max_hp": 3 if side == "mech" else 2,
        "pos": {"x": x, "y": y},
        "acted": False,
        "intent": intent,
    }


def assistant_data(call_id="call_status", command="itb status --json", *, thinking="consider the board", text="checking status"):
    return {
        "role": "assistant",
        "thinking": thinking,
        "text": text,
        "tool_calls": [
            {"id": call_id, "name": "bash", "arguments": {"command": command}}
        ],
        "model": "test-model",
        "provider": "test-provider",
        "stop_reason": "toolUse",
        "usage": {"input": 10, "output": 5},
        "pi_line_no": 1,
        "entry_id": "e1",
        "parent_id": "p0",
    }


def tool_result_data(state, *, call_id="call_status", command="itb status --json", output=None, is_error=False):
    if output is None:
        output = json.dumps({"ok": True, "event_seq": 0, "state": state, "text": "[event_seq=0]"})
    return {
        "role": "toolResult",
        "tool_call_id": call_id,
        "tool_name": "bash",
        "is_error": is_error,
        "output": output,
        "anchors": [],
        "pi_line_no": 2,
        "entry_id": "e2",
        "parent_id": "e1",
        "tool_call": {"name": "bash", "arguments": {"command": command}},
    }


def engine_data(state, *, seq=1, event_type="act", with_snapshot=True, thoughts="test thought"):
    data = {
        "event_seq": seq,
        "ts_ms": 2_000 + seq,
        "event_type": event_type,
        "payload": {
            "unit_id": "mech_a",
            "move": {"x": 1, "y": 0},
            "attack": {"x": 2, "y": 0},
            "diff": {
                "grid_hp_before": 3,
                "grid_hp_after": 3,
                "damage": [],
                "deaths": [],
                "displacements": [],
                "threat_building_before": 0,
                "threat_building_after": 0,
                "threat_ids_before": [],
                "threat_ids_after": [],
                "tags": [],
            },
            "new_tags": [],
            "thought": thoughts,
        },
        "tags": [],
        "linked_tool_call": {
            "name": "bash",
            "arguments": {"command": "itb act mech_a --move 1,0 --attack 2,0"},
        },
    }
    if with_snapshot:
        data["board_snapshot"] = state
    return data


def write_jsonl(path: Path, records) -> None:
    lines = "".join(json.dumps(record, ensure_ascii=False) + "\n" for record in records)
    path.write_text(lines, encoding="utf-8")


def reject_json_constant(value):
    raise ValueError(f"non-standard JSON constant: {value}")


def extract_embedded_payload(html_text):
    match = DATA_SCRIPT_RE.search(html_text)
    if not match:
        raise AssertionError("embedded replay data script not found")
    return json.loads(match.group(1), parse_constant=reject_json_constant)


def extract_title(html_text):
    match = TITLE_RE.search(html_text)
    if not match:
        raise AssertionError("title element not found")
    return match.group(1)


def extract_json_script(html_text, script_id):
    pattern = re.compile(
        r'<script id="' + re.escape(script_id) + r'" type="application/json">(.*?)</script>',
        re.DOTALL,
    )
    match = pattern.search(html_text)
    if not match:
        raise AssertionError(f"embedded {script_id} script not found")
    return json.loads(match.group(1), parse_constant=reject_json_constant)


def run_cli(argv):
    stdout = io.StringIO()
    stderr = io.StringIO()
    with contextlib.redirect_stdout(stdout), contextlib.redirect_stderr(stderr):
        code = render_replay.main(argv)
    return code, stdout.getvalue(), stderr.getvalue()


class FixturePayloadTests(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.records = load_fixture_records()
        cls.payload = render_replay.build_player_payload(
            cls.records, title="01_water_kill · demo-local-model"
        )

    def test_fixture_records_and_frame_counts(self):
        self.assertEqual(len(self.records), 19)
        self.assertEqual(self.payload["schema_version"], 1)
        self.assertEqual(len(self.payload["frames"]), 17)
        self.assertEqual(len(self.payload["boards"]), 3)
        self.assertEqual(len(self.payload["contexts"]), 6)
        self.assertEqual(self.payload["title"], "01_water_kill · demo-local-model")

    def test_overview_matches_final_score(self):
        overview = self.payload["overview"]
        self.assertEqual(overview["level_id"], "01_water_kill")
        self.assertEqual(overview["level_name"], "Water Kill")
        self.assertEqual(overview["model_name"], "demo-local-model")
        self.assertEqual(overview["seed"], 7)
        self.assertEqual(overview["status"], "WIN")
        self.assertTrue(overview["win"])
        self.assertEqual(overview["grid_hp"], 3)
        self.assertEqual(overview["grid_hp_max"], 3)
        self.assertEqual(overview["mechs_alive"], 2)
        self.assertEqual(overview["mechs_total"], 2)
        self.assertEqual(overview["enemies_alive"], 0)
        self.assertEqual(overview["tags"], ["WATER_KILL"])
        self.assertEqual(overview["sim_calls"], 1)
        self.assertEqual(overview["illegal_calls"], 1)
        self.assertEqual(overview["turns_used"], 1)
        self.assertEqual(overview["max_turns"], 1)
        self.assertEqual(overview["total_score"], 148)
        self.assertTrue(overview["score_available"])
        self.assertEqual(overview["engine_events"], 4)
        self.assertEqual(overview["pi_entries"], 13)
        self.assertEqual(overview["clock_offset_ms"], 0)
        self.assertIsNone(overview["duration_s"])
        self.assertFalse(overview["l3_triggered"])

    def test_board_timeline_and_backfill(self):
        frames = self.payload["frames"]
        boards = self.payload["boards"]
        self.assertEqual([frame["board_index"] for frame in frames], [0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1, 1, 1, 2, 2, 2])
        self.assertEqual([frame["board_changed"] for frame in frames], [False] * 11 + [True, False, False, True, False, False])
        self.assertEqual([board["origin"] for board in boards], ["status", "event", "event"])
        self.assertEqual([board["frame"] for board in boards], [4, 12, 15])
        self.assertEqual(boards[0]["state"]["status"], "PLAYING")
        self.assertEqual(boards[1]["state"]["status"], "PLAYING")
        self.assertEqual(boards[2]["state"]["status"], "WIN")
        initial_ids = [unit["id"] for unit in boards[0]["state"]["units"]]
        act_ids = [unit["id"] for unit in boards[1]["state"]["units"]]
        self.assertIn("bug_1", initial_ids)
        self.assertNotIn("bug_1", act_ids)
        self.assertEqual(frames[11]["board_changed"], True)
        self.assertEqual(frames[14]["board_changed"], True)
        self.assertEqual(frames[8]["board_changed"], False)

    def test_sim_and_error_frames_reuse_previous_board(self):
        frames = self.payload["frames"]
        sim_frame = frames[5]
        error_frame = frames[8]
        self.assertEqual(sim_frame["kind"], "engine_sim")
        self.assertEqual(sim_frame["board_index"], 0)
        self.assertFalse(sim_frame["board_changed"])
        self.assertEqual(sim_frame["engine"]["payload"]["unit_id"], "mech_a")
        self.assertEqual(error_frame["kind"], "engine_error")
        self.assertEqual(error_frame["board_index"], 0)
        self.assertFalse(error_frame["board_changed"])
        self.assertNotIn("board_snapshot", frames[11]["engine"])
        self.assertNotIn("board_snapshot", frames[14]["engine"])

    def test_frame_labels_and_subtitles(self):
        frames = self.payload["frames"]
        self.assertEqual(frames[0]["label"], "Session started")
        self.assertEqual(frames[1]["label"], "User prompt")
        self.assertEqual(frames[2]["label"], "Model response")
        self.assertEqual(frames[3]["label"], "Tool result · bash")
        self.assertEqual(frames[5]["label"], "SIM · mech_a")
        self.assertEqual(frames[5]["subtitle"], "move (2,1), attack (2,2)")
        self.assertEqual(frames[8]["label"], "ERROR · act")
        self.assertIn("out of move range", frames[8]["subtitle"])
        self.assertEqual(frames[11]["label"], "ACT · mech_a")
        self.assertEqual(frames[14]["label"], "END · turn")
        self.assertEqual(frames[14]["subtitle"], "outcome WIN")
        self.assertEqual(frames[16]["label"], "Model response")

    def test_contexts_link_engine_and_tool_result_frames(self):
        frames = self.payload["frames"]
        contexts = self.payload["contexts"]
        self.assertEqual([context["frame"] for context in contexts], [3, 5, 8, 11, 14, 17])
        self.assertEqual([frame["agent_context_index"] for frame in frames], [None, None, 0, 0, 1, 1, 1, 2, 2, 2, 3, 3, 3, 4, 4, 4, 5])
        for frame_index, expected_context in ((5, 1), (8, 2), (11, 3), (14, 4)):
            frame = frames[frame_index]
            context = contexts[expected_context]
            call_ids = [call["id"] for call in context["tool_calls"]]
            self.assertEqual(frame["agent_context_index"], expected_context)
            self.assertIn(frame["linked_tool_call_id"], call_ids)
            self.assertIsInstance(frame["linked_tool_call"], dict)
            self.assertEqual(frame["linked_tool_call"]["name"], "bash")
        for frame_index, expected_context in ((3, 0), (6, 1), (9, 2), (12, 3), (15, 4)):
            frame = frames[frame_index]
            self.assertEqual(frame["kind"], "tool_result")
            self.assertEqual(frame["agent_context_index"], expected_context)
            self.assertIsInstance(frame["linked_tool_call"], dict)
        self.assertEqual(contexts[5]["tool_calls"], [])
        self.assertEqual(contexts[5]["model"], "demo-local-model")

    def test_meta_paths_and_session_cwd_are_removed(self):
        self.assertNotIn("engine_events_path", self.payload["meta"])
        self.assertNotIn("pi_session_path", self.payload["meta"])
        self.assertNotIn("cwd", self.payload["frames"][0]["pi"])
        self.assertEqual(self.payload["frames"][0]["pi"]["session_id"], "m001")
        dump = json.dumps(self.payload, ensure_ascii=False)
        for needle in ("engine_events_path", "pi_session_path", "cwd", "/home/", ".scratch"):
            self.assertNotIn(needle, dump)
        self.assertNotIn("parse_errors", self.payload["summary"])
        self.assertNotIn("parse_error_count", self.payload["summary"])

    def test_fixture_payload_does_not_mutate_records(self):
        records = load_fixture_records()
        snapshot = copy.deepcopy(records)
        render_replay.build_player_payload(records, title="x")
        self.assertEqual(records, snapshot)


class SyntheticPayloadTests(unittest.TestCase):
    def test_initial_board_extracted_from_status_json_and_backfilled(self):
        state = make_board_state(tags=["WATER_KILL"], units=[make_unit()])
        records = [
            make_record("pi", "assistant", assistant_data(), replay_seq=1),
            make_record("pi", "tool_result", tool_result_data(state), replay_seq=2, event_seq=0, anchor="[event_seq=0]"),
        ]
        payload = render_replay.build_player_payload(records)
        frames = payload["frames"]
        self.assertEqual(len(payload["boards"]), 1)
        board = payload["boards"][0]
        self.assertEqual(board["origin"], "status")
        self.assertEqual(board["state"], state)
        self.assertEqual(frames[0]["board_index"], 0)
        self.assertFalse(frames[0]["board_changed"])
        self.assertEqual(frames[1]["board_index"], 0)
        self.assertEqual(frames[0]["agent_context_index"], 0)
        self.assertEqual(frames[1]["agent_context_index"], 0)
        self.assertEqual(frames[1]["linked_tool_call"]["name"], "bash")
        overview = payload["overview"]
        self.assertFalse(overview["score_available"])
        self.assertIsNone(overview["total_score"])
        self.assertEqual(overview["status"], "PLAYING")
        self.assertEqual(overview["grid_hp"], 3)
        self.assertEqual(overview["tags"], ["WATER_KILL"])
        self.assertEqual(overview["mechs_alive"], 1)
        self.assertEqual(overview["enemies_alive"], 0)

    def test_initial_board_extraction_rejects_invalid_status_output(self):
        state = make_board_state()
        variants = [
            ("itb status", "not a valid status output"),
            (
                "itb status",
                "[TURN 1/1 | GRID_HP: 3/3 | STATUS: PLAYING]\nTERRAIN: none\nMECHS:\n- broken line\nENEMIES (resolve in order):\n- none\n[event_seq=0]",
            ),
            ("itb status --json", "not-json"),
            ("itb status --json", json.dumps({"ok": False, "state": state})),
            ("itb status --json", json.dumps({"ok": True, "state": {"terrain": "bad", "units": []}})),
            ("itb status --json", json.dumps({"ok": True, "state": {"terrain": [["plain"] * 6], "units": []}})),
            ("itb status --json", '{"ok": true, "state": NaN}'),
            ("itb status --json", json.dumps([1, 2, 3])),
        ]
        for command, output in variants:
            with self.subTest(command=command, output=str(output)[:40]):
                records = [
                    make_record("pi", "assistant", assistant_data(command=command)),
                    make_record("pi", "tool_result", tool_result_data(state, command=command, output=output)),
                ]
                payload = render_replay.build_player_payload(records)
                self.assertEqual(payload["boards"], [])
                self.assertIsNone(payload["frames"][0]["board_index"])
                self.assertIsNone(payload["frames"][1]["board_index"])
                self.assertEqual(payload["overview"]["status"], "UNKNOWN")
                self.assertFalse(payload["overview"]["score_available"])

    def test_compact_status_provides_initial_board_and_backfill(self):
        records = [
            make_record("pi", "assistant", assistant_data(command="itb status"), replay_seq=1),
            make_record(
                "pi",
                "tool_result",
                tool_result_data(None, command="itb status", output=COMPACT_STATUS_LEVEL_02),
                replay_seq=2,
                event_seq=0,
                anchor="[event_seq=0]",
            ),
        ]
        payload = render_replay.build_player_payload(records)
        self.assertEqual(len(payload["boards"]), 1)
        board = payload["boards"][0]
        self.assertEqual(board["origin"], "status")
        state = board["state"]
        self.assertEqual(
            (state["turn"], state["max_turns"], state["grid_hp"], state["grid_hp_max"], state["status"]),
            (1, 1, 3, 3, "PLAYING"),
        )
        self.assertEqual(state["tags"], [])
        terrain = state["terrain"]
        buildings = [
            (x, y)
            for x in range(6)
            for y in range(6)
            if terrain[x][y] == "building"
        ]
        self.assertEqual(buildings, [(1, 1), (1, 2)])
        self.assertTrue(
            all(
                terrain[x][y] == "plain"
                for x in range(6)
                for y in range(6)
                if (x, y) not in buildings
            )
        )
        units = {unit["id"]: unit for unit in state["units"]}
        self.assertEqual(set(units), {"mech_a", "mech_b", "bug_1", "bug_2"})
        self.assertEqual(
            units["mech_a"],
            {
                "id": "mech_a",
                "side": "mech",
                "kind": "mech_a",
                "hp": 3,
                "max_hp": 3,
                "pos": {"x": 5, "y": 5},
                "acted": False,
                "intent": None,
            },
        )
        self.assertEqual(units["mech_b"]["kind"], "mech_b")
        self.assertEqual(units["mech_b"]["pos"], {"x": 2, "y": 5})
        self.assertEqual((units["bug_2"]["hp"], units["bug_2"]["max_hp"]), (3, 3))
        self.assertEqual(units["bug_2"]["pos"], {"x": 1, "y": 3})
        self.assertEqual(
            units["bug_2"]["intent"],
            {"order": 1, "kind": "projectile", "damage": 2, "dir": "east"},
        )
        self.assertEqual((units["bug_1"]["hp"], units["bug_1"]["max_hp"]), (2, 2))
        self.assertEqual(
            units["bug_1"]["intent"],
            {"order": 2, "kind": "melee", "damage": 1, "dir": "west"},
        )
        self.assertEqual(payload["frames"][0]["board_index"], 0)
        self.assertEqual(payload["frames"][1]["board_index"], 0)
        self.assertEqual(payload["frames"][1]["agent_context_index"], 0)
        overview = payload["overview"]
        self.assertEqual(overview["status"], "PLAYING")
        self.assertEqual(overview["mechs_alive"], 2)
        self.assertEqual(overview["enemies_alive"], 2)
        self.assertFalse(overview["score_available"])

    def test_compact_status_parses_damaged_acted_and_intentless_enemy(self):
        state = render_replay._parse_compact_status(COMPACT_STATUS_MIXED)
        self.assertIsNotNone(state)
        self.assertEqual(
            (state["turn"], state["max_turns"], state["grid_hp"], state["grid_hp_max"], state["status"]),
            (2, 3, 2, 3, "PLAYING"),
        )
        terrain = state["terrain"]
        self.assertEqual(terrain[0][0], "water")
        self.assertEqual(terrain[5][5], "mountain")
        self.assertEqual(terrain[1][1], "building")
        units = {unit["id"]: unit for unit in state["units"]}
        mech_a = units["mech_a"]
        self.assertEqual((mech_a["hp"], mech_a["max_hp"], mech_a["acted"]), (2, 3, True))
        mech_b = units["mech_b"]
        self.assertEqual((mech_b["hp"], mech_b["max_hp"], mech_b["acted"]), (2, 2, False))
        bug_1 = units["bug_1"]
        self.assertEqual((bug_1["hp"], bug_1["max_hp"]), (2, 3))
        self.assertEqual(
            bug_1["intent"],
            {"order": 1, "kind": "projectile", "damage": 2, "dir": "north"},
        )
        bug_2 = units["bug_2"]
        self.assertEqual((bug_2["hp"], bug_2["max_hp"]), (1, 2))
        self.assertIsNone(bug_2["intent"])

    def test_compact_status_empty_sections_and_rejections(self):
        state = render_replay._parse_compact_status(COMPACT_STATUS_EMPTY)
        self.assertIsNotNone(state)
        self.assertEqual(state["units"], [])
        self.assertEqual(state["status"], "CIRCUIT_BROKEN")
        self.assertEqual((state["grid_hp"], state["grid_hp_max"]), (0, 3))
        self.assertEqual(state["terrain"], [["plain"] * 6 for _ in range(6)])
        invalid_outputs = [
            "",
            "not a status",
            COMPACT_STATUS_EMPTY.replace("MECHS:", "MEXX:"),
            COMPACT_STATUS_EMPTY.replace("TERRAIN: none", "TERRAIN: Swamp=(0,0)"),
            COMPACT_STATUS_EMPTY.replace("TERRAIN: none", "TERRAIN: Water=(9,0)"),
            COMPACT_STATUS_EMPTY.replace("[event_seq=3]", "junk"),
            COMPACT_STATUS_MIXED.replace("HP=2/3", "HP=4/3"),
            COMPACT_STATUS_MIXED.replace("HP=2/3", "HP=" + "9" * 5000 + "/3"),
            COMPACT_STATUS_MIXED.replace("1. bug_1", "bug_1"),
            COMPACT_STATUS_MIXED.replace("ENEMIES (resolve in order):", "ENEMY:"),
        ]
        for output in invalid_outputs:
            with self.subTest(output=output[:60]):
                self.assertIsNone(render_replay._parse_compact_status(output))

    def test_engine_board_snapshot_creates_event_board(self):
        state = make_board_state(tags=["BODY_BLOCK"], units=[make_unit()], turn=2)
        meta = make_record(
            "meta",
            "replay_meta",
            {
                "schema_version": 1,
                "engine_events_path": "/abs/engine_events.jsonl",
                "pi_session_path": "/abs/pi_session.jsonl",
                "level_id": "synthetic_level",
                "model_name": "meta-model",
                "seed": 11,
            },
        )
        engine = make_record("engine", "engine_act", engine_data(state), event_seq=1, anchor="[event_seq=1]")
        payload = render_replay.build_player_payload([meta, engine], title="  Synthetic  ")
        self.assertEqual(payload["title"], "Synthetic")
        self.assertEqual(payload["meta"]["level_id"], "synthetic_level")
        self.assertNotIn("engine_events_path", payload["meta"])
        self.assertNotIn("pi_session_path", payload["meta"])
        frames = payload["frames"]
        self.assertEqual(len(frames), 1)
        frame = frames[0]
        self.assertEqual(frame["board_index"], 0)
        self.assertTrue(frame["board_changed"])
        self.assertNotIn("board_snapshot", frame["engine"])
        self.assertEqual(payload["boards"][0]["origin"], "event")
        self.assertEqual(payload["boards"][0]["event_seq"], 1)
        self.assertEqual(payload["boards"][0]["state"], state)
        overview = payload["overview"]
        self.assertEqual(overview["level_id"], "synthetic_level")
        self.assertEqual(overview["level_name"], "Synthetic Level")
        self.assertEqual(overview["model_name"], "meta-model")
        self.assertEqual(overview["seed"], 11)
        self.assertEqual(overview["status"], "PLAYING")
        self.assertEqual(overview["grid_hp"], 3)
        self.assertEqual(overview["tags"], ["BODY_BLOCK"])
        self.assertEqual(overview["engine_events"], 1)
        self.assertEqual(overview["pi_entries"], 0)
        self.assertFalse(overview["score_available"])
        self.assertIsNone(overview["total_score"])

    def test_sim_without_any_board_degrades_to_no_board(self):
        engine = make_record(
            "engine",
            "engine_sim",
            engine_data(make_board_state(), event_type="sim", with_snapshot=False),
            event_seq=1,
        )
        payload = render_replay.build_player_payload([engine])
        self.assertEqual(payload["boards"], [])
        self.assertIsNone(payload["frames"][0]["board_index"])
        self.assertFalse(payload["frames"][0]["board_changed"])
        self.assertEqual(payload["overview"]["sim_calls"], 1)
        self.assertEqual(payload["overview"]["illegal_calls"], 0)
        self.assertEqual(payload["overview"]["engine_events"], 1)
        self.assertEqual(payload["overview"]["status"], "UNKNOWN")

    def test_malformed_board_snapshot_is_ignored(self):
        engine = make_record(
            "engine",
            "engine_act",
            engine_data({"terrain": "bad", "units": []}),
            event_seq=1,
        )
        payload = render_replay.build_player_payload([engine])
        self.assertEqual(payload["boards"], [])
        self.assertIsNone(payload["frames"][0]["board_index"])
        self.assertFalse(payload["frames"][0]["board_changed"])
        self.assertNotIn("board_snapshot", payload["frames"][0]["engine"])

    def test_initial_status_ignored_when_engine_board_exists(self):
        state = make_board_state()
        records = [
            make_record("engine", "engine_act", engine_data(state), event_seq=1),
            make_record("pi", "tool_result", tool_result_data(make_board_state(grid_hp=1)), event_seq=1),
        ]
        payload = render_replay.build_player_payload(records)
        self.assertEqual(len(payload["boards"]), 1)
        self.assertEqual(payload["boards"][0]["origin"], "event")
        self.assertEqual(payload["boards"][0]["state"]["grid_hp"], 3)
        self.assertEqual(payload["frames"][1]["board_index"], 0)
        self.assertFalse(payload["frames"][1]["board_changed"])

    def test_summary_parse_errors_are_stripped_and_counted(self):
        summary = {
            "engine_events": 1,
            "pi_entries": 1,
            "parse_errors": [{"line": 3, "error": "bad json"}, {"line": 4, "error": "expected object"}],
            "score": {
                "status": "WIN",
                "tags": ["CLEAN_HANDS"],
                "total_score": 150,
                "win": True,
            },
        }
        records = [
            make_record("engine", "engine_act", engine_data(make_board_state(), with_snapshot=False), event_seq=1),
            make_record("summary", "replay_summary", summary, event_seq=1),
        ]
        payload = render_replay.build_player_payload(records)
        self.assertNotIn("parse_errors", payload["summary"])
        self.assertEqual(payload["summary"]["parse_error_count"], 2)
        self.assertEqual(payload["overview"]["status"], "WIN")
        self.assertEqual(payload["overview"]["tags"], ["CLEAN_HANDS"])
        self.assertEqual(payload["overview"]["total_score"], 150)
        self.assertTrue(payload["overview"]["score_available"])

    def test_summary_without_score_keeps_board_fallback(self):
        state = make_board_state(status="WIN", tags=["WATER_KILL", "CLEAN_HANDS"])
        records = [
            make_record("engine", "engine_act", engine_data(state), event_seq=1),
            make_record("summary", "replay_summary", {"parse_errors": []}, event_seq=1),
        ]
        payload = render_replay.build_player_payload(records)
        self.assertNotIn("parse_errors", payload["summary"])
        self.assertNotIn("parse_error_count", payload["summary"])
        overview = payload["overview"]
        self.assertEqual(overview["status"], "WIN")
        self.assertTrue(overview["win"])
        self.assertEqual(overview["tags"], ["WATER_KILL", "CLEAN_HANDS"])
        self.assertFalse(overview["score_available"])
        self.assertIsNone(overview["total_score"])
        self.assertEqual(overview["turns_used"], 1)
        self.assertEqual(overview["max_turns"], 3)

    def test_context_falls_back_to_last_assistant_when_call_id_unknown(self):
        engine = make_record(
            "engine",
            "engine_act",
            engine_data(make_board_state()),
            event_seq=1,
            linked_tool_call_id="missing_call",
        )
        records = [
            make_record("pi", "assistant", assistant_data(call_id="call_real"), replay_seq=1),
            engine,
        ]
        payload = render_replay.build_player_payload(records)
        self.assertEqual(payload["frames"][1]["agent_context_index"], 0)
        self.assertEqual(payload["frames"][1]["linked_tool_call_id"], "missing_call")

    def test_empty_or_invalid_records_are_rejected(self):
        for records in (
            [],
            {"stream": "meta"},
            [{"stream": "meta", "kind": "replay_meta", "data": {}}],
            [{"stream": "summary", "kind": "replay_summary", "data": {}}],
            ["not-a-record", 3, None],
        ):
            with self.subTest(records=records):
                with self.assertRaises(render_replay.ReplayRenderError):
                    render_replay.build_player_payload(records)

    def test_title_defaults_and_whitespace(self):
        assistant = make_record("pi", "assistant", assistant_data())
        self.assertEqual(render_replay.build_player_payload([assistant])["title"], "ITB Replay")
        self.assertEqual(render_replay.build_player_payload([assistant], title="   ")["title"], "ITB Replay")
        self.assertEqual(render_replay.build_player_payload([assistant], title="  Named  ")["title"], "Named")


class RenderHtmlTests(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.records = load_fixture_records()
        cls.payload = render_replay.build_player_payload(cls.records, title="01_water_kill · demo-local-model")
        cls.html = render_replay.render_player_html(cls.payload)

    def test_rendered_html_is_self_contained_and_has_no_placeholders(self):
        for token in PLACEHOLDER_TOKENS:
            self.assertNotIn(token, self.html)
        self.assertTrue(self.html.startswith("<!doctype html>"))
        self.assertIn("<style>", self.html)
        self.assertIn("--accent: #5ce1d0", self.html)
        self.assertIn("window.__ITB_REPLAY__", self.html)
        self.assertIn('<script id="replay-data" type="application/json">', self.html)
        self.assertIsNone(EXTERNAL_ASSET_RE.search(self.html))
        self.assertNotIn("<link", self.html)
        for suffix in ("replay_player.html", "replay_player.css", "replay_player.js"):
            asset_text = (render_replay.DEFAULT_TEMPLATE.parent / suffix).read_text(encoding="utf-8")
            self.assertNotIn("http://", asset_text)
            self.assertNotIn("https://", asset_text)
            self.assertNotIn("fetch(", asset_text)
            self.assertNotIn("XMLHttpRequest", asset_text)

    def test_embedded_payload_round_trips(self):
        self.assertEqual(extract_embedded_payload(self.html), self.payload)
        self.assertEqual(extract_title(self.html), "01_water_kill · demo-local-model")
        self.assertEqual(self.html.count("</script>"), 5)

    def test_title_is_html_escaped(self):
        malicious_title = '<script>alert("x") & "quoted"</script>'
        payload = render_replay.build_player_payload(self.records, title=malicious_title)
        html_text = render_replay.render_player_html(payload)
        self.assertNotIn('<title><script>', html_text)
        self.assertEqual(
            extract_title(html_text),
            "&lt;script&gt;alert(&quot;x&quot;) &amp; &quot;quoted&quot;&lt;/script&gt;",
        )
        self.assertEqual(extract_embedded_payload(html_text)["title"], malicious_title)
        self.assertEqual(html_text.count("</script>"), 5)

    def test_embedded_json_cannot_break_out_of_script(self):
        record = make_record(
            "pi",
            "assistant",
            assistant_data(thinking="</script><script>window.__pwned = 1</script>", text="a\u2028b"),
        )
        payload = render_replay.build_player_payload([record], title="</script><script>alert(1)</script>")
        html_text = render_replay.render_player_html(payload)
        self.assertEqual(html_text.count("</script>"), 5)
        self.assertNotIn("<script>window.__pwned", html_text)
        self.assertNotIn("\u2028", html_text)
        self.assertIn("\\u2028", html_text)
        self.assertIn("\\u003c/script\\u003e", html_text)
        self.assertEqual(extract_embedded_payload(html_text), payload)

    def test_single_pass_replacement_does_not_expand_title_tokens(self):
        payload = render_replay.build_player_payload(self.records, title="__ITB_REPLAY_DATA__")
        html_text = render_replay.render_player_html(payload)
        self.assertEqual(extract_title(html_text), "__ITB_REPLAY_DATA__")
        self.assertEqual(extract_embedded_payload(html_text)["title"], "__ITB_REPLAY_DATA__")

    def test_non_finite_payload_values_are_rejected(self):
        record = make_record("pi", "user", {"role": "user", "text": float("nan")})
        payload = render_replay.build_player_payload([record])
        with self.assertRaises(render_replay.ReplayRenderError):
            render_replay.render_player_html(payload)

    def test_fixture_html_contains_no_host_paths(self):
        for needle in ("/home/", ".scratch", "/abs/"):
            self.assertNotIn(needle, self.html)

    def test_missing_template_or_assets_raise_render_error(self):
        with tempfile.TemporaryDirectory() as tmp:
            tmp_path = Path(tmp)
            missing = tmp_path / "missing.html"
            with self.assertRaises(render_replay.ReplayRenderError):
                render_replay.render_player_html(self.payload, template_path=missing)
            template = tmp_path / "only.html"
            template.write_text("<title>__ITB_REPLAY_TITLE__</title>", encoding="utf-8")
            with self.assertRaises(render_replay.ReplayRenderError):
                render_replay.render_player_html(self.payload, template_path=template)
            template.write_text("<html><body>no placeholders</body></html>", encoding="utf-8")
            (tmp_path / "only.css").write_text("", encoding="utf-8")
            (tmp_path / "only.js").write_text("", encoding="utf-8")
            with self.assertRaises(render_replay.ReplayRenderError):
                render_replay.render_player_html(self.payload, template_path=template)

    def test_embedded_offline_runtime_assets_and_demos(self):
        assets = extract_json_script(self.html, "voxel-assets")
        self.assertEqual(set(assets), set(render_replay.REQUIRED_VOXEL_ASSETS))
        for key, model in assets.items():
            self.assertIsInstance(model["size"], list, key)
            self.assertEqual(len(model["size"]), 3, key)
            self.assertTrue(model["voxels"], key)
            self.assertTrue(all(isinstance(voxel, list) and len(voxel) >= 4 for voxel in model["voxels"]), key)
        demos = extract_json_script(self.html, "demo-data")
        self.assertEqual(demos["schema_version"], 1)
        self.assertEqual(
            [scenario["id"] for scenario in demos["scenarios"]],
            [
                "01_water_kill",
                "02_friendly_fire",
                "03_artillery_split",
                "04_body_block",
                "05_chain_combo",
            ],
        )
        for scenario in demos["scenarios"]:
            payload = scenario["payload"]
            self.assertTrue(scenario["title"].endswith("· 演示回放"))
            self.assertGreaterEqual(len(payload["frames"]), 3)
            self.assertGreaterEqual(len(payload["boards"]), 3)
            self.assertEqual(payload["overview"]["level_id"], scenario["id"])
            self.assertEqual(payload["overview"]["status"], "WIN")
        self.assertIn("Copyright 2010-2021 Three.js Authors", self.html)
        self.assertIn("THREE.InstancedMesh", self.html)

    def test_single_file_contains_five_inline_script_blocks(self):
        script_ids = re.findall(r'<script(?: id="([^"]+)")?[^>]*>', self.html)
        self.assertEqual(len(script_ids), 5)
        self.assertEqual(script_ids[:4], ["replay-data", "demo-data", "voxel-assets", ""])
        self.assertEqual(self.html.count("</script>"), 5)

    def test_invalid_offline_assets_demos_and_three_are_rejected(self):
        with tempfile.TemporaryDirectory() as tmp:
            tmp_path = Path(tmp)
            bad_assets = tmp_path / "bad_assets.json"
            bad_assets.write_text('{"mech_a": {"size": [1, 1, 1], "voxels": [[0, 0, 0, 1]]}}', encoding="utf-8")
            with self.assertRaisesRegex(render_replay.ReplayRenderError, "missing models"):
                render_replay.render_player_html(self.payload, assets_path=bad_assets)
            with self.assertRaisesRegex(render_replay.ReplayRenderError, "not found"):
                render_replay.render_player_html(self.payload, assets_path=tmp_path / "absent.json")
            malformed_assets = tmp_path / "malformed_assets.json"
            malformed_assets.write_text("{", encoding="utf-8")
            with self.assertRaisesRegex(render_replay.ReplayRenderError, "not valid JSON"):
                render_replay.render_player_html(self.payload, assets_path=malformed_assets)
            empty_demos = tmp_path / "empty_demos.json"
            empty_demos.write_text('{"scenarios": []}', encoding="utf-8")
            with self.assertRaisesRegex(render_replay.ReplayRenderError, "missing scenarios"):
                render_replay.render_player_html(self.payload, demos_path=empty_demos)
            unplayable = tmp_path / "unplayable_demos.json"
            unplayable.write_text(
                '{"scenarios": [{"id": "x", "title": "X", "payload": {"frames": []}}]}',
                encoding="utf-8",
            )
            with self.assertRaisesRegex(render_replay.ReplayRenderError, "no playable frames"):
                render_replay.render_player_html(self.payload, demos_path=unplayable)
            empty_three = tmp_path / "empty_three.js"
            empty_three.write_text("   ", encoding="utf-8")
            with self.assertRaisesRegex(render_replay.ReplayRenderError, "empty or invalid"):
                render_replay.render_player_html(self.payload, three_path=empty_three)
            closing_three = tmp_path / "closing_three.js"
            closing_three.write_text("var THREE = {}; </script><script>alert(1)</script>", encoding="utf-8")
            with self.assertRaisesRegex(render_replay.ReplayRenderError, "closing script tag"):
                render_replay.render_player_html(self.payload, three_path=closing_three)

    def test_demo_titles_cannot_break_out_of_script(self):
        with tempfile.TemporaryDirectory() as tmp:
            demos = Path(tmp) / "demos.json"
            demos.write_text(
                json.dumps(
                    {
                        "schema_version": 1,
                        "scenarios": [
                            {
                                "id": "x",
                                "title": "</script><script>window.__pwned = 1</script>",
                                "payload": {"schema_version": 1, "title": "x", "frames": [{"stream": "pi"}]},
                            }
                        ],
                    },
                    ensure_ascii=False,
                ),
                encoding="utf-8",
            )
            html_text = render_replay.render_player_html(self.payload, demos_path=demos)
            self.assertEqual(html_text.count("</script>"), 5)
            self.assertNotIn("</script><script>window.__pwned", html_text)
            embedded = extract_json_script(html_text, "demo-data")
            self.assertEqual(embedded["scenarios"][0]["title"], "</script><script>window.__pwned = 1</script>")

    def test_custom_template_inlines_sibling_css_and_js(self):
        with tempfile.TemporaryDirectory() as tmp:
            tmp_path = Path(tmp)
            template = tmp_path / "custom.html"
            template.write_text(
                "<html><head><title>__ITB_REPLAY_TITLE__</title><style>__ITB_REPLAY_CSS__</style></head>"
                "<body><script id=\"replay-data\" type=\"application/json\">__ITB_REPLAY_DATA__</script>"
                "<script>__ITB_REPLAY_JS__</script></body></html>",
                encoding="utf-8",
            )
            (tmp_path / "custom.css").write_text("body{color:red}", encoding="utf-8")
            (tmp_path / "custom.js").write_text("window.__CUSTOM_REPLAY__=1;", encoding="utf-8")
            html_text = render_replay.render_player_html(
                self.payload,
                template_path=template,
                assets_path=tmp_path / "missing_assets.json",
                demos_path=tmp_path / "missing_demos.json",
                three_path=tmp_path / "missing_three.js",
            )
            self.assertIn("body{color:red}", html_text)
            self.assertIn("window.__CUSTOM_REPLAY__=1;", html_text)
            self.assertEqual(extract_embedded_payload(html_text), self.payload)
            self.assertEqual(extract_title(html_text), self.payload["title"])

    def test_write_player_html_uses_custom_offline_bundles(self):
        with tempfile.TemporaryDirectory() as tmp:
            tmp_path = Path(tmp)
            template = tmp_path / "offline.html"
            template.write_text(
                '<html><head><title>__ITB_REPLAY_TITLE__</title><style>__ITB_REPLAY_CSS__</style></head>'
                '<body><script id="replay-data" type="application/json">__ITB_REPLAY_DATA__</script>'
                '<script id="demo-data" type="application/json">__ITB_REPLAY_DEMOS__</script>'
                '<script id="voxel-assets" type="application/json">__ITB_REPLAY_ASSETS__</script>'
                '<script>__ITB_REPLAY_THREE__</script><script>__ITB_REPLAY_JS__</script></body></html>',
                encoding="utf-8",
            )
            (tmp_path / "offline.css").write_text("body{color:blue}", encoding="utf-8")
            (tmp_path / "offline.js").write_text("window.__CUSTOM_OFFLINE__=1;", encoding="utf-8")
            assets = {
                key: {"size": [1, 1, 1], "voxels": [[0, 0, 0, 1]]}
                for key in render_replay.REQUIRED_VOXEL_ASSETS
            }
            assets_path = tmp_path / "assets.json"
            assets_path.write_text(json.dumps(assets), encoding="utf-8")
            demos_path = tmp_path / "demos.json"
            demos_path.write_text(
                json.dumps(
                    {
                        "schema_version": 1,
                        "scenarios": [
                            {
                                "id": "custom_level",
                                "title": "Custom Level · 演示回放",
                                "payload": {"schema_version": 1, "title": "custom", "frames": [{"stream": "pi"}]},
                            }
                        ],
                    }
                ),
                encoding="utf-8",
            )
            three_path = tmp_path / "three.js"
            three_path.write_text("window.THREE = { InstancedMesh: function () {} };", encoding="utf-8")
            output = tmp_path / "out" / "custom.html"
            summary = render_replay.write_player_html(
                output,
                self.records,
                title="Written Offline Replay",
                template_path=template,
                assets_path=assets_path,
                demos_path=demos_path,
                three_path=three_path,
            )
            html_text = output.read_text(encoding="utf-8")
            self.assertEqual(summary["title"], "Written Offline Replay")
            self.assertEqual(summary["html_bytes"], len(html_text.encode("utf-8")))
            self.assertIn("body{color:blue}", html_text)
            self.assertIn("window.__CUSTOM_OFFLINE__=1;", html_text)
            self.assertIn("window.THREE = { InstancedMesh: function () {} };", html_text)
            self.assertEqual(extract_json_script(html_text, "voxel-assets"), assets)
            self.assertEqual(extract_json_script(html_text, "demo-data")["scenarios"][0]["id"], "custom_level")
            self.assertEqual(extract_embedded_payload(html_text)["title"], "Written Offline Replay")

    def test_write_player_html_creates_parent_and_returns_summary(self):
        with tempfile.TemporaryDirectory() as tmp:
            output = Path(tmp) / "nested" / "dir" / "replay.html"
            summary = render_replay.write_player_html(output, self.records, title="Written Replay")
            self.assertTrue(output.is_file())
            self.assertEqual(summary["output_path"], str(output))
            self.assertEqual(summary["title"], "Written Replay")
            self.assertEqual(summary["frames"], 17)
            self.assertEqual(summary["boards"], 3)
            self.assertEqual(summary["contexts"], 6)
            self.assertEqual(summary["engine_events"], 4)
            self.assertEqual(summary["pi_entries"], 13)
            html_text = output.read_text(encoding="utf-8")
            self.assertEqual(summary["html_bytes"], len(html_text.encode("utf-8")))
            self.assertEqual(extract_embedded_payload(html_text)["title"], "Written Replay")


DEMO_LEVEL_IDS = (
    "01_water_kill",
    "02_friendly_fire",
    "03_artillery_split",
    "04_body_block",
    "05_chain_combo",
)


class DemoFixtureTests(unittest.TestCase):
    def test_every_builtin_level_has_a_playable_fixture(self):
        for level_id in DEMO_LEVEL_IDS:
            with self.subTest(level=level_id):
                fixture = TESTS_DIR / "fixtures" / f"{level_id}_demo_replay.jsonl"
                self.assertTrue(fixture.is_file(), str(fixture))
                records, errors = render_replay.load_replay_records(fixture)
                self.assertEqual(errors, [])
                payload = render_replay.build_player_payload(records, title=f"{level_id} · 演示回放")
                self.assertEqual(payload["overview"]["level_id"], level_id)
                self.assertEqual(payload["overview"]["status"], "WIN")
                self.assertGreaterEqual(len(payload["frames"]), 3)
                self.assertGreaterEqual(len(payload["boards"]), 3)
                serialized = json.dumps(payload, ensure_ascii=False)
                for needle in ("/home/", "/Users/", ".scratch", "engine_events_path", "pi_session_path"):
                    self.assertNotIn(needle, serialized)
                html_text = render_replay.render_player_html(payload)
                self.assertEqual(html_text.count("</script>"), 5)
                self.assertEqual(extract_embedded_payload(html_text), payload)

    def test_demo_bundle_matches_builtin_levels_and_is_sanitized(self):
        bundle = render_replay._load_demo_bundle(render_replay.DEFAULT_DEMOS)
        self.assertEqual(bundle["schema_version"], 1)
        self.assertEqual([scenario["id"] for scenario in bundle["scenarios"]], list(DEMO_LEVEL_IDS))
        for scenario in bundle["scenarios"]:
            self.assertEqual(scenario["title"], f"{scenario['id']} · 演示回放")
            payload = scenario["payload"]
            self.assertEqual(payload["overview"]["level_id"], scenario["id"])
            self.assertEqual(payload["overview"]["status"], "WIN")
            self.assertTrue(payload["frames"])
            self.assertTrue(payload["boards"])
        serialized = json.dumps(bundle, ensure_ascii=False)
        for needle in ("/home/", "/Users/", ".scratch", "engine_events_path", "pi_session_path"):
            self.assertNotIn(needle, serialized)


class CliTests(unittest.TestCase):
    def setUp(self):
        self.tempdir = tempfile.TemporaryDirectory()
        self.addCleanup(self.tempdir.cleanup)
        self.tmp = Path(self.tempdir.name)
        self.record = make_record("pi", "assistant", assistant_data())

    def test_missing_replay_file_returns_2(self):
        replay = self.tmp / "absent.jsonl"
        code, stdout, stderr = run_cli(["--replay", str(replay)])
        self.assertEqual(code, 2)
        self.assertEqual(stdout, "")
        self.assertIn("replay file not found", stderr)
        self.assertFalse((self.tmp / "absent.html").exists())

    def test_success_writes_default_html_next_to_replay(self):
        replay = self.tmp / "replay.jsonl"
        write_jsonl(replay, [self.record])
        code, stdout, stderr = run_cli(["--replay", str(replay)])
        output = self.tmp / "replay.html"
        self.assertEqual(code, 0)
        self.assertEqual(stderr, "")
        self.assertTrue(output.is_file())
        self.assertIn(f"render_replay: wrote {output} (1 frames, 0 boards)", stdout)
        html_text = output.read_text(encoding="utf-8")
        payload = extract_embedded_payload(html_text)
        self.assertEqual(payload["title"], "ITB Replay")
        self.assertEqual(len(payload["frames"]), 1)
        self.assertEqual(extract_title(html_text), "ITB Replay")

    def test_custom_output_title_and_print_summary(self):
        replay = self.tmp / "input.jsonl"
        write_jsonl(replay, [self.record])
        output = self.tmp / "out" / "custom.html"
        code, stdout, stderr = run_cli([
            "--replay", str(replay),
            "--output", str(output),
            "--title", '<Replay & "Test">',
            "--print-summary",
        ])
        self.assertEqual(code, 0)
        self.assertTrue(output.is_file())
        summary = json.loads(stderr)
        self.assertEqual(summary["output_path"], str(output))
        self.assertEqual(summary["title"], '<Replay & "Test">')
        self.assertEqual(summary["frames"], 1)
        self.assertEqual(summary["boards"], 0)
        self.assertEqual(summary["contexts"], 1)
        self.assertEqual(summary["engine_events"], 0)
        self.assertEqual(summary["pi_entries"], 1)
        self.assertEqual(summary["parse_errors"], [])
        self.assertGreater(summary["html_bytes"], 0)
        self.assertIn(f"render_replay: wrote {output} (1 frames, 0 boards)", stdout)
        html_text = output.read_text(encoding="utf-8")
        self.assertEqual(extract_title(html_text), '&lt;Replay &amp; &quot;Test&quot;&gt;')
        self.assertEqual(extract_embedded_payload(html_text)["title"], '<Replay & "Test">')

    def test_malformed_lines_are_skipped_with_warning(self):
        replay = self.tmp / "replay.jsonl"
        replay.write_text(
            "\n".join([
                "",
                "not json at all",
                json.dumps(self.record),
                "",
                "[]",
                "{\"stream\": \"pi\", \"kind\": \"user\", \"data\": {\"text\": \"ok\"}}",
            ]) + "\n",
            encoding="utf-8",
        )
        output = self.tmp / "out.html"
        code, stdout, stderr = run_cli(["--replay", str(replay), "--output", str(output), "--print-summary"])
        self.assertEqual(code, 0)
        self.assertTrue(output.is_file())
        self.assertIn("skipped 2 malformed line(s)", stderr)
        self.assertIn("render_replay: wrote", stdout)
        summary = json.loads(stderr[stderr.index("{"):])
        self.assertEqual(len(summary["parse_errors"]), 2)
        self.assertEqual([entry["line"] for entry in summary["parse_errors"]], [2, 5])
        payload = extract_embedded_payload(output.read_text(encoding="utf-8"))
        self.assertEqual(len(payload["frames"]), 2)
        self.assertEqual(payload["frames"][0]["kind"], "assistant")
        self.assertEqual(payload["frames"][0]["label"], "Model response")

    def test_no_playable_frames_returns_1_without_output(self):
        replay = self.tmp / "replay.jsonl"
        write_jsonl(
            replay,
            [
                make_record("meta", "replay_meta", {"schema_version": 1}),
                make_record("summary", "replay_summary", {"parse_errors": []}),
            ],
        )
        output = self.tmp / "replay.html"
        code, stdout, stderr = run_cli(["--replay", str(replay)])
        self.assertEqual(code, 1)
        self.assertEqual(stdout, "")
        self.assertIn("no playable frames", stderr)
        self.assertFalse(output.exists())

    def test_empty_or_malformed_only_file_returns_1(self):
        replay = self.tmp / "replay.jsonl"
        replay.write_text("\n\nbad-json\n[]\n", encoding="utf-8")
        code, stdout, stderr = run_cli(["--replay", str(replay)])
        self.assertEqual(code, 1)
        self.assertEqual(stdout, "")
        self.assertIn("skipped 2 malformed line(s)", stderr)
        self.assertIn("no playable frames", stderr)
        self.assertFalse((self.tmp / "replay.html").exists())

    def test_non_finite_json_lines_are_skipped(self):
        replay = self.tmp / "nan.jsonl"
        replay.write_text(
            "\n".join([
                '{"stream":"pi","kind":"user","data":{"text":NaN}}',
                '{"stream":"pi","kind":"user","data":{"text":Infinity}}',
                '{"stream":"pi","kind":"user","data":{"text":-Infinity}}',
                json.dumps(self.record),
            ]) + "\n",
            encoding="utf-8",
        )
        output = self.tmp / "nan.html"
        code, stdout, stderr = run_cli(["--replay", str(replay), "--output", str(output), "--print-summary"])
        self.assertEqual(code, 0)
        self.assertIn("skipped 3 malformed line(s)", stderr)
        summary = json.loads(stderr[stderr.index("{"):])
        self.assertEqual([entry["line"] for entry in summary["parse_errors"]], [1, 2, 3])
        self.assertTrue(all("invalid JSON constant" in entry["error"] for entry in summary["parse_errors"]))
        self.assertTrue(output.is_file())
        html_text = output.read_text(encoding="utf-8")
        data_text = DATA_SCRIPT_RE.search(html_text).group(1)
        self.assertNotIn("NaN", data_text)
        self.assertNotIn("Infinity", data_text)
        payload = extract_embedded_payload(html_text)
        self.assertEqual(len(payload["frames"]), 1)
        self.assertEqual(payload["frames"][0]["kind"], "assistant")

    def test_directory_path_returns_error_exit_code(self):
        code, stdout, stderr = run_cli(["--replay", str(self.tmp)])
        self.assertEqual(code, 1)
        self.assertEqual(stdout, "")
        self.assertIn("cannot read", stderr)

    def test_output_write_failure_returns_1(self):
        replay = self.tmp / "replay.jsonl"
        write_jsonl(replay, [self.record])
        output = self.tmp
        code, stdout, stderr = run_cli(["--replay", str(replay), "--output", str(output)])
        self.assertEqual(code, 1)
        self.assertEqual(stdout, "")
        self.assertIn("render_replay:", stderr)


if __name__ == "__main__":
    unittest.main()
