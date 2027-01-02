from __future__ import annotations

import contextlib
import copy
import io
import json
import re
import shutil
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

TESTS_DIR = Path(__file__).resolve().parent
SCRIPTS_DIR = TESTS_DIR.parent / "scripts"
FIXTURE = TESTS_DIR / "fixtures" / "01_water_kill_replay.jsonl"
sys.path.insert(0, str(SCRIPTS_DIR))

import render_replay  # noqa: E402
import merge_replay  # noqa: E402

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

COMPACT_STATUS_MULTITURN_DEPLOY = """[TURN 0/4 | GRID_HP: 3/3 | STATUS: PLAYING | PHASE: DEPLOYING]
TERRAIN: Water=(0,0) | Mountain=(5,5) | Building=(1,1) | Forest=(2,2) | Cracked=(3,3) | CrackedMountain=(4,4) | Chasm=(0,5)
BUILDINGS_HP: (1,1)=2, (1,2)=3
TILE STATUS: Smoke=(0,1),(1,1) | Fire=(2,2) | Acid=(3,3)
DEPLOY ZONE: (1,4), (2,4), (3,4)
ACTIVE BURROWS: (2,1), (4,1)
HAZARD PREVIEW: turn 1 Airstrike[(0,2), (4,2)] Dmg=2; turn 2 TidalWave[Column 2]; turn 3 Airstrike[(2,3)] Dmg=1 LETHAL
MECHS:
- mech_a (Punch, HP=3, Move=3) at (1,4) [DEPLOYING]
- mech_b (Artillery, HP=2, Move=2) at (2,4) [DEPLOYING] [Traits: Armor]
- mech_c (Cannon, HP=3, Move=3) at (3,4) [DEPLOYING] [Status: SHIELD]
ENEMIES (resolve in order):
1. bug_1 (Artillery, HP=3, Dmg=2) at (2,5) EnemyKind=ArtilleryBug -> Intent: Artillery target (2,2) (push) [THREAT: MECH!] [Traits: Flying] [Status: SHIELD,FROZEN]
2. bug_2 (Melee, HP=2, Dmg=1) at (4,5) EnemyKind=Webber -> Intent: West to (3,5) [SAFE] [Status: WEBBED]
3. bug_3 (Projectile, HP=1, Dmg=1) at (4,4) EnemyKind=Spitter -> Intent: North (clear) [SAFE]
4. bug_4 (Artillery, HP=1, Dmg=1) at (4,3) EnemyKind=ArtilleryBug -> Intent: Artillery (no target) [SAFE]
5. bug_5 (Melee, HP=1, Dmg=1) at (4,2) EnemyKind=MeleeBug -> Intent: none [SAFE]
[event_seq=0]
"""

COMPACT_STATUS_NEW_MARKERS = """[TURN 2/4 | GRID_HP: 2/3 | STATUS: PLAYING]
TERRAIN: Forest=(2,2) | Cracked=(3,3) | CrackedMountain=(4,4) | Chasm=(5,5)
MECHS:
- mech_a (Punch, HP=2/3, Move=3) at (2,2) [MOVED] [SUBMERGED] [Traits: Flying,Armor] [Status: ON_FIRE,ACID]
- mech_b (Artillery, HP=2, Move=2) at (3,3) [ACTED] [Status: WEBBED]
- mech_c (Cannon, HP=0/3, Move=3) at (4,4) [DISABLED]
ENEMIES (resolve in order):
- none
[event_seq=5]
"""

COMPACT_STATUS_ALL_WEAPONS = """[TURN 1/2 | GRID_HP: 3/3 | STATUS: PLAYING]
TERRAIN: none
MECHS:
- unit_grapple (Grapple, HP=3, Move=3) at (0,0) [READY]
- unit_swap (Swap, HP=3, Move=3) at (1,0) [READY]
- unit_laser (Laser, HP=3, Move=3) at (2,0) [READY]
- unit_smoke (SmokePulse, HP=3, Move=3) at (3,0) [READY]
ENEMIES (resolve in order):
- none
[event_seq=0]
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


def make_multiturn_state(*, phase="COMBAT", turn=2):
    terrain = [["plain" for _ in range(6)] for _ in range(6)]
    terrain[2][2] = "building"
    terrain[2][3] = "forest"
    terrain[3][3] = "cracked"
    terrain[4][4] = "cracked_mountain"
    terrain[5][5] = "chasm"
    mechs = [
        {
            "id": "mech_a", "side": "mech", "kind": "mech_a", "hp": 3, "max_hp": 3,
            "pos": {"x": 1, "y": 4}, "moved": True, "acted": False,
            "move_origin": {"x": 0, "y": 4}, "intent": None, "weapon": "punch",
            "move_range": 3, "base_damage": 0, "traits": [], "statuses": [],
            "submerged": False, "disabled": False,
        },
        {
            "id": "mech_b", "side": "mech", "kind": "mech_b", "hp": 2, "max_hp": 2,
            "pos": {"x": 2, "y": 4}, "moved": False, "acted": True,
            "intent": None, "weapon": "artillery", "move_range": 2,
            "base_damage": 0, "traits": ["armor"], "statuses": ["ON_FIRE"],
            "submerged": False, "disabled": False,
        },
        {
            "id": "mech_c", "side": "mech", "kind": "mech_c", "hp": 3, "max_hp": 3,
            "pos": {"x": 3, "y": 4}, "moved": False, "acted": False,
            "intent": None, "weapon": "cannon", "move_range": 3,
            "base_damage": 0, "traits": [], "statuses": ["SHIELD"],
            "submerged": False, "disabled": False,
        },
    ]
    enemies = [
        {
            "id": "bug_art", "side": "enemy", "kind": "enemy", "hp": 2, "max_hp": 2,
            "pos": {"x": 4, "y": 2}, "moved": False, "acted": False,
            "intent": {"order": 1, "kind": "artillery", "damage": 2, "dir": "west", "target": {"x": 2, "y": 2}, "push": True},
            "move_range": 1, "base_damage": 2, "enemy_kind": "artillery_bug",
            "traits": ["flying"], "statuses": ["FROZEN"], "submerged": False, "disabled": False,
        },
        {
            "id": "bug_web", "side": "enemy", "kind": "enemy", "hp": 2, "max_hp": 2,
            "pos": {"x": 4, "y": 3}, "moved": False, "acted": False,
            "intent": {"order": 2, "kind": "melee", "damage": 1, "dir": "west"},
            "move_range": 1, "base_damage": 1, "enemy_kind": "webber",
            "traits": [], "statuses": [], "submerged": False, "disabled": False,
        },
    ]
    if phase == "DEPLOYING":
        turn = 0
        for enemy in enemies:
            enemy["intent"] = None
    state = make_board_state(status="PLAYING", tags=["SPAWN_BLOCK"], units=mechs + enemies, turn=turn, grid_hp=3)
    hazards = [
        {"kind": "airstrike", "turn": 2, "targets": [{"x": 0, "y": 2}, {"x": 4, "y": 2}], "damage": 2, "lethal": False},
        {"kind": "tidal_wave", "turn": 3, "axis": "row", "index": 1},
    ]
    state.update(
        {
            "max_turns": 4,
            "grid_hp_max": 4,
            "terrain": terrain,
            "phase": phase,
            "building_hp": {"2,2": 2},
            "tile_statuses": {"2,2": ["SMOKE", "FIRE"], "4,2": ["ACID"]},
            "active_spawns": [
                {
                    "turn": 3, "id": "spawn_t3_4_1", "pos": {"x": 4, "y": 1},
                    "hp": 1, "move_range": 1, "enemy_kind": "artillery_bug",
                    "base_damage": 1, "traits": ["flying"],
                }
            ],
            "spawn_schedule": [
                {
                    "turn": 3, "id": "spawn_t3_4_1", "pos": {"x": 4, "y": 1},
                    "hp": 1, "move_range": 1, "enemy_kind": "artillery_bug",
                    "base_damage": 1, "traits": ["flying"],
                }
            ],
            "hazards": hazards,
            "pending_hazards": hazards,
            "webbed_by": {"mech_a": ["bug_web"]},
            "deploy_zone": [{"x": 1, "y": 4}, {"x": 2, "y": 4}, {"x": 3, "y": 4}],
            "submerged_mechs": True,
            "disabled_mechs": True,
        }
    )
    return state


def make_engine_event_data(state, *, seq=1, event_type="act", payload=None, tags=None, with_snapshot=True):
    data = {
        "event_seq": seq,
        "ts_ms": 5_000 + seq,
        "event_type": event_type,
        "payload": payload if payload is not None else {},
        "tags": list(tags or []),
    }
    if with_snapshot:
        data["board_snapshot"] = state
    return data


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

    def test_compact_status_multiturn_deploy_phase_and_new_sections(self):
        state = render_replay._parse_compact_status(COMPACT_STATUS_MULTITURN_DEPLOY)
        self.assertIsNotNone(state)
        self.assertEqual(state["turn"], 0)
        self.assertEqual(state["max_turns"], 4)
        self.assertEqual(state["grid_hp"], 3)
        self.assertEqual(state["grid_hp_max"], 3)
        self.assertEqual(state["status"], "PLAYING")
        self.assertEqual(state["phase"], "DEPLOYING")
        self.assertEqual(state["tags"], [])
        self.assertEqual(state["terrain"][0][0], "water")
        self.assertEqual(state["terrain"][5][5], "mountain")
        self.assertEqual(state["terrain"][1][1], "building")
        self.assertEqual(state["terrain"][2][2], "forest")
        self.assertEqual(state["terrain"][3][3], "cracked")
        self.assertEqual(state["terrain"][4][4], "cracked_mountain")
        self.assertEqual(state["terrain"][0][5], "chasm")
        self.assertEqual(state["terrain"][0][1], "plain")
        self.assertEqual(state["building_hp"], {"1,1": 2, "1,2": 3})
        self.assertEqual(
            state["tile_statuses"],
            {
                "0,1": ["SMOKE"],
                "1,1": ["SMOKE"],
                "2,2": ["FIRE"],
                "3,3": ["ACID"],
            },
        )
        self.assertEqual(
            state["deploy_zone"],
            [{"x": 1, "y": 4}, {"x": 2, "y": 4}, {"x": 3, "y": 4}],
        )
        self.assertEqual(
            state["active_spawns"],
            [
                {"pos": {"x": 2, "y": 1}},
                {"pos": {"x": 4, "y": 1}},
            ],
        )
        self.assertEqual(
            state["pending_hazards"],
            [
                {
                    "kind": "airstrike",
                    "turn": 1,
                    "targets": [{"x": 0, "y": 2}, {"x": 4, "y": 2}],
                    "damage": 2,
                    "lethal": False,
                },
                {"kind": "tidal_wave", "turn": 2, "axis": "column", "index": 2},
                {
                    "kind": "airstrike",
                    "turn": 3,
                    "targets": [{"x": 2, "y": 3}],
                    "damage": 1,
                    "lethal": True,
                },
            ],
        )
        units = {unit["id"]: unit for unit in state["units"]}
        self.assertEqual(
            units["mech_a"],
            {
                "id": "mech_a",
                "side": "mech",
                "kind": "mech_a",
                "hp": 3,
                "max_hp": 3,
                "pos": {"x": 1, "y": 4},
                "acted": False,
                "intent": None,
            },
        )
        self.assertEqual(units["mech_b"]["kind"], "mech_b")
        self.assertEqual(units["mech_b"]["traits"], ["armor"])
        self.assertNotIn("weapon", units["mech_b"])
        self.assertEqual(units["mech_c"]["kind"], "mech_c")
        self.assertEqual(units["mech_c"]["weapon"], "cannon")
        self.assertEqual(units["mech_c"]["statuses"], ["SHIELD"])
        self.assertEqual(units["bug_1"]["enemy_kind"], "artillery_bug")
        self.assertEqual(units["bug_1"]["kind"], "enemy")
        self.assertEqual(units["bug_1"]["traits"], ["flying"])
        self.assertEqual(units["bug_1"]["statuses"], ["SHIELD", "FROZEN"])
        self.assertEqual(
            units["bug_1"]["intent"],
            {
                "order": 1,
                "kind": "artillery",
                "damage": 2,
                "dir": "north",
                "target": {"x": 2, "y": 2},
                "push": True,
            },
        )
        self.assertEqual(units["bug_2"]["enemy_kind"], "webber")
        self.assertEqual(units["bug_2"]["intent"], {"order": 2, "kind": "melee", "damage": 1, "dir": "west"})
        self.assertEqual(units["bug_2"]["statuses"], ["WEBBED"])
        self.assertNotIn("traits", units["bug_2"])
        self.assertEqual(units["bug_3"]["enemy_kind"], "spitter")
        self.assertEqual(units["bug_3"]["intent"], {"order": 3, "kind": "projectile", "damage": 1, "dir": "north"})
        self.assertNotIn("statuses", units["bug_3"])
        self.assertEqual(units["bug_4"]["enemy_kind"], "artillery_bug")
        self.assertEqual(units["bug_4"]["intent"], {"order": 4, "kind": "artillery", "damage": 1, "dir": "north"})
        self.assertNotIn("target", units["bug_4"]["intent"])
        self.assertNotIn("push", units["bug_4"]["intent"])
        self.assertEqual(units["bug_5"]["enemy_kind"], "melee_bug")
        self.assertIsNone(units["bug_5"]["intent"])

    def test_compact_active_burrows_new_and_legacy_formats(self):
        self.assertEqual(
            render_replay._parse_compact_active_burrows("(0,0), (5,0)"),
            [{"pos": {"x": 0, "y": 0}}, {"pos": {"x": 5, "y": 0}}],
        )
        self.assertEqual(
            render_replay._parse_compact_active_burrows("(2,1):ArtilleryBug, (4,1):MeleeBug"),
            [
                {"pos": {"x": 2, "y": 1}, "enemy_kind": "artillery_bug"},
                {"pos": {"x": 4, "y": 1}, "enemy_kind": "melee_bug"},
            ],
        )
        self.assertEqual(
            render_replay._parse_compact_active_burrows("(0,0), (1,1):Spitter"),
            [
                {"pos": {"x": 0, "y": 0}},
                {"pos": {"x": 1, "y": 1}, "enemy_kind": "spitter"},
            ],
        )
        for text in (
            "",
            "(0,0), (6,0)",
            "(-1,0)",
            "(0,0), (1,1):",
            "(0,0), (1,1):Bad!",
            "(0,0) junk",
            "(0,0), (1,1):Melee Bug",
            "(0,0), (1,1):MeleeBug:Extra",
        ):
            with self.subTest(text=text):
                self.assertIsNone(render_replay._parse_compact_active_burrows(text))

    def test_compact_status_legacy_active_burrows_compatibility(self):
        legacy = COMPACT_STATUS_MULTITURN_DEPLOY.replace(
            "ACTIVE BURROWS: (2,1), (4,1)",
            "ACTIVE BURROWS: (2,1):ArtilleryBug, (4,1):MeleeBug",
        )
        state = render_replay._parse_compact_status(legacy)
        self.assertIsNotNone(state)
        self.assertEqual(
            state["active_spawns"],
            [
                {"pos": {"x": 2, "y": 1}, "enemy_kind": "artillery_bug"},
                {"pos": {"x": 4, "y": 1}, "enemy_kind": "melee_bug"},
            ],
        )
        new_state = render_replay._parse_compact_status(COMPACT_STATUS_MULTITURN_DEPLOY)
        self.assertIsNotNone(new_state)
        self.assertEqual(
            new_state["active_spawns"],
            [{"pos": {"x": 2, "y": 1}}, {"pos": {"x": 4, "y": 1}}],
        )

    def test_compact_status_parses_and_orders_leap_trait(self):
        self.assertEqual(render_replay.TRAIT_ORDER, ["flying", "armor", "leap"])
        self.assertEqual(render_replay._parse_traits("Leap,Flying,Armor"), ["flying", "armor", "leap"])
        self.assertEqual(render_replay._parse_traits("leap"), ["leap"])
        leap_status = COMPACT_STATUS_NEW_MARKERS.replace(
            "[Traits: Flying,Armor]", "[Traits: Leap,Flying,Armor]"
        )
        state = render_replay._parse_compact_status(leap_status)
        self.assertIsNotNone(state)
        self.assertEqual(state["units"][0]["traits"], ["flying", "armor", "leap"])

    def test_trimmed_state_and_pos_only_active_spawns_render(self):
        state = make_multiturn_state(phase="COMBAT")
        state.pop("spawn_schedule")
        state.pop("hazards")
        state.pop("intent_schedule", None)
        state["active_spawns"] = [{"turn": 3, "pos": {"x": 4, "y": 1}}]
        state["units"][0]["traits"] = ["leap"]
        records = [
            make_record("pi", "assistant", assistant_data(), replay_seq=1),
            make_record(
                "pi",
                "tool_result",
                tool_result_data(state),
                replay_seq=2,
                event_seq=0,
                anchor="[event_seq=0]",
            ),
            make_record("engine", "engine_act", engine_data(state), replay_seq=3, event_seq=1),
        ]
        payload = render_replay.build_player_payload(records)
        self.assertEqual(len(payload["boards"]), 2)
        self.assertEqual(payload["boards"][0]["origin"], "status")
        for board in payload["boards"]:
            board_state = board["state"]
            self.assertNotIn("spawn_schedule", board_state)
            self.assertNotIn("hazards", board_state)
            self.assertNotIn("intent_schedule", board_state)
            self.assertEqual(board_state["active_spawns"], [{"turn": 3, "pos": {"x": 4, "y": 1}}])
            self.assertEqual(board_state["units"][0]["traits"], ["leap"])
        self.assertEqual(payload["overview"]["status"], "PLAYING")
        self.assertEqual(payload["overview"]["mechs_alive"], 3)
        self.assertEqual(payload["overview"]["enemies_alive"], 2)
        serialized = json.dumps(payload, ensure_ascii=False)
        for needle in ('"spawn_schedule"', '"hazards"', '"intent_schedule"'):
            self.assertNotIn(needle, serialized)
        html_text = render_replay.render_player_html(payload)
        self.assertEqual(extract_embedded_payload(html_text), payload)
        self.assertEqual(html_text.count("</script>"), 5)

    def test_compact_status_new_markers_weapons_and_rejections(self):
        state = render_replay._parse_compact_status(COMPACT_STATUS_NEW_MARKERS)
        self.assertIsNotNone(state)
        self.assertNotIn("phase", state)
        self.assertNotIn("building_hp", state)
        self.assertEqual(state["terrain"][2][2], "forest")
        self.assertEqual(state["terrain"][5][5], "chasm")
        mech_a, mech_b, mech_c = state["units"]
        self.assertTrue(mech_a["moved"])
        self.assertFalse(mech_a["acted"])
        self.assertTrue(mech_a["submerged"])
        self.assertEqual(mech_a["traits"], ["flying", "armor"])
        self.assertEqual(mech_a["statuses"], ["ON_FIRE", "ACID"])
        self.assertNotIn("disabled", mech_a)
        self.assertNotIn("weapon", mech_a)
        self.assertTrue(mech_b["acted"])
        self.assertNotIn("moved", mech_b)
        self.assertEqual(mech_b["statuses"], ["WEBBED"])
        self.assertEqual(mech_c["kind"], "mech_c")
        self.assertEqual(mech_c["hp"], 0)
        self.assertTrue(mech_c["disabled"])
        self.assertTrue(mech_c["acted"])
        self.assertEqual(mech_c["weapon"], "cannon")
        self.assertNotIn("moved", mech_c)

        weapons = render_replay._parse_compact_status(COMPACT_STATUS_ALL_WEAPONS)
        self.assertIsNotNone(weapons)
        self.assertEqual(
            [(unit["id"], unit["weapon"], unit["kind"]) for unit in weapons["units"]],
            [
                ("unit_grapple", "grapple", "mech_c"),
                ("unit_swap", "swap", "mech_c"),
                ("unit_laser", "laser", "mech_c"),
                ("unit_smoke", "smoke_pulse", "mech_c"),
            ],
        )
        for unit in weapons["units"]:
            self.assertNotIn("traits", unit)
            self.assertNotIn("statuses", unit)
            self.assertIsNone(unit["intent"])

        base = COMPACT_STATUS_MULTITURN_DEPLOY
        rejected = {
            "unknown phase": base.replace("PHASE: DEPLOYING", "PHASE: BOGUS"),
            "lowercase phase": base.replace("PHASE: DEPLOYING", "PHASE: deploying"),
            "unknown tile status": base.replace("Acid=(3,3)", "Lava=(3,3)"),
            "bad building hp": base.replace("(1,2)=3", "(1,2)=x"),
            "deploy zone out of bounds": base.replace("(1,4), (2,4), (3,4)", "(1,4), (9,4)"),
            "bad hazard axis": base.replace("TidalWave[Column 2]", "TidalWave[Diagonal 2]"),
            "trailing hazard token": base.replace("Dmg=1 LETHAL", "Dmg=1 LETHAL X"),
            "unknown marker": base.replace("[DEPLOYING]", "[DANCING]"),
        }
        for label, text in rejected.items():
            with self.subTest(label=label):
                self.assertIsNone(render_replay._parse_compact_status(text))

    def test_multiturn_snapshot_events_labels_and_diff_fields(self):
        deploy_state = make_multiturn_state(phase="DEPLOYING")
        combat_state = make_multiturn_state(phase="COMBAT")

        def base_diff(**extra):
            diff = {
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
            }
            diff.update(extra)
            return diff

        act_diff = base_diff(
            terrain_changes=[{"pos": {"x": 2, "y": 3}, "before": "forest", "after": "plain"}],
            unit_status_changes=[{"unit_id": "bug_art", "before": [], "after": ["FROZEN"]}],
            tile_status_changes=[{"pos": {"x": 2, "y": 2}, "before": [], "after": ["SMOKE"]}],
            spawned_units=[
                {
                    "unit_id": "spawn_t3_4_1",
                    "side": "enemy",
                    "pos": {"x": 4, "y": 1},
                    "kind": "enemy",
                    "enemy_kind": "artillery_bug",
                }
            ],
        )
        undo_diff = base_diff(
            terrain_changes=[{"pos": {"x": 4, "y": 4}, "before": "cracked_mountain", "after": "plain"}],
        )
        deploy_payload = {
            "placements": {
                "mech_c": {"x": 3, "y": 4},
                "mech_a": {"x": 1, "y": 4},
                "mech_b": {"x": 2, "y": 4},
            },
            "thought": "Deploy the three mechs on the marked zone.",
            "new_tags": [],
            "diff": base_diff(),
        }
        act_payload = {
            "unit_id": "mech_c",
            "attack": {"x": 5, "y": 4},
            "repair": False,
            "thought": "Cannon fires east along the ray.",
            "new_tags": ["SPAWN_BLOCK"],
            "diff": act_diff,
        }
        undo_payload = {
            "unit_id": "mech_a",
            "new_tags": [],
            "diff": undo_diff,
        }
        repair_payload = {
            "unit_id": "mech_b",
            "repair": True,
            "thought": "Repair the armor plating.",
            "new_tags": [],
            "diff": base_diff(),
        }
        records = [
            make_record("meta", "replay_meta", {"level_id": "synthetic_level"}, replay_seq=0),
            make_record(
                "pi",
                "tool_result",
                tool_result_data(deploy_state, command="itb status", output=COMPACT_STATUS_MULTITURN_DEPLOY),
                replay_seq=1,
            ),
            make_record(
                "engine",
                "engine_deploy",
                make_engine_event_data(
                    deploy_state, seq=1, event_type="deploy", payload=deploy_payload
                ),
                event_seq=1,
                replay_seq=2,
            ),
            make_record(
                "engine",
                "engine_act",
                make_engine_event_data(
                    combat_state, seq=2, event_type="act", payload=act_payload, tags=["SPAWN_BLOCK"]
                ),
                event_seq=2,
                replay_seq=3,
            ),
            make_record(
                "engine",
                "engine_undo",
                make_engine_event_data(
                    combat_state, seq=3, event_type="undo", payload=undo_payload
                ),
                event_seq=3,
                replay_seq=4,
            ),
            make_record(
                "engine",
                "engine_act",
                make_engine_event_data(
                    combat_state, seq=4, event_type="act", payload=repair_payload
                ),
                event_seq=4,
                replay_seq=5,
            ),
        ]
        payload = render_replay.build_player_payload(records)
        frames = payload["frames"]
        self.assertEqual(frames[1]["label"], "DEPLOY")
        self.assertEqual(frames[1]["subtitle"], "mech_a=(1,4), mech_b=(2,4), mech_c=(3,4)")
        self.assertEqual(frames[2]["label"], "ACT · mech_c")
        self.assertEqual(frames[2]["subtitle"], "attack (5,4)")
        self.assertEqual(frames[3]["label"], "UNDO · mech_a")
        self.assertEqual(frames[3]["subtitle"], "move undone")
        self.assertEqual(frames[4]["label"], "ACT · mech_b")
        self.assertEqual(frames[4]["subtitle"], "repair")
        self.assertEqual(frames[1]["engine"]["payload"]["placements"], deploy_payload["placements"])
        self.assertEqual(frames[1]["engine"]["payload"]["thought"], deploy_payload["thought"])
        self.assertEqual(frames[2]["engine"]["payload"]["diff"], act_diff)
        self.assertIs(frames[2]["engine"]["payload"]["repair"], False)
        self.assertEqual(frames[3]["engine"]["payload"]["diff"], undo_diff)
        self.assertIs(frames[4]["engine"]["payload"]["repair"], True)
        boards = payload["boards"]
        self.assertEqual(len(boards), 5)
        self.assertEqual(boards[0]["origin"], "status")
        self.assertEqual(boards[1]["state"], deploy_state)
        for board in boards[2:]:
            self.assertEqual(board["state"], combat_state)
        overview = payload["overview"]
        self.assertEqual(overview["mechs_total"], 3)
        self.assertEqual(overview["mechs_alive"], 3)
        self.assertEqual(overview["level_id"], "synthetic_level")
        self.assertIn("SPAWN_BLOCK", overview["tags"])
        html_text = render_replay.render_player_html(payload)
        self.assertEqual(extract_embedded_payload(html_text), payload)
        self.assertIsNone(EXTERNAL_ASSET_RE.search(html_text))
        self.assertEqual(html_text.count("</script>"), 5)
        for needle in ("animateCannon", "traceRayHit", "hazardAffectedTiles", "effectiveWeapon", "hud-phase"):
            self.assertIn(needle, html_text)

    def test_overview_mech_fallbacks_exclude_disabled_and_score_overrides(self):
        state = make_multiturn_state(phase="COMBAT")
        state["units"][2]["hp"] = 0
        state["units"][2]["disabled"] = True
        records = [
            make_record(
                "engine",
                "engine_act",
                make_engine_event_data(state, seq=1, event_type="act", payload={"unit_id": "mech_c"}),
                event_seq=1,
            )
        ]
        overview = render_replay.build_player_payload(records)["overview"]
        self.assertEqual(overview["mechs_total"], 3)
        self.assertEqual(overview["mechs_alive"], 2)
        records.append(
            make_record(
                "summary",
                "replay_summary",
                {
                    "parse_errors": [],
                    "score": {
                        "status": "WIN",
                        "tags": [],
                        "total_score": 100,
                        "mechs_total": 2,
                        "mechs_alive": 1,
                        "level_id": "09_three_mech_defense",
                    },
                },
                event_seq=1,
            )
        )
        scored = render_replay.build_player_payload(records)["overview"]
        self.assertEqual(scored["mechs_total"], 2)
        self.assertEqual(scored["mechs_alive"], 1)
        self.assertEqual(scored["level_id"], "09_three_mech_defense")
        self.assertTrue(scored["score_available"])

    def test_merge_streams_preserves_deploy_undo_repair_and_new_fields(self):
        deploy_state = make_multiturn_state(phase="DEPLOYING")
        combat_state = make_multiturn_state(phase="COMBAT")

        def base_diff(**extra):
            diff = {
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
            }
            diff.update(extra)
            return diff

        act_diff = base_diff(
            terrain_changes=[{"pos": {"x": 2, "y": 3}, "before": "forest", "after": "plain"}],
            unit_status_changes=[{"unit_id": "bug_art", "before": [], "after": ["FROZEN"]}],
            tile_status_changes=[{"pos": {"x": 2, "y": 2}, "before": [], "after": ["SMOKE"]}],
            spawned_units=[
                {
                    "unit_id": "spawn_t3_4_1",
                    "side": "enemy",
                    "pos": {"x": 4, "y": 1},
                    "kind": "enemy",
                    "enemy_kind": "artillery_bug",
                }
            ],
        )
        undo_diff = base_diff(
            terrain_changes=[{"pos": {"x": 4, "y": 4}, "before": "cracked_mountain", "after": "plain"}],
        )
        deploy_payload = {
            "placements": {
                "mech_c": {"x": 3, "y": 4},
                "mech_a": {"x": 1, "y": 4},
                "mech_b": {"x": 2, "y": 4},
            },
            "thought": "Deploy the three mechs on the marked zone.",
            "new_tags": [],
            "diff": base_diff(),
        }
        act_payload = {
            "unit_id": "mech_c",
            "attack": {"x": 5, "y": 4},
            "repair": False,
            "thought": "Cannon fires east along the ray.",
            "new_tags": ["SPAWN_BLOCK"],
            "diff": act_diff,
        }
        undo_payload = {"unit_id": "mech_a", "new_tags": [], "diff": undo_diff}
        repair_payload = {"unit_id": "mech_b", "repair": True, "thought": "Repair armor.", "new_tags": [], "diff": base_diff()}
        raw_engine = [
            {
                "event_seq": 1,
                "ts_ms": 5_001,
                "event_type": "deploy",
                "payload": deploy_payload,
                "tags": [],
                "board_snapshot": deploy_state,
            },
            {
                "event_seq": 2,
                "ts_ms": 5_002,
                "event_type": "act",
                "payload": act_payload,
                "tags": ["SPAWN_BLOCK"],
                "board_snapshot": combat_state,
            },
            {
                "event_seq": 3,
                "ts_ms": 5_003,
                "event_type": "undo",
                "payload": undo_payload,
                "tags": [],
                "board_snapshot": combat_state,
            },
            {
                "event_seq": 4,
                "ts_ms": 5_004,
                "event_type": "act",
                "payload": repair_payload,
                "tags": [],
                "board_snapshot": combat_state,
            },
        ]
        with tempfile.TemporaryDirectory() as tmp:
            tmp_path = Path(tmp)
            engine_path = tmp_path / "engine_events.jsonl"
            missing_pi = tmp_path / "missing_pi.jsonl"
            write_jsonl(engine_path, raw_engine)
            merged, summary = merge_replay.merge_streams(engine_path, missing_pi)
            self.assertTrue(summary["pi_session_missing"])
            self.assertEqual(summary["engine_events"], 4)
            engine_records = [record for record in merged if record["stream"] == "engine"]
            self.assertEqual(
                [record["kind"] for record in engine_records],
                ["engine_deploy", "engine_act", "engine_undo", "engine_act"],
            )
            self.assertEqual(engine_records[0]["data"]["payload"]["placements"], deploy_payload["placements"])
            self.assertEqual(engine_records[1]["data"]["payload"]["diff"], act_diff)
            self.assertEqual(engine_records[2]["data"]["payload"]["diff"], undo_diff)
            self.assertIs(engine_records[3]["data"]["payload"]["repair"], True)
            self.assertEqual(engine_records[0]["data"]["board_snapshot"], deploy_state)
            self.assertEqual(engine_records[1]["data"]["board_snapshot"], combat_state)
            out_path = tmp_path / "replay.jsonl"
            merge_replay.write_jsonl(out_path, merged)
            reloaded, errors = render_replay.load_replay_records(out_path)
            self.assertEqual(errors, [])
            payload = render_replay.build_player_payload(reloaded)
            self.assertEqual(
                [frame["label"] for frame in payload["frames"]],
                ["DEPLOY", "ACT · mech_c", "UNDO · mech_a", "ACT · mech_b"],
            )
            self.assertEqual(payload["boards"][0]["state"], deploy_state)
            for board in payload["boards"][1:]:
                self.assertEqual(board["state"], combat_state)
            self.assertEqual(payload["frames"][1]["engine"]["payload"]["diff"], act_diff)
            self.assertEqual(payload["frames"][2]["engine"]["payload"]["diff"], undo_diff)
            self.assertIs(payload["frames"][3]["engine"]["payload"]["repair"], True)

    def test_run_eval_builtin_levels_include_multiturn_levels(self):
        import run_eval

        self.assertEqual(
            run_eval.BUILTIN_LEVELS,
            (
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
            ),
        )


class OpeningFixtureTests(unittest.TestCase):
    def load_opening(self, name):
        path = TESTS_DIR / 'fixtures' / name
        records, errors = render_replay.load_replay_records(path)
        self.assertEqual(errors, [])
        return records, render_replay.build_player_payload(records, title=name)

    def test_valid_opening_fixture_preserves_wire_and_timeline_alignment(self):
        records, payload = self.load_opening('opening_deploy_valid_replay.jsonl')
        self.assertEqual(len(records), 4)
        self.assertEqual(len(payload['frames']), 3)
        self.assertEqual(len(payload['boards']), 3)
        self.assertEqual([frame['label'] for frame in payload['frames']], ['Tool result · bash', 'DEPLOY', 'ACT · mech_b'])
        self.assertEqual([frame['board_index'] for frame in payload['frames']], [0, 1, 2])
        self.assertEqual([frame['board_changed'] for frame in payload['frames']], [False, True, True])
        engine_frames = [frame for frame in payload['frames'] if frame['stream'] == 'engine']
        self.assertEqual(len(engine_frames), 2)
        self.assertEqual(payload['overview']['engine_events'], 2)
        self.assertEqual(payload['overview']['status'], 'PLAYING')
        self.assertEqual(payload['overview']['mechs_alive'], 1)
        self.assertEqual(payload['overview']['enemies_alive'], 3)
        self.assertEqual(payload['overview']['tags'], ['FRIENDLY_FIRE'])
        deploy = engine_frames[0]
        self.assertEqual(deploy['subtitle'], 'mech_a=(1,1), mech_b=(2,1)')
        opening = deploy['engine']['payload']['opening']
        self.assertEqual(opening['version'], 1)
        self.assertEqual([e['unit_id'] for e in opening['initial_enemies']], ['bug_1', 'bug_2', 'bug_3'])
        self.assertEqual([p['unit_id'] for p in opening['placements']], ['mech_a', 'mech_b'])
        self.assertEqual([p['pos'] for p in opening['placements']], [{'x': 1, 'y': 1}, {'x': 2, 'y': 1}])
        self.assertEqual(opening['placements'][0]['unit']['id'], 'mech_a')
        self.assertEqual(opening['placements'][1]['unit']['weapon'], 'artillery')
        self.assertEqual(opening['final_status'], 'PLAYING')
        self.assertIn('state_after_opening', opening)
        self.assertEqual(opening['state_after_opening']['status'], 'PLAYING')
        self.assertEqual(opening['state_before_opening']['phase'], 'COMBAT')
        self.assertEqual(opening['initial_enemies'][0]['pos'], {'x': 2, 'y': 3})
        before_bug = next(u for u in opening['state_before_opening']['units'] if u['id'] == 'bug_1')
        self.assertEqual(before_bug['pos'], {'x': 1, 'y': 2})
        steps = opening['steps']
        self.assertEqual([s['actor_id'] for s in steps], ['bug_1', 'bug_2', 'bug_3'])
        self.assertEqual([s['result'] for s in steps], ['resolved', 'skipped', 'resolved'])
        self.assertEqual(steps[1]['skip_reason'], 'frozen')
        self.assertNotIn('diff', steps[1])
        self.assertNotIn('state_after', steps[1])
        self.assertEqual(steps[0]['diff']['deaths'][0]['unit_id'], 'mech_a')
        self.assertFalse(any(u['id'] == 'mech_a' for u in steps[0]['state_after']['units']))
        self.assertFalse(any(u['id'] == 'mech_a' for u in opening['state_after_opening']['units']))
        self.assertEqual(steps[2]['diff']['tags'], ['FRIENDLY_FIRE'])
        self.assertEqual(steps[2]['state_after'], opening['state_after_opening'])
        final_board = payload['boards'][2]['state']
        self.assertEqual(final_board['status'], 'PLAYING')
        self.assertEqual(final_board['tags'], ['FRIENDLY_FIRE'])
        self.assertNotEqual(final_board['units'], opening['state_after_opening']['units'])
        html_text = render_replay.render_player_html(payload)
        embedded = extract_embedded_payload(html_text)
        self.assertEqual(embedded['frames'][1]['engine']['payload']['opening'], opening)
        self.assertEqual(html_text.count('</script>'), 5)
        self.assertIsNone(EXTERNAL_ASSET_RE.search(html_text))
        self.assertIn('id="opening-overlay"', html_text)
        serialized = json.dumps(payload, ensure_ascii=False)
        for needle in ('/home/', '.scratch', 'engine_events_path', 'pi_session_path'):
            self.assertNotIn(needle, serialized)

    def test_immediate_lose_opening_keeps_terminal_state_after_opening(self):
        records, payload = self.load_opening('opening_deploy_lose_replay.jsonl')
        self.assertEqual(len(records), 3)
        self.assertEqual(len(payload['frames']), 2)
        self.assertEqual(len(payload['boards']), 2)
        self.assertEqual([frame['label'] for frame in payload['frames']], ['Tool result · bash', 'DEPLOY'])
        deploy = payload['frames'][1]
        opening = deploy['engine']['payload']['opening']
        self.assertEqual(opening['final_status'], 'LOSE')
        self.assertEqual(opening['state_after_opening']['status'], 'LOSE')
        last_step = opening['steps'][-1]
        self.assertEqual(last_step['result'], 'resolved')
        self.assertEqual(last_step['state_after']['status'], 'PLAYING')
        self.assertEqual(len(opening['steps']), 2)
        self.assertEqual([s['actor_id'] for s in opening['steps']], ['bug_a', 'bug_b'])
        killed = [entry['unit_id'] for entry in opening['steps'][0]['diff']['deaths']]
        self.assertEqual(killed, ['mech_a'])
        killed = [entry['unit_id'] for entry in opening['steps'][1]['diff']['deaths']]
        self.assertEqual(killed, ['mech_b'])
        final_board = payload['boards'][1]['state']
        self.assertEqual(final_board, opening['state_after_opening'])
        self.assertEqual(final_board['status'], 'LOSE')
        self.assertEqual(payload['overview']['status'], 'LOSE')
        self.assertEqual(payload['overview']['mechs_alive'], 0)
        self.assertEqual(payload['overview']['enemies_alive'], 2)
        self.assertEqual([p['unit_id'] for p in opening['placements']], ['mech_a', 'mech_b'])
        html_text = render_replay.render_player_html(payload)
        self.assertEqual(extract_embedded_payload(html_text)['frames'][1]['engine']['payload']['opening'], opening)
        self.assertIsNone(EXTERNAL_ASSET_RE.search(html_text))

    def test_legacy_deploy_without_opening_falls_back_to_final_snapshot(self):
        records, payload = self.load_opening('opening_deploy_legacy_replay.jsonl')
        self.assertEqual(len(records), 3)
        self.assertEqual(len(payload['frames']), 2)
        self.assertEqual(len(payload['boards']), 2)
        self.assertEqual([frame['label'] for frame in payload['frames']], ['Tool result · bash', 'DEPLOY'])
        deploy_payload = payload['frames'][1]['engine']['payload']
        self.assertNotIn('opening', deploy_payload)
        self.assertEqual(deploy_payload['placements'], {'mech_a': {'x': 1, 'y': 1}, 'mech_b': {'x': 2, 'y': 1}})
        final_board = payload['boards'][1]['state']
        self.assertEqual(final_board['status'], 'PLAYING')
        self.assertEqual(len([u for u in final_board['units'] if u['side'] == 'mech']), 2)
        self.assertEqual(payload['overview']['status'], 'PLAYING')
        html_text = render_replay.render_player_html(payload)
        self.assertEqual(extract_embedded_payload(html_text)['frames'][1]['engine']['payload'], deploy_payload)
        self.assertIsNone(EXTERNAL_ASSET_RE.search(html_text))

    def test_opening_step_shapes_cover_skipped_and_resolved_contract(self):
        _, valid = self.load_opening('opening_deploy_valid_replay.jsonl')
        opening = valid['frames'][1]['engine']['payload']['opening']
        for step in opening['steps']:
            if step['result'] == 'skipped':
                self.assertEqual(set(step), {'actor_id', 'intent', 'result', 'skip_reason'})
            else:
                self.assertEqual(set(step), {'actor_id', 'intent', 'result', 'diff', 'state_after'})
                self.assertIsInstance(step['diff'], dict)
                self.assertEqual(step['state_after']['status'], 'PLAYING')
        self.assertEqual(set(valid['boards'][2]['state']['units'][0]), {
            'id', 'side', 'kind', 'hp', 'max_hp', 'pos', 'moved', 'acted', 'intent', 'weapon',
            'move_range', 'base_damage', 'traits', 'statuses', 'submerged', 'disabled',
        })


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
            expected = DEMO_LEVEL_EXPECTATIONS[scenario["id"]]
            payload = scenario["payload"]
            self.assertTrue(scenario["title"].endswith("· 演示回放"))
            self.assertGreaterEqual(len(payload["frames"]), 3)
            self.assertGreaterEqual(len(payload["boards"]), 3)
            self.assertEqual(payload["overview"]["level_id"], scenario["id"])
            self.assertEqual(payload["overview"]["status"], "WIN")
            self.assertEqual(payload["overview"]["total_score"], expected["score"])
            self.assertEqual(payload["overview"]["tags"], expected["tags"])
            self.assertTrue(any(
                frame["stream"] == "engine" and frame["engine"]["event_type"] == "deploy"
                and frame["engine"]["payload"].get("opening", {}).get("version") == 1
                for frame in payload["frames"]
            ))
        self.assertIn("Copyright 2010-2021 Three.js Authors", self.html)
        self.assertIn("THREE.InstancedMesh", self.html)

    def test_new_terrain_and_vfx_assets_are_embedded(self):
        assets = extract_json_script(self.html, "voxel-assets")
        expected = {
            "tile_forest",
            "tile_cracked",
            "tile_cracked_mountain",
            "tile_chasm",
            "vfx_spawn_burrow",
            "vfx_hazard_airstrike",
            "vfx_hazard_tidal_wave",
            "vfx_deploy_zone",
            "vfx_artillery_push",
            "vfx_status_fire",
            "vfx_status_smoke",
            "vfx_status_acid",
            "vfx_building_reinforced",
            "vfx_unit_shield",
            "vfx_unit_web",
        }
        self.assertEqual(len(assets), len(render_replay.REQUIRED_VOXEL_ASSETS))
        self.assertTrue(expected <= set(assets))
        for key in expected:
            self.assertTrue(assets[key]["voxels"], key)

    def test_player_asset_references_exist_in_bundle(self):
        assets = extract_json_script(self.html, "voxel-assets")
        player_js = (render_replay.DEFAULT_TEMPLATE.parent / "replay_player.js").read_text(encoding="utf-8")
        referenced = set(re.findall(r"'(vfx_[a-z0-9_]+)'", player_js))
        referenced |= set(re.findall(r"ASSETS\.(vfx_[a-z0-9_]+)", player_js))
        referenced |= set(re.findall(
            r"'(tile_(?:plain|water|building|mountain|forest|cracked|cracked_mountain|chasm))'",
            player_js,
        ))
        self.assertTrue(referenced)
        self.assertEqual(referenced - set(assets), set())
        self.assertTrue({
            "tile_forest",
            "tile_cracked",
            "tile_cracked_mountain",
            "tile_chasm",
            "vfx_status_fire",
            "vfx_status_smoke",
            "vfx_status_acid",
            "vfx_unit_shield",
            "vfx_unit_web",
            "vfx_building_reinforced",
            "vfx_deploy_zone",
            "vfx_spawn_burrow",
            "vfx_hazard_airstrike",
            "vfx_hazard_tidal_wave",
            "vfx_artillery_push",
        } <= referenced)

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


class PlayerTemplateTests(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.player_js = (
            render_replay.DEFAULT_TEMPLATE.parent / "replay_player.js"
        ).read_text(encoding="utf-8")

    def run_player_js(self, script):
        node = shutil.which("node")
        if node is None:
            self.skipTest("node is not available")
        player_path = render_replay.DEFAULT_TEMPLATE.parent / "replay_player.js"
        harness = [
            "const fs = require('fs');",
            "const vm = require('vm');",
            "let src = fs.readFileSync(" + json.dumps(str(player_path)) + ", 'utf8');",
            "const marker = '  window.__ITB_REPLAY__ = api;';",
            "if (src.indexOf(marker) < 0) throw new Error('player export marker missing');",
            "src = src.replace(marker, '  window.__TEST__ = { parseCompactActiveBurrows: parseCompactActiveBurrows, parseCompactTraits: parseCompactTraits, normalizeTraitKey: normalizeTraitKey, normalizeTraitList: normalizeTraitList, renderBoardRoster: renderBoardRoster, parseCompactStatus: parseCompactStatus, teamPalettes: TEAM_COLOR_PALETTES, resolveTeamPalette: resolveTeamPalette, resolveUnitTeamPalette: resolveUnitTeamPalette, extractExplicitTeamSpec: extractExplicitTeamSpec, normalizeHexColor: normalizeHexColor, intentOrigin: intentOrigin, enemyMoveTiles: enemyMoveTiles, computeIntent: computeIntent, validateEndResolution: validateEndResolution, buildEndResolutionPlan: buildEndResolutionPlan, victimsFromResolutionDiff: victimsFromResolutionDiff };\\n' + marker);",
            "const initMarker = '\\n  init();\\n';",
            "if (src.indexOf(initMarker) < 0) throw new Error('player init marker missing');",
            "src = src.replace(initMarker, '\\n');",
            "function makeNode(tag) {",
            "  const node = { tagName: String(tag || '').toUpperCase(), className: '', textContent: '', children: [], style: {}, dataset: {}, classList: { add: function () {}, remove: function () {}, toggle: function () {}, contains: function () { return false; } }, appendChild: function (child) { this.children.push(child); return child; }, removeChild: function (child) { const i = this.children.indexOf(child); if (i >= 0) this.children.splice(i, 1); return child; }, addEventListener: function () {}, querySelector: function () { return null; }, querySelectorAll: function () { return []; } };",
            "  Object.defineProperty(node, 'firstChild', { get: function () { return this.children.length ? this.children[0] : null; } });",
            "  return node;",
            "}",
            "const elements = {};",
            "const document = { getElementById: function (id) { if (!elements[id]) elements[id] = makeNode('div'); return elements[id]; }, createElement: function (tag) { return makeNode(tag); }, createTextNode: function (text) { const n = makeNode('#text'); n.textContent = String(text); return n; }, body: makeNode('body'), addEventListener: function () {} };",
            "const window = { addEventListener: function () {}, matchMedia: function () { return { matches: false }; }, innerWidth: 800, innerHeight: 600, devicePixelRatio: 1, AudioContext: null, webkitAudioContext: null, requestAnimationFrame: function () { return 1; }, cancelAnimationFrame: function () {} };",
            "const sandbox = { window: window, document: document, console: console, performance: { now: function () { return 0; } }, JSON: JSON, Math: Math, Date: Date, Object: Object, Array: Array, String: String, Number: Number, Boolean: Boolean, RegExp: RegExp, Error: Error, isFinite: isFinite, parseInt: parseInt, parseFloat: parseFloat, setTimeout: setTimeout, clearTimeout: clearTimeout };",
            "vm.runInNewContext(src, sandbox, { filename: 'replay_player.js' });",
            "const testApi = window.__TEST__;",
            "function collectText(node) { var out = []; if (node.textContent) out.push(node.textContent); node.children.forEach(function (child) { out = out.concat(collectText(child)); }); return out; }",
            "function rosterSections() { return elements['board-roster'].children.map(function (section) { if (section.className !== 'roster-section') return null; var title = section.children[0] ? section.children[0].textContent : ''; var chipsNode = section.children[1]; var chips = chipsNode ? chipsNode.children.map(function (chip) { return chip.textContent; }) : []; return { title: title, chips: chips }; }).filter(Boolean); }",
        ]
        proc = subprocess.run(
            [node, "-e", "\n".join(harness + script.splitlines())],
            capture_output=True,
            text=True,
            check=False,
        )
        if proc.returncode != 0:
            self.fail(f"node failed ({proc.returncode}): {proc.stderr}")
        return json.loads(proc.stdout)

    def test_player_parses_coord_only_and_legacy_active_burrows(self):
        for needle in (
            "function parseCompactActiveBurrows(text) {",
            r"var leftover = text.replace(/\((\d+),(\d+)\)(?::([A-Za-z0-9_]+))?/g, '').replace(/,/g, '').trim();",
            r"var re = /\((\d+),(\d+)\)(?::([A-Za-z0-9_]+))?/g;",
            "var entry = { pos: { x: x, y: y } };",
            "if (m[3] !== undefined) entry.enemy_kind = normalizeEnemyKind(m[3]);",
            "return output.length ? output : null;",
        ):
            self.assertIn(needle, self.player_js)
        self.assertNotIn("output.push({ pos: { x: x, y: y }, enemy_kind: normalizeEnemyKind(m[3]) });", self.player_js)

    def test_player_active_spawn_roster_does_not_assume_enemy_kind(self):
        start = self.player_js.index("if (asList(state.active_spawns).length) {")
        end = self.player_js.index("if (!terminal && asList(state.pending_hazards).length)", start)
        body = self.player_js[start:end]
        self.assertIn("var spawnLabel = coordText(spawnPos);", body)
        self.assertIn("var spawnKind = txt(spawn.enemy_kind);", body)
        self.assertIn("if (spawnKind) {", body)
        self.assertIn("return spawnLabel;", body)
        self.assertNotIn("|| 'Enemy'", body)
        self.assertNotIn(":Enemy", body)
        self.assertNotIn("spawn_schedule", self.player_js)
        self.assertNotIn("intent_schedule", self.player_js)

    def test_player_normalizes_and_orders_leap_trait(self):
        self.assertIn("if (key === 'Leap' || key === 'leap') return 'leap';", self.player_js)
        self.assertIn("key === 'leap' ? 'leap'", self.player_js)
        self.assertIn("var order = ['flying', 'armor', 'leap'];", self.player_js)

    def test_player_js_parses_burrows_traits_and_renders_trimmed_state(self):
        trimmed_state = {
            "turn": 2,
            "max_turns": 4,
            "grid_hp": 3,
            "grid_hp_max": 3,
            "status": "PLAYING",
            "phase": "COMBAT",
            "tags": [],
            "terrain": [["plain"] * 6 for _ in range(6)],
            "units": [
                {
                    "id": "mech_a", "side": "mech", "kind": "mech_a", "hp": 3, "max_hp": 3,
                    "pos": {"x": 1, "y": 4}, "acted": False, "intent": None, "traits": ["leap"],
                },
                {
                    "id": "bug_1", "side": "enemy", "kind": "enemy", "hp": 2, "max_hp": 2,
                    "pos": {"x": 4, "y": 2}, "acted": False, "intent": None,
                },
            ],
            "active_spawns": [{"turn": 3, "pos": {"x": 4, "y": 1}}],
        }
        legacy_state = copy.deepcopy(trimmed_state)
        legacy_state["active_spawns"] = [
            {"turn": 3, "pos": {"x": 4, "y": 1}, "enemy_kind": "artillery_bug"}
        ]
        compact_new = """[TURN 2/4 | GRID_HP: 3/3 | STATUS: PLAYING]
TERRAIN: none
ACTIVE BURROWS: (2,1), (4,1)
MECHS:
- mech_a (Punch, HP=3, Move=3) at (1,4) [READY] [Traits: Leap,Flying,Armor]
ENEMIES (resolve in order):
- none
[event_seq=0]
"""
        compact_legacy = compact_new.replace(
            "ACTIVE BURROWS: (2,1), (4,1)",
            "ACTIVE BURROWS: (2,1):ArtilleryBug, (4,1):MeleeBug",
        )
        script = "\n".join([
            "const trimmedState = " + json.dumps(trimmed_state) + ";",
            "const legacyState = " + json.dumps(legacy_state) + ";",
            "const compactNew = " + json.dumps(compact_new) + ";",
            "const compactLegacy = " + json.dumps(compact_legacy) + ";",
            "testApi.renderBoardRoster(trimmedState);",
            "const trimmedSections = rosterSections();",
            "const trimmedText = collectText(elements['board-roster']);",
            "testApi.renderBoardRoster(legacyState);",
            "const legacySections = rosterSections();",
            "const parsedNew = testApi.parseCompactStatus(compactNew);",
            "const parsedLegacy = testApi.parseCompactStatus(compactLegacy);",
            "const output = {",
            "  newBurrows: testApi.parseCompactActiveBurrows('(0,0), (5,0)'),",
            "  legacyBurrows: testApi.parseCompactActiveBurrows('(2,1):ArtilleryBug, (4,1):MeleeBug'),",
            "  mixedBurrows: testApi.parseCompactActiveBurrows('(0,0), (1,1):Spitter'),",
            "  invalidBurrows: ['', '(0,0), (6,0)', '(0,0), (1,1):', '(0,0) junk', '(0,0), (1,1):Bad!'].map(function (text) { return testApi.parseCompactActiveBurrows(text); }),",
            "  traits: testApi.parseCompactTraits('Leap,Flying,Armor'),",
            "  traitKey: testApi.normalizeTraitKey('Leap'),",
            "  trimmedSections: trimmedSections,",
            "  trimmedText: trimmedText,",
            "  legacySections: legacySections,",
            "  compactNewActive: parsedNew ? parsedNew.active_spawns : null,",
            "  compactNewTraits: parsedNew ? parsedNew.units[0].traits : null,",
            "  compactLegacyActive: parsedLegacy ? parsedLegacy.active_spawns : null",
            "};",
            "process.stdout.write(JSON.stringify(output));",
        ])
        result = self.run_player_js(script)
        self.assertEqual(result["newBurrows"], [{"pos": {"x": 0, "y": 0}}, {"pos": {"x": 5, "y": 0}}])
        self.assertEqual(
            result["legacyBurrows"],
            [
                {"pos": {"x": 2, "y": 1}, "enemy_kind": "artillery_bug"},
                {"pos": {"x": 4, "y": 1}, "enemy_kind": "melee_bug"},
            ],
        )
        self.assertEqual(
            result["mixedBurrows"],
            [{"pos": {"x": 0, "y": 0}}, {"pos": {"x": 1, "y": 1}, "enemy_kind": "spitter"}],
        )
        self.assertEqual(result["invalidBurrows"], [None, None, None, None, None])
        self.assertEqual(result["traits"], ["flying", "armor", "leap"])
        self.assertEqual(result["traitKey"], "leap")
        self.assertEqual(
            [section for section in result["trimmedSections"] if section["title"] == "地洞预告"],
            [{"title": "地洞预告", "chips": ["(4,1)"]}],
        )
        self.assertIn("特性：leap", result["trimmedText"])
        self.assertEqual(
            [section for section in result["legacySections"] if section["title"] == "地洞预告"],
            [{"title": "地洞预告", "chips": ["(4,1):Artillery Bug"]}],
        )
        self.assertEqual(
            result["compactNewActive"],
            [{"pos": {"x": 2, "y": 1}}, {"pos": {"x": 4, "y": 1}}],
        )
        self.assertEqual(result["compactNewTraits"], ["flying", "armor", "leap"])
        self.assertEqual(
            result["compactLegacyActive"],
            [
                {"pos": {"x": 2, "y": 1}, "enemy_kind": "artillery_bug"},
                {"pos": {"x": 4, "y": 1}, "enemy_kind": "melee_bug"},
            ],
        )

    def test_player_uses_weapon_driven_mech_models(self):
        self.assertIn("if (weapon === 'artillery') return 'mech_b';", self.player_js)
        self.assertIn("if (weapon === 'cannon') return 'mech_c';", self.player_js)
        self.assertIn("if (weapon) return 'mech_a';", self.player_js)

    def test_player_laser_stops_at_blockers_and_previews_sim_board_changes(self):
        self.assertIn("function laserRayEnd(state, start, target) {", self.player_js)
        self.assertIn("function applyDiffToState(beforeState, diff) {", self.player_js)
        self.assertNotIn(
            "if (weapon === 'laser' || (plan.hit && plan.hit.hitType === 'edge')) targetHit = plan.attack;",
            self.player_js,
        )

    def test_player_has_grapple_and_smoke_pulse_animations(self):
        self.assertIn("VoxelBoardScene.prototype.animateGrapple =", self.player_js)
        self.assertIn("VoxelBoardScene.prototype.animateSmokePulse =", self.player_js)

    def test_player_filters_combat_and_terminal_markers(self):
        self.assertIn("function isTerminalStatus(status) {", self.player_js)
        self.assertIn("function isDeployState(state) {", self.player_js)
        self.assertIn("if (isDeployState(state) && Array.isArray(state.deploy_zone)) {", self.player_js)
        self.assertIn("if (!terminal && asList(state.pending_hazards).length)", self.player_js)

    def test_player_renders_new_terrain_and_vfx_overlays(self):
        for needle in (
            "var TILE_ASSET_KEYS = { P: 'tile_plain', W: 'tile_water', B: 'tile_building', M: 'tile_mountain', F: 'tile_forest', R: 'tile_cracked', C: 'tile_cracked_mountain', H: 'tile_chasm' };",
            "function buildInstancedFromList(voxels, size, scale, castShadow, opts) {",
            "function createVoxelOverlay(assetKey, scaleFactor, castShadow, opts) {",
            "var isTransparent = !!(o.transparent || (typeof layerOpacity === 'number' && layerOpacity < 1));",
            "var castShadow = typeChar === 'B' || typeChar === 'M' || typeChar === 'C' || typeChar === 'F';",
            "createVoxelOverlay('vfx_artillery_push', 0.92, false)",
            "createVoxelOverlay('vfx_status_smoke', 1.04, false, {",
            "createVoxelOverlay('vfx_status_fire', 0.96, false)",
            "createVoxelOverlay('vfx_status_acid', 0.98, false)",
            "createVoxelOverlay('vfx_building_reinforced', 1.0, false)",
            "createVoxelOverlay('vfx_deploy_zone', 1.0, false)",
            "createVoxelOverlay('vfx_spawn_burrow', 0.98, false)",
            "createVoxelOverlay('vfx_hazard_tidal_wave', 1.0, false, {",
            "createVoxelOverlay('vfx_unit_shield', 1.02, false, {",
            "createVoxelOverlay('vfx_unit_web', 0.96, false)",
            "ASSETS.vfx_hazard_airstrike",
            "var frameVox = airVoxels.filter(function (v) { return v[1] === 0; });",
            "beaconMesh.name = 'hoverArrow';",
            "var tideYaw = axis === 'column' ? (Math.PI / 2) : 0;",
            "shieldMesh.name = 'unit-status-SHIELD';",
            "webMesh.name = 'unit-status-WEBBED';",
            "mesh.userData.animKind = 'smoke';",
            "mesh.userData.animKind = 'fire';",
            "mesh.userData.animKind = 'acid';",
            "hazardMesh.userData.animKind = 'tide';",
            "zoneMesh.userData.animKind = 'deploy';",
            "spawnMesh.userData.animKind = 'spawn';",
            "hpMesh.userData.animKind = 'pulse';",
            "if (ak === 'smoke') {",
            "} else if (ak === 'fire') {",
            "} else if (ak === 'acid') {",
            "} else if (ak === 'tide') {",
            "} else if (ak === 'spawn') {",
            "} else if (ak === 'deploy') {",
            "} else if (ak === 'pulse') {",
        ):
            self.assertIn(needle, self.player_js)

    def test_player_prefers_event_command_over_batched_tool_call(self):
        start = self.player_js.index("function frameCommand(frame) {")
        end = self.player_js.index("function frameDescription(frame) {")
        body = self.player_js[start:end]
        self.assertLess(
            body.index("frame.stream === 'engine'"),
            body.index("isObj(frame.linked_tool_call)"),
        )

    def test_player_has_cancellable_opening_timeline_and_fallback_validation(self):
        for needle in (
            "function validateOpening(opening, finalState) {",
            "function OpeningTimeline(scene, plan, playAudio, hooks) {",
            "OpeningTimeline.prototype.tick = function (dt) {",
            "OpeningTimeline.prototype.finish = function () {",
            "state_after_opening",
            "opening-settle",
            "handoff-move",
            "step-skipped",
            "function cancelActiveOpenings() {",
            "board.cancelOpening(true);",
            "function openingStateSnapshot() {",
            "api.setTimeFrozen = function (value)",
            "api.advanceTime = function (ms)",
            "api.openingState = openingStateSnapshot;",
            "unsupported opening version",
            "step chain does not match state_after_opening",
            "final_status mismatch",
            "final mech position mismatch",
        ):
            self.assertIn(needle, self.player_js)
        self.assertIn('id="opening-overlay"', (
            render_replay.DEFAULT_TEMPLATE.parent / "replay_player.html"
        ).read_text(encoding="utf-8"))
        css_text = (
            render_replay.DEFAULT_TEMPLATE.parent / "replay_player.css"
        ).read_text(encoding="utf-8")
        for needle in (".opening-overlay", ".opening-placement.is-current", "body.terminal-frame #btn-replay-step"):
            self.assertIn(needle, css_text)

    def test_player_supports_move_to_and_attack_false_intents(self):
        for needle in (
            "function intentOrigin(state, unit) {",
            "function enemyMoveTiles(state, actor) {",
            "unit.intent.attack === false",
            "var moveTo = isObj(unit.intent) ? coord(unit.intent.move_to) : null;",
            "var origin = intentOrigin(state, unit) || current;",
            "if (!info || info.attack === false || !info.target) return;",
            "if (!info || info.attack === false || !info.target) return;\n        if (info.hitType === 'edge') return;",
            "var prefix = info.moveTo ? '移动 ' + coordText(info.moveTo) + ' → ' : '';",
            "if (info.attack === false) return prefix ? prefix + '不攻击' : '不攻击';",
        ):
            self.assertIn(needle, self.player_js)

    def test_player_plays_authoritative_end_resolution_without_stale_actors(self):
        for needle in (
            "function validateEndResolution(resolution, finalState) {",
            "function buildEndResolutionPlan(beforeState, finalState, payload) {",
            "function victimsFromResolutionDiff(beforeState, afterState, diff, hazardKind) {",
            "plan.usedResolution = true;",
            "plan.resolutionSteps = resolutionPlan.steps;",
            "if (plan.mode === 'end' && plan.usedResolution === true && Array.isArray(plan.resolutionSteps)) {",
            "self.debugAction = resDebug(step, 'hazard');",
            "self.debugAction = resDebug(step, 'spawn-blocked');",
            "self.animateEnemySpawn(step.unit, playAudio, function () {",
            "self.animateVictims(step.victims, playAudio, function () {",
            "if (finalUnit && isObj(finalUnit.intent)) animUnit.intent = finalUnit.intent;",
            "var yaw = createdMesh ? 0 : (mesh.userData.lastYaw || 0);",
            "if (createdMesh && isObj(unit.intent) && lookup(DIR_INFO, txt(unit.intent.dir))) yaw = DIR_INFO[txt(unit.intent.dir)].yaw;",
            "shooterMesh.rotation.y = aimYaw;",
            "shooterMesh.userData.lastYaw = aimYaw;",
        ):
            self.assertIn(needle, self.player_js)
        self.assertNotIn("self.animateEnemyTurns(", self.player_js)
        self.assertIn("VoxelBoardScene.prototype.animateEnemyTurns = function (state, playAudio, onDone) {", self.player_js)

    def test_player_resolution_plan_attributes_damage_and_uses_final_spawn_yaw(self):
        script = [
            "function clone(value) { return JSON.parse(JSON.stringify(value)); }",
            "function coord(x, y) { return { x: x, y: y }; }",
            "function makeUnit(id, side, kind, hp, x, y, intent, moveRange) {",
            "  return { id: id, side: side, kind: kind, hp: hp, max_hp: hp, pos: coord(x, y), intent: intent || null, statuses: [], traits: [], move_range: moveRange === undefined ? 3 : moveRange };",
            "}",
            "function makeState(units) {",
            "  return { turn: 1, max_turns: 3, grid_hp: 5, grid_hp_max: 5, status: 'PLAYING', terrain: Array.from({ length: 6 }, function () { return Array(6).fill('plain'); }), units: units, building_hp: [], tile_statuses: [], active_spawns: [], pending_hazards: [], tags: [] };",
            "}",
            "function diff(parts) {",
            "  const base = { grid_hp_before: 5, grid_hp_after: 5, damage: [], displacements: [], deaths: [], threat_building_before: 0, threat_building_after: 0, threat_ids_before: [], threat_ids_after: [], tags: [], terrain_changes: [], unit_status_changes: [], tile_status_changes: [], spawned_units: [] };",
            "  return Object.assign(base, parts || {});",
            "}",
            "const mechA = makeUnit('mech_a', 'mech', 'mech_a', 3, 3, 3, null, 3);",
            "const mechC = makeUnit('mech_c', 'mech', 'mech_c', 3, 5, 5, null, 3);",
            "const bugN3 = makeUnit('bug_n3', 'enemy', 'melee_bug', 1, 3, 2, { order: 1, kind: 'melee', damage: 1, dir: 'south', move_to: coord(3, 2) }, 3);",
            "const bugSpit = makeUnit('bug_spit', 'enemy', 'spitter', 2, 3, 0, { order: 2, kind: 'projectile', damage: 1, dir: 'south', move_to: coord(3, 0) }, 2);",
            "const oldSpawn = makeUnit('spawn_t2_1_2', 'enemy', 'melee_bug', 2, 1, 2, null, 3);",
            "const before = makeState([mechA, mechC, bugN3, bugSpit, oldSpawn]);",
            "const afterHazardUnits = clone(before.units).filter(function (u) { return u.id !== 'bug_n3'; });",
            "afterHazardUnits.find(function (u) { return u.id === 'spawn_t2_1_2'; }).hp = 1;",
            "const afterHazard = makeState(afterHazardUnits);",
            "const afterEnemy = clone(afterHazard);",
            "afterEnemy.units.find(function (u) { return u.id === 'mech_a'; }).hp = 2;",
            "const afterBlocked = makeState(clone(afterEnemy.units));",
            "afterBlocked.units.find(function (u) { return u.id === 'mech_c'; }).hp = 2;",
            "const afterSpawned = makeState(clone(afterBlocked.units));",
            "afterSpawned.units.push(makeUnit('spawn_t3_0_5', 'enemy', 'melee_bug', 2, 0, 5, null, 3));",
            "const finalState = clone(afterSpawned);",
            "finalState.units.find(function (u) { return u.id === 'spawn_t3_0_5'; }).intent = { order: 1, kind: 'melee', damage: 1, dir: 'east', move_to: coord(1, 5) };",
            "const resolution = { version: 1, state_before_resolution: before, steps: [",
            "  { kind: 'hazard', result: 'resolved', hazard: { kind: 'airstrike', turn: 1, targets: [coord(3, 2), coord(1, 2)], damage: 1 }, state_after: afterHazard, diff: diff({ damage: [",
            "    { unit_id: 'bug_n3', side: 'enemy', hp_before: 1, hp_after: 0, damage: 1, killed: true, from: coord(3, 2) },",
            "    { unit_id: 'spawn_t2_1_2', side: 'enemy', hp_before: 2, hp_after: 1, damage: 1, killed: false, from: coord(1, 2) }",
            "  ], deaths: [{ unit_id: 'bug_n3', side: 'enemy', pos: coord(3, 2) }] }) },",
            "  { kind: 'enemy', actor_id: 'bug_n3', intent: bugN3.intent, result: 'skipped', skip_reason: 'dead' },",
            "  { kind: 'enemy', actor_id: 'bug_spit', intent: bugSpit.intent, result: 'resolved', state_after: afterEnemy, diff: diff({ damage: [",
            "    { unit_id: 'mech_a', side: 'mech', hp_before: 3, hp_after: 2, damage: 1, killed: false, from: coord(3, 3) }",
            "  ] }) },",
            "  { kind: 'spawn', unit_id: 'spawn_t3_5_5', pos: coord(5, 5), enemy_kind: 'melee_bug', result: 'blocked', occupant_id: 'mech_c', state_after: afterBlocked, diff: diff({ damage: [",
            "    { unit_id: 'mech_c', side: 'mech', hp_before: 3, hp_after: 2, damage: 1, killed: false, from: coord(5, 5) }",
            "  ] }) },",
            "  { kind: 'spawn', unit_id: 'spawn_t3_0_5', pos: coord(0, 5), enemy_kind: 'melee_bug', result: 'spawned', state_after: afterSpawned, diff: diff({ spawned_units: [{ unit_id: 'spawn_t3_0_5', pos: coord(0, 5), enemy_kind: 'melee_bug' }] }) },",
            "  { kind: 'burn', result: 'resolved', state_after: finalState, diff: diff() }",
            "] };",
            "const plan = testApi.buildEndResolutionPlan(before, finalState, { resolution: resolution });",
            "const invalidVersion = testApi.validateEndResolution(Object.assign({}, resolution, { version: 3 }), finalState);",
            "const validVersion2 = testApi.validateEndResolution(Object.assign({}, resolution, { version: 2 }), finalState);",
            "const invalidSteps = testApi.validateEndResolution(Object.assign({}, resolution, { steps: null }), finalState);",
            "const badEnd = testApi.buildEndResolutionPlan(before, finalState, { resolution: Object.assign({}, resolution, { version: 3 }) });",
            "const unreachable = makeUnit('bug_spit', 'enemy', 'spitter', 2, 2, 0, { kind: 'projectile', dir: 'south', move_to: coord(5, 0), attack: true }, 2);",
            "const unreachableState = makeState([unreachable]);",
            "const reachable = clone(unreachable);",
            "reachable.intent.move_to = coord(3, 0);",
            "const blocked = clone(unreachable);",
            "blocked.intent.move_to = coord(4, 0);",
            "const blockedMech = makeUnit('mech_a', 'mech', 'mech_a', 3, 4, 0, null, 3);",
            "const blockedState = makeState([blocked, blockedMech]);",
            "const output = {",
            "  plan: { ok: plan.ok, steps: plan.steps.map(function (s) { return { kind: s.kind, action: s.action || null, skipped: !!s.skipped, actorId: s.actorId || s.spawnId || null, hasAttack: !!s.hasAttack, attackKind: s.attackKind || null, target: s.target || null, landing: s.landing || null, move: s.move || null, victims: (s.victims || []).map(function (v) { return { id: v.unitId, outcome: v.outcome || null }; }), occupantId: s.occupantId || null, unitIntent: s.unit && s.unit.intent ? s.unit.intent.dir : null, unitPos: s.unit ? s.unit.pos : null }; }) },",
            "  invalidVersion: invalidVersion.ok, validVersion2: validVersion2.ok, invalidSteps: invalidSteps.ok, badEnd: badEnd.ok,",
            "  intent: { unreachable: testApi.intentOrigin(unreachableState, unreachable), unreachableTarget: testApi.computeIntent(unreachableState, unreachable).target, reachable: testApi.intentOrigin(unreachableState, reachable), blocked: testApi.intentOrigin(blockedState, blocked) }",
            "};",
            "process.stdout.write(JSON.stringify(output));",
        ]
        result = self.run_player_js("\n".join(script))
        self.assertTrue(result["plan"]["ok"])
        steps = result["plan"]["steps"]
        self.assertEqual([step["kind"] for step in steps], ["hazard", "enemy", "enemy", "spawn", "spawn", "burn"])
        self.assertEqual([step["action"] for step in steps], [None, None, None, "blocked", "spawned", None])
        hazard_victims = {victim["id"]: victim["outcome"] for victim in steps[0]["victims"]}
        self.assertEqual(hazard_victims, {"bug_n3": "shatter", "spawn_t2_1_2": "hit"})
        self.assertTrue(steps[1]["skipped"])
        self.assertEqual(steps[1]["actorId"], "bug_n3")
        enemy = steps[2]
        self.assertEqual(enemy["actorId"], "bug_spit")
        self.assertTrue(enemy["hasAttack"])
        self.assertEqual(enemy["attackKind"], "projectile")
        self.assertEqual(enemy["target"], {"x": 3, "y": 3})
        self.assertEqual(enemy["landing"], {"x": 3, "y": 0})
        self.assertEqual([victim["id"] for victim in enemy["victims"]], ["mech_a"])
        self.assertEqual(steps[3]["occupantId"], "mech_c")
        self.assertEqual([victim["id"] for victim in steps[3]["victims"]], ["mech_c"])
        self.assertEqual(steps[4]["unitIntent"], "east")
        self.assertEqual(steps[4]["unitPos"], {"x": 0, "y": 5})
        self.assertFalse(result["invalidVersion"])
        self.assertTrue(result["validVersion2"])
        self.assertFalse(result["invalidSteps"])
        self.assertFalse(result["badEnd"])
        self.assertEqual(result["intent"]["unreachable"], {"x": 2, "y": 0})
        self.assertEqual(result["intent"]["unreachableTarget"], {"x": 2, "y": 5})
        self.assertEqual(result["intent"]["reachable"], {"x": 3, "y": 0})
        self.assertEqual(result["intent"]["blocked"], {"x": 2, "y": 0})

    def test_player_resolution_plan_plays_version_two_start_move_and_web(self):
        script = [
            "function clone(value) { return JSON.parse(JSON.stringify(value)); }",
            "function coord(x, y) { return { x: x, y: y }; }",
            "function makeUnit(id, side, kind, hp, x, y, intent, moveRange, statuses) {",
            "  return { id: id, side: side, kind: kind, hp: hp, max_hp: hp, pos: coord(x, y), intent: intent || null, statuses: statuses || [], traits: [], move_range: moveRange === undefined ? 3 : moveRange };",
            "}",
            "function makeState(units) {",
            "  return { turn: 2, max_turns: 3, grid_hp: 5, grid_hp_max: 5, status: 'PLAYING', terrain: Array.from({ length: 6 }, function () { return Array(6).fill('plain'); }), units: units, building_hp: [], tile_statuses: [], active_spawns: [], pending_hazards: [], tags: [] };",
            "}",
            "function diff(parts) {",
            "  const base = { grid_hp_before: 5, grid_hp_after: 5, damage: [], displacements: [], deaths: [], threat_building_before: 0, threat_building_after: 0, threat_ids_before: [], threat_ids_after: [], tags: [], terrain_changes: [], unit_status_changes: [], tile_status_changes: [], spawned_units: [] };",
            "  return Object.assign(base, parts || {});",
            "}",
            "const mechA = makeUnit('mech_a', 'mech', 'mech_a', 3, 3, 3, null, 3, []);",
            "const bugWeb = makeUnit('bug_web', 'enemy', 'webber', 2, 4, 2, { order: 1, kind: 'melee', damage: 1, dir: 'south', move_to: coord(3, 2), attack: true }, 3, []);",
            "const before = makeState([mechA, bugWeb]);",
            "const afterBug = clone(bugWeb); afterBug.pos = coord(3, 2); afterBug.intent = { order: 1, kind: 'melee', damage: 1, dir: 'south', attack: true };",
            "const afterMech = clone(mechA); afterMech.statuses = ['WEBBED'];",
            "const after = makeState([afterMech, afterBug]);",
            "const resolution = { version: 2, state_before_resolution: before, steps: [",
            "  { kind: 'start', actor_id: 'bug_web', intent: afterBug.intent, result: 'resolved', state_after: after, diff: diff({",
            "    displacements: [{ unit_id: 'bug_web', from: coord(4, 2), to: coord(3, 2) }],",
            "    unit_status_changes: [{ unit_id: 'mech_a', status: 'WEBBED', change: 'added' }]",
            "  }) }",
            "] };",
            "const validation = testApi.validateEndResolution(resolution, after);",
            "const plan = testApi.buildEndResolutionPlan(before, after, { resolution: resolution });",
            "const step = plan.steps && plan.steps[0];",
            "process.stdout.write(JSON.stringify({ validation: validation.ok, ok: plan.ok, kind: step && step.kind, actorId: step && step.actorId, move: step && step.move, start: step && step.start, landing: step && step.landing, webTargets: step && step.webTargets }));",
        ]
        result = self.run_player_js("\n".join(script))
        self.assertTrue(result["validation"])
        self.assertTrue(result["ok"])
        self.assertEqual(result["kind"], "start")
        self.assertEqual(result["actorId"], "bug_web")
        self.assertEqual(
            result["move"],
            {"from": {"x": 4, "y": 2}, "to": {"x": 3, "y": 2}},
        )
        self.assertEqual(result["start"], {"x": 4, "y": 2})
        self.assertEqual(result["landing"], {"x": 3, "y": 2})
        self.assertEqual(result["webTargets"], ["mech_a"])

    def test_player_sequences_enemy_actions_and_opening_moves(self):
        for needle in (
            "function computeEndActions(beforeState, afterState, diff) {",
            "function attackEffectsFor(beforeState, afterState, diff, actorId, target, kind, used) {",
            "plan.endActions = endActions.actions;",
            "key: 'step-move'",
            "scene.startOpeningStepMove(stepSchedule.actorId, moveFrom, landing, self.playAudio);",
            "scene.updateOpeningStepMove(t);",
            "scene.finishOpeningStepMove(stepSchedule.actorId, landing);",
            "self.debugAction = { phase: 'restore', actorId: id };",
            "self.debugAction = actionDebug(action, 'impact');",
            "return { actions: actions, remainingVictims: remaining.list, remainingTerrain: remainingTerrain, shots: shots, moves: moves };",
        ):
            self.assertIn(needle, self.player_js)

    def test_player_opening_schedule_uses_authoritative_steps_and_final_handoff(self):
        self.assertIn("plan.openingSchedule = openingSchedule(validation.opening, displayState);", self.player_js)
        self.assertIn("plan.openingBoundaries = openingBoundaries(validation.opening, plan.openingSchedule);", self.player_js)
        self.assertIn("scene.beginOpeningReposition(opening, schedule.reposition);", self.player_js)
        self.assertIn("scene.beginOpeningHandoffMove(opening, finalState, schedule.handoffMove);", self.player_js)
        self.assertIn("scene.syncState(afterOpeningSanitized);", self.player_js)
        self.assertIn("scene.syncState(finalState);", self.player_js)
        self.assertIn("function buildOpeningDroppedState(opening) {", self.player_js)
        self.assertIn("function buildOpeningRevealState(opening, finalState) {", self.player_js)
        self.assertIn("function buildOpeningStepPlan(prevState, step) {", self.player_js)
        self.assertIn("var artTarget = coord(intent.target);", self.player_js)
        self.assertIn("var hit = traceRayHit(prevState, origin, dir);", self.player_js)
        self.assertIn("if (openingPlaying) {", self.player_js)
        self.assertIn("function handleOpeningStage(frame, plan, stage, state) {", self.player_js)
        self.assertIn("function handleOpeningComplete(frame, plan, stage) {", self.player_js)
        self.assertIn("schedule.placement * placementCount", self.player_js)
        self.assertIn("playAccumulator = 0;", self.player_js)

    def test_player_resolves_cold_war_team_palettes_and_unit_overrides(self):
        script = [
            "const output = {",
            "  keys: Object.keys(testApi.teamPalettes).sort(),",
            "  steel: testApi.resolveTeamPalette('p1', 'steel_blue'),",
            "  crimson: testApi.resolveTeamPalette('p2', 'steel_blue'),",
            "  ochre: testApi.resolveTeamPalette('p3', 'steel_blue'),",
            "  olive: testApi.resolveTeamPalette('p4', 'steel_blue'),",
            "  numbered: testApi.resolveTeamPalette(2, 'steel_blue'),",
            "  fallback: testApi.resolveTeamPalette('not-a-palette', 'ochre_amber'),",
            "  custom: testApi.resolveTeamPalette('#336699', 'steel_blue'),",
            "  shortHex: testApi.resolveTeamPalette('#abc', 'steel_blue'),",
            "  unitTeamColor: testApi.resolveUnitTeamPalette({ team_color: 'p2' }),",
            "  unitTeam: testApi.resolveUnitTeamPalette({ team: 'ochre_amber' }),",
            "  unitTeamId: testApi.resolveUnitTeamPalette({ team_id: 4 }),",
            "  unitPlayerId: testApi.resolveUnitTeamPalette({ player_id: 3 }),",
            "  unitPlayer: testApi.resolveUnitTeamPalette({ player: 'p4' }),",
            "  unitColor: testApi.resolveUnitTeamPalette({ color: '#ff5500' }),",
            "  unitDefault: testApi.resolveUnitTeamPalette({}),",
            "  explicitSpec: testApi.extractExplicitTeamSpec({ player_id: 'p3' }),",
            "  missingSpec: testApi.extractExplicitTeamSpec({ id: 'mech_a' })",
            "};",
            "process.stdout.write(JSON.stringify(output));",
        ]
        result = self.run_player_js("\n".join(script))
        self.assertEqual(result["keys"], ["ochre_amber", "olive_teal", "rust_crimson", "steel_blue"])
        palettes = {
            "steel_blue": {"key": "steel_blue", "label": "P1 战术钢蓝", "team_base": "#4d6b85", "team_light": "#6787a3", "team_dark": "#364d61"},
            "rust_crimson": {"key": "rust_crimson", "label": "P2 锈红军团", "team_base": "#8a413b", "team_light": "#a6564f", "team_dark": "#662c28"},
            "ochre_amber": {"key": "ochre_amber", "label": "P3 荒漠赭黄", "team_base": "#a68646", "team_light": "#bfa05e", "team_dark": "#7d6230"},
            "olive_teal": {"key": "olive_teal", "label": "P4 侦察橄榄", "team_base": "#4d705c", "team_light": "#658a75", "team_dark": "#365242"},
        }
        self.assertEqual(result["steel"], palettes["steel_blue"])
        self.assertEqual(result["crimson"], palettes["rust_crimson"])
        self.assertEqual(result["ochre"], palettes["ochre_amber"])
        self.assertEqual(result["olive"], palettes["olive_teal"])
        self.assertEqual(result["numbered"], palettes["rust_crimson"])
        self.assertEqual(result["fallback"], palettes["ochre_amber"])
        self.assertEqual(
            result["custom"],
            {"key": "#336699", "label": "#336699", "team_base": "#336699", "team_light": "#6088af", "team_dark": "#25496e"},
        )
        self.assertEqual(
            result["shortHex"],
            {"key": "#aabbcc", "label": "#aabbcc", "team_base": "#aabbcc", "team_light": "#bdcad7", "team_dark": "#7a8793"},
        )
        self.assertEqual(result["unitTeamColor"], palettes["rust_crimson"])
        self.assertEqual(result["unitTeam"], palettes["ochre_amber"])
        self.assertEqual(result["unitTeamId"], palettes["olive_teal"])
        self.assertEqual(result["unitPlayerId"], palettes["ochre_amber"])
        self.assertEqual(result["unitPlayer"], palettes["olive_teal"])
        self.assertEqual(
            result["unitColor"],
            {"key": "#ff5500", "label": "#ff5500", "team_base": "#ff5500", "team_light": "#ff7a38", "team_dark": "#b83d00"},
        )
        self.assertEqual(result["unitDefault"], palettes["steel_blue"])
        self.assertEqual(result["explicitSpec"], "p3")
        self.assertIsNone(result["missingSpec"])


DEMO_LEVEL_IDS = (
    "01_water_kill",
    "02_friendly_fire",
    "03_artillery_split",
    "04_body_block",
    "05_chain_combo",
)

DEMO_LEVEL_EXPECTATIONS = {
    "01_water_kill": {
        "frames": 10,
        "boards": 10,
        "score": 175,
        "tags": ["WATER_KILL", "CLEAN_HANDS"],
        "steps": [("bug_open", "resolved")],
    },
    "02_friendly_fire": {
        "frames": 8,
        "boards": 8,
        "score": 175,
        "tags": ["FRIENDLY_FIRE", "CLEAN_HANDS"],
        "steps": [("bug_shooter", "resolved"), ("bug_target", "skipped")],
    },
    "03_artillery_split": {
        "frames": 11,
        "boards": 11,
        "score": 205,
        "tags": ["MULTI_SAVE", "CHAIN_COMBO", "CLEAN_HANDS", "SPAWN_BLOCK"],
        "steps": [("bug_open", "resolved")],
    },
    "04_body_block": {
        "frames": 10,
        "boards": 10,
        "score": 190,
        "tags": ["BODY_BLOCK", "CLEAN_HANDS", "SPAWN_BLOCK"],
        "steps": [("bug_shooter", "resolved")],
    },
    "05_chain_combo": {
        "frames": 10,
        "boards": 10,
        "score": 205,
        "tags": ["WATER_KILL", "CHAIN_COMBO", "CLEAN_HANDS", "SPAWN_BLOCK"],
        "steps": [("bug_open", "resolved"), ("bug_chain", "resolved")],
    },
}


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

    def test_demo_fixtures_include_new_levels_and_opening_deploys(self):
        for level_id in DEMO_LEVEL_IDS:
            with self.subTest(level=level_id):
                expected = DEMO_LEVEL_EXPECTATIONS[level_id]
                fixture = TESTS_DIR / "fixtures" / f"{level_id}_demo_replay.jsonl"
                records, errors = render_replay.load_replay_records(fixture)
                self.assertEqual(errors, [])
                payload = render_replay.build_player_payload(records, title=f"{level_id} · 演示回放")
                self.assertEqual(len(payload["frames"]), expected["frames"])
                self.assertEqual(len(payload["boards"]), expected["boards"])
                self.assertEqual(payload["overview"]["total_score"], expected["score"])
                self.assertEqual(payload["overview"]["tags"], expected["tags"])
                deploy_frames = [
                    frame for frame in payload["frames"]
                    if frame["stream"] == "engine" and frame["engine"]["event_type"] == "deploy"
                ]
                self.assertEqual(len(deploy_frames), 1)
                deploy_frame = deploy_frames[0]
                self.assertTrue(deploy_frame["board_changed"])
                deploy_payload = deploy_frame["engine"]["payload"]
                self.assertEqual(set(deploy_payload["placements"]), {"mech_a", "mech_b", "mech_c"})
                opening = deploy_payload["opening"]
                self.assertEqual(opening["version"], 1)
                self.assertEqual(opening["final_status"], "PLAYING")
                self.assertEqual(
                    [(step["actor_id"], step["result"]) for step in opening["steps"]],
                    expected["steps"],
                )
                self.assertIn("state_after_opening", opening)
                self.assertEqual([entry["unit_id"] for entry in opening["placements"]], ["mech_a", "mech_b", "mech_c"])
                deploy_record = next(
                    record for record in records
                    if record["stream"] == "engine" and record["data"]["event_type"] == "deploy"
                )
                command = deploy_record["data"]["linked_tool_call"]["arguments"]["command"]
                self.assertTrue(command.startswith("itb deploy --pos mech_a="), command)
                self.assertIn("--pos mech_b=", command)
                self.assertIn("--pos mech_c=", command)
                self.assertIn("--thought ", command)

    def test_demo_bundle_matches_builtin_levels_and_is_sanitized(self):
        bundle = render_replay._load_demo_bundle(render_replay.DEFAULT_DEMOS)
        self.assertEqual(bundle["schema_version"], 1)
        self.assertEqual([scenario["id"] for scenario in bundle["scenarios"]], list(DEMO_LEVEL_IDS))
        for scenario in bundle["scenarios"]:
            expected = DEMO_LEVEL_EXPECTATIONS[scenario["id"]]
            self.assertEqual(scenario["title"], f"{scenario['id']} · 演示回放")
            payload = scenario["payload"]
            self.assertEqual(payload["overview"]["level_id"], scenario["id"])
            self.assertEqual(payload["overview"]["status"], "WIN")
            self.assertEqual(payload["overview"]["total_score"], expected["score"])
            self.assertEqual(payload["overview"]["tags"], expected["tags"])
            self.assertEqual(len(payload["frames"]), expected["frames"])
            self.assertEqual(len(payload["boards"]), expected["boards"])
            self.assertTrue(payload["frames"])
            self.assertTrue(payload["boards"])
            opening_frames = [
                frame for frame in payload["frames"]
                if frame["stream"] == "engine" and frame["engine"]["event_type"] == "deploy"
                and "opening" in frame["engine"]["payload"]
            ]
            self.assertEqual(len(opening_frames), 1)
            self.assertEqual(opening_frames[0]["engine"]["payload"]["opening"]["version"], 1)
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


class ColdWarTeamColorTests(unittest.TestCase):
    def test_mech_assets_have_team_color_masks_and_player_wiring(self):
        assets_dir = Path(__file__).resolve().parents[1] / "assets"
        all_assets = json.loads((assets_dir / "json" / "all_assets.json").read_text(encoding="utf-8"))
        for mech in ("mech_a", "mech_b", "mech_c"):
            self.assertIn(mech, all_assets)
            slots = {v[5] for v in all_assets[mech]["voxels"] if len(v) >= 6 and v[5]}
            self.assertEqual(slots, {"team_base", "team_light", "team_dark"})
            self.assertTrue((assets_dir / "vox" / f"{mech}.vox").is_file())
            self.assertTrue((assets_dir / "glb" / f"{mech}.glb").is_file())

        html_text = render_replay.render_player_html(render_replay.build_player_payload(
            [{"stream": "pi", "kind": "assistant", "data": {"text": "ok"}, "replay_seq": 1}],
            title="Team Color Check",
        ))
        for token in (
            'id="team-color-select"',
            "TEAM_COLOR_PALETTES",
            "applyTeamPaletteToObject",
            "setTeamColor",
            "ITB_SET_TEAM_COLOR",
        ):
            self.assertIn(token, html_text)

    def test_mech_assets_keep_steel_blue_defaults_for_team_slots(self):
        assets_dir = Path(__file__).resolve().parents[1] / "assets"
        all_assets = json.loads((assets_dir / "json" / "all_assets.json").read_text(encoding="utf-8"))
        defaults = {"team_base": "#4d6b85", "team_light": "#6787a3", "team_dark": "#364d61"}
        for mech in ("mech_a", "mech_b", "mech_c"):
            counts = {slot: 0 for slot in defaults}
            for voxel in all_assets[mech]["voxels"]:
                if len(voxel) >= 6 and voxel[5] in defaults:
                    self.assertEqual(voxel[3], defaults[voxel[5]], f"{mech} {voxel}")
                    counts[voxel[5]] += 1
            self.assertTrue(all(count > 0 for count in counts.values()), f"{mech} {counts}")

    def test_player_joint_split_matches_new_mechs_and_all_call_sites(self):
        player_js = (render_replay.DEFAULT_TEMPLATE.parent / "replay_player.js").read_text(encoding="utf-8")
        for needle in (
            "function createArticulatedUnit(kind, unitOrTeam) {",
            "if (v[0] <= 2 && v[2] >= 5 && v[1] >= 4 && v[1] <= 6) fistVox.push(v);",
            "var isBarrelSteel = !v[5] && (v[3] === '#434a54' || v[3] === '#2b3038' || v[3] === '#5d6673' || v[3] === '#7c8694'",
            "if (v[1] >= 7 && v[2] >= 6 && isBarrelSteel) barrelVox.push(v);",
            "var isCannonSteel = !v[5] && (v[3] === '#434a54' || v[3] === '#2b3038' || v[3] === '#5d6673' || v[3] === '#7c8694'",
            "if (v[1] >= 5 && v[2] >= 7 && isCannonSteel) tankBarrelVox.push(v);",
        ):
            self.assertIn(needle, player_js)
        owners = {
            "addGhost": player_js.index("VoxelBoardScene.prototype.addGhost ="),
            "startOpeningDrop": player_js.index("VoxelBoardScene.prototype.startOpeningDrop ="),
            "commitState": player_js.index("VoxelBoardScene.prototype.commitState ="),
            "animateEnemySpawn": player_js.index("VoxelBoardScene.prototype.animateEnemySpawn ="),
            "restorePreviewUnits": player_js.index("VoxelBoardScene.prototype.restorePreviewUnits ="),
        }
        calls = list(re.finditer(r"createArticulatedUnit\(kind, (snapshot|unit)\)", player_js))
        self.assertEqual(len(calls), 5)
        self.assertNotIn("createArticulatedUnit(kind)", player_js)
        seen = {}
        for match in calls:
            owner = max((pos, name) for name, pos in owners.items() if pos < match.start())[1]
            seen[owner] = match.group(1)
        self.assertEqual(
            seen,
            {
                "addGhost": "snapshot",
                "startOpeningDrop": "snapshot",
                "commitState": "unit",
                "animateEnemySpawn": "unit",
                "restorePreviewUnits": "unit",
            },
        )

    def test_player_maps_team_slots_in_place_and_exposes_api(self):
        player_js = (render_replay.DEFAULT_TEMPLATE.parent / "replay_player.js").read_text(encoding="utf-8")
        for needle in (
            "var teamPalette = o.teamPalette || null;",
            "var teamSlot = v.length >= 6 && typeof v[5] === 'string' ? v[5] : '';",
            "var hexColor = (teamSlot && teamPalette && teamPalette[teamSlot]) ? teamPalette[teamSlot] : v[3];",
            "if (teamSlots.length) im.userData.teamSlots = teamSlots;",
            "function applyTeamPaletteToObject(root, palette) {",
            "node.setColorAt(entry.index, tmpCol);",
            "if (node.instanceColor) node.instanceColor.needsUpdate = true;",
            "var fields = ['team_color', 'teamColor', 'team_palette', 'teamPalette', 'team', 'team_id', 'teamId', 'player_id', 'playerId', 'player', 'color'];",
            "api.setTeamColor = setTeamColor;",
            "api.setUnitTeamColor = setUnitTeamColor;",
            "api.getTeamColor = function () { return activeTeamColorKey; };",
            "api.teamPalettes = TEAM_COLOR_PALETTES;",
            "window.ITB_SET_TEAM_COLOR = setTeamColor;",
        ):
            self.assertIn(needle, player_js)
        html_text = render_replay.render_player_html(render_replay.build_player_payload(
            [{"stream": "pi", "kind": "assistant", "data": {"text": "ok"}, "replay_seq": 1}],
            title="Team Palette Check",
        ))
        for value, label in (
            ("steel_blue", "P1 战术钢蓝"),
            ("rust_crimson", "P2 锈红军团"),
            ("ochre_amber", "P3 荒漠赭黄"),
            ("olive_teal", "P4 侦察橄榄"),
        ):
            self.assertIn(f'<option value="{value}">{label}</option>', html_text)
        for token in ("setUnitTeamColor", "getTeamColor", "teamPalettes", "#4d6b85", "#8a413b", "#a68646", "#4d705c"):
            self.assertIn(token, html_text)


if __name__ == "__main__":
    unittest.main()
