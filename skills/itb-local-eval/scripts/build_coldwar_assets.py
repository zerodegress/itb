#!/usr/bin/env python3
"""Build Cold War 1980s military sci-fi voxel assets (JSON, VOX, GLB) for ITB replay."""

from __future__ import annotations

import json
import math
import struct
from pathlib import Path
from typing import Any

SKILL_DIR = Path(__file__).resolve().parent.parent
ASSETS_DIR = SKILL_DIR / "assets"
JSON_DIR = ASSETS_DIR / "json"
VOX_DIR = ASSETS_DIR / "vox"
GLB_DIR = ASSETS_DIR / "glb"

# ---------------------------------------------------------------------------
# Color palettes (desaturated Cold War 1980s military sci-fi)
# ---------------------------------------------------------------------------
# Neutral gunmetal / cast steel chassis (shared by all player mechs)
C_METAL_DARK = "#2b3038"     # deep treads, inner joints, barrels, recesses
C_METAL_MID = "#434a54"      # primary gunmetal hull
C_METAL_LIGHT = "#5d6673"    # upper bevels, cast steel highlights
C_METAL_BRIGHT = "#7c8694"   # pistons, muzzle rims, radar mast, steel accents
C_VISOR_AMBER = "#d99b38"    # recessed optical slit (emissive=1)
C_HAZARD_DARK = "#3a352c"    # weathered trim

# Default Team Color (Player 1: Tactical Steel-Blue)
# Voxels with team_slot in ('team_base', 'team_light', 'team_dark') are dynamically
# recolored in replay_player.js while keeping a clean default in VOX/GLB/JSON.
C_TEAM_DARK = "#364d61"
C_TEAM_BASE = "#4d6b85"
C_TEAM_LIGHT = "#6787a3"

# Enemy bio-mechanical chitinous horror palette (zero cartoon purple/neon-green)
C_CHITIN_VOID = "#232225"    # obsidian legs / deep underside
C_CHITIN_DARK = "#373438"    # charcoal basalt carapace
C_CHITIN_MID = "#524640"     # weathered umber-iron plates
C_CHITIN_RUST = "#6e4e3e"    # oxidized rust-sienna armor ridges
C_BONE_ASH = "#a9a295"       # serrated calcified mandibles
C_EYE_AMBER = "#c88a2e"      # dull amber compound eye slit (emissive=1)
C_SAC_DARK = "#7d7a36"       # sickly olive-ochre bio-mortar sac base (emissive=1)
C_SAC_BRIGHT = "#a89f44"     # pressurized chemical-ochre crest (emissive=1)

# Cold War terrain tile palette
C_SOIL_DEEP = "#3a322b"      # subterranean cutaway bottom
C_SOIL_MID = "#4d433a"       # subterranean soil layer
C_CONCRETE_DARK = "#585c61"  # shadowed concrete / foundation
C_CONCRETE_MID = "#767a7e"   # weathered brutalist concrete
C_CONCRETE_LIGHT = "#909498" # concrete highlight / slab edge
C_TUNDRA_DARK = "#5e6357"    # compacted tundra olive-gray
C_TUNDRA_MID = "#6d7265"     # tundra earth top
C_TUNDRA_TRACK = "#52564c"   # tank tread / weathered earth mark
C_GRASS_DARK = "#485845"     # shadowed overcast steppe grass
C_GRASS_MID = "#586b54"      # desaturated cold-climate military field grass
C_GRASS_LIGHT = "#677a61"    # weathered sage grass tuft highlight
C_GRASS_DRY = "#6c6f59"      # dry northern grass / lichen fleck
C_RUST_STEEL = "#6d4c3d"     # rusted pipes / rebar / I-beams
C_HAZARD_YEL = "#b59642"     # faded industrial hazard stripe
C_PINE_TRUNK = "#43342a"     # boreal tree trunk
C_PINE_DARK = "#2d3d32"      # deep taiga pine
C_PINE_MID = "#3b4f40"       # mid taiga pine
C_PINE_LIGHT = "#4c6250"     # sunlit taiga tip
C_WATER_DEEP = "#2b454e"     # deep industrial coolant / cold sea
C_WATER_MID = "#395a64"      # mid water basin
C_WATER_FOAM = "#8ea3a8"     # muted pale-gray ripple
C_ROCK_DARK = "#3d4248"      # dark basalt shadow
C_ROCK_MID = "#565c64"       # basalt body
C_ROCK_LIGHT = "#737a82"     # slate ridge
C_FROST = "#a3aab0"          # sparse cold frost dusting
C_VOID_BLACK = "#111418"     # abyssal fissure / chasm void
C_VOID_RIM = "#25272b"       # fractured abyss wall
C_BLDG_DOOR = "#2e343c"      # blast shutter door
C_BLDG_WIN = "#cf9b46"       # muted warm-amber slit window (emissive=1)


class VoxelCanvas:
    """Helper to build a deduplicated 3D voxel model."""

    def __init__(self, sx: int, sy: int, sz: int) -> None:
        self.sx = sx
        self.sy = sy
        self.sz = sz
        # (x, y, z) -> (hex_color, emissive, team_slot)
        self.cells: dict[tuple[int, int, int], tuple[str, int, str | None]] = {}

    def set(
        self,
        x: int,
        y: int,
        z: int,
        color: str,
        emissive: int = 0,
        team: str | None = None,
    ) -> None:
        if 0 <= x < self.sx and 0 <= y < self.sy and 0 <= z < self.sz:
            self.cells[(x, y, z)] = (color, 1 if emissive else 0, team)

    def clear(self, x: int, y: int, z: int) -> None:
        self.cells.pop((x, y, z), None)

    def box(
        self,
        x0: int,
        x1: int,
        y0: int,
        y1: int,
        z0: int,
        z1: int,
        color: str,
        emissive: int = 0,
        team: str | None = None,
    ) -> None:
        for x in range(x0, x1 + 1):
            for y in range(y0, y1 + 1):
                for z in range(z0, z1 + 1):
                    self.set(x, y, z, color, emissive, team)

    def clear_box(self, x0: int, x1: int, y0: int, y1: int, z0: int, z1: int) -> None:
        for x in range(x0, x1 + 1):
            for y in range(y0, y1 + 1):
                for z in range(z0, z1 + 1):
                    self.clear(x, y, z)

    def to_json_list(self) -> list[list[Any]]:
        out: list[list[Any]] = []
        for (x, y, z) in sorted(self.cells.keys()):
            col, em, team = self.cells[(x, y, z)]
            if team is not None:
                out.append([x, y, z, col, em, team])
            elif em:
                out.append([x, y, z, col, 1])
            else:
                out.append([x, y, z, col, 0])
        return out


# ---------------------------------------------------------------------------
# Player Units (Neutral dark gunmetal chassis + dedicated team-color panels)
# ---------------------------------------------------------------------------
def build_mech_a() -> dict[str, Any]:
    """MECH-A // BREACHER: Squat Cold War bipedal exo-frame + hydraulic power-fist gauntlet."""
    c = VoxelCanvas(12, 11, 8)

    # Feet & heavy ankle stabilizers (left x=7..9, right x=2..4)
    for lx0, lx1 in ((2, 4), (7, 9)):
        c.box(lx0, lx1, 0, 0, 1, 5, C_METAL_DARK)
        c.box(lx0, lx1, 1, 1, 2, 4, C_METAL_MID)
        # Knee guard (team color accent)
        c.box(lx0, lx1, 2, 2, 2, 4, C_METAL_MID)
        c.set(lx0 + 1, 2, 4, C_TEAM_BASE, 0, "team_base")
        c.box(lx0, lx1, 3, 3, 2, 4, C_METAL_DARK)

    # Pelvis & waist hydraulic block
    c.box(3, 8, 4, 4, 2, 4, C_METAL_DARK)
    c.box(4, 7, 4, 4, 2, 5, C_METAL_MID)

    # Cast-steel squat torso (x=3..8, y=5..9, z=1..5)
    c.box(3, 8, 5, 8, 1, 5, C_METAL_MID)
    c.box(4, 7, 9, 9, 2, 5, C_METAL_MID)
    c.box(4, 7, 10, 10, 2, 4, C_METAL_LIGHT)  # sloped cast top hatch
    # Back reactor / exhaust stacks
    c.box(3, 4, 5, 8, 0, 1, C_METAL_DARK)
    c.box(7, 8, 5, 8, 0, 1, C_METAL_DARK)
    c.set(3, 9, 1, C_METAL_BRIGHT)
    c.set(8, 9, 1, C_METAL_BRIGHT)

    # Front chest armored team-color identification plate (y=5..7, z=5)
    c.box(4, 7, 5, 7, 5, 5, C_TEAM_BASE, 0, "team_base")
    c.box(4, 7, 7, 7, 5, 5, C_TEAM_LIGHT, 0, "team_light")
    c.box(5, 6, 5, 5, 5, 5, C_TEAM_DARK, 0, "team_dark")

    # Recessed amber optical slit visor (y=8, z=5)
    c.box(4, 7, 8, 8, 5, 5, C_METAL_DARK)
    c.set(5, 8, 5, C_VISOR_AMBER, 1)
    c.set(6, 8, 5, C_VISOR_AMBER, 1)

    # Heavy shoulder pauldrons — primary Team Color Zones!
    # Right shoulder (x=0..2, y=7..9, z=2..5)
    c.box(0, 2, 7, 8, 2, 4, C_TEAM_BASE, 0, "team_base")
    c.box(0, 2, 9, 9, 2, 4, C_TEAM_LIGHT, 0, "team_light")
    c.box(0, 0, 7, 8, 2, 4, C_TEAM_DARK, 0, "team_dark")
    # Left shoulder (x=9..11, y=7..9, z=2..4)
    c.box(9, 11, 7, 8, 2, 4, C_TEAM_BASE, 0, "team_base")
    c.box(9, 11, 9, 9, 2, 4, C_TEAM_LIGHT, 0, "team_light")
    c.box(11, 11, 7, 8, 2, 4, C_TEAM_DARK, 0, "team_dark")

    # Left manipulator forearm & clamp hand (x=9..11, y=3..6, z=2..4)
    c.box(10, 11, 4, 6, 2, 4, C_METAL_MID)
    c.box(10, 11, 3, 3, 3, 4, C_METAL_DARK)
    c.set(11, 5, 3, C_METAL_LIGHT)

    # Right arm: Oversized boxy Hydraulic Power-Fist Punching Gauntlet!
    # Upper hydraulic piston sleeve (x=0..2, y=5..6, z=3..5)
    c.box(0, 2, 5, 6, 3, 4, C_METAL_DARK)
    c.set(0, 6, 4, C_METAL_BRIGHT)  # exposed hydraulic rod
    c.set(2, 6, 4, C_METAL_BRIGHT)
    # Chunky square knuckle-block fist (x=0..2, y=4..6, z=5..7) — matches replay_player.js fist split!
    c.box(0, 2, 4, 6, 5, 7, C_METAL_MID)
    # Team-color armored knuckle-guard shroud on top & outer side of fist
    c.box(0, 2, 6, 6, 5, 7, C_TEAM_LIGHT, 0, "team_light")
    c.box(0, 0, 4, 5, 5, 7, C_TEAM_BASE, 0, "team_base")
    # Heavy reinforced steel striking face (z=7)
    c.box(0, 2, 4, 5, 7, 7, C_METAL_BRIGHT)
    c.set(1, 5, 7, C_METAL_DARK)  # recessed shock bolt

    return {
        "name": "mech_a",
        "category": "units",
        "description": "Cold War Breacher Punch Mech (neutral gunmetal bipedal exo-frame + hydraulic power-fist gauntlet + modular team-color armor plates)",
        "size": [12, 11, 8],
        "voxels": c.to_json_list(),
    }


def build_mech_b() -> dict[str, Any]:
    """MECH-B // ARTILLERY: Cold War four-legged spider-walker heavy mortar platform."""
    c = VoxelCanvas(12, 11, 12)

    # Four articulated hydraulic walker legs at corners
    legs = [
        (0, 1, 1, 2, 2, 3),    # front-right / back-right
        (0, 1, 9, 10, 2, 8),
        (10, 11, 1, 2, 9, 3),
        (10, 11, 9, 10, 9, 8),
    ]
    for fx0, fx1, fz0, fz1, jx, jz in legs:
        # Stabilizer footpad
        c.box(fx0, fx1, 0, 0, fz0, fz1, C_METAL_DARK)
        # Lower hydraulic strut
        c.box(fx0, fx1, 1, 2, fz0, fz1, C_METAL_MID)
        # Team-color upper leg armor shield
        c.box(fx0, fx1, 2, 3, fz0, fz1, C_TEAM_BASE, 0, "team_base")
        c.box(fx0, fx1, 3, 3, fz0, fz1, C_TEAM_LIGHT, 0, "team_light")
        # Inner articulated hip joint connecting to hull
        c.box(min(fx1, jx), max(fx0, jx), 2, 3, min(fz1, jz), max(fz0, jz), C_METAL_DARK)
        c.set(jx, 4, jz, C_METAL_BRIGHT)

    # Central riveted low-slung hull platform (x=3..8, y=2..5, z=3..8)
    c.box(3, 8, 2, 3, 3, 8, C_METAL_DARK)
    c.box(3, 8, 4, 4, 3, 8, C_METAL_MID)
    c.box(4, 7, 5, 5, 3, 8, C_METAL_LIGHT)

    # Side ammo-box shrouds — primary Team Color Zones! (x=2..3 and x=8..9, y=4..6, z=4..7)
    for sx, side_dark in ((2, True), (9, True)):
        c.box(sx, sx, 4, 5, 4, 7, C_TEAM_BASE, 0, "team_base")
        c.box(sx, sx, 6, 6, 4, 7, C_TEAM_LIGHT, 0, "team_light")
    c.box(3, 3, 5, 6, 4, 7, C_TEAM_DARK, 0, "team_dark")
    c.box(8, 8, 5, 6, 4, 7, C_TEAM_DARK, 0, "team_dark")

    # Rear breech housing + small rangefinder radar mast (z=2..4)
    c.box(4, 7, 6, 6, 3, 5, C_METAL_MID)
    c.set(4, 7, 3, C_METAL_DARK)
    c.set(4, 8, 3, C_METAL_BRIGHT)
    c.box(3, 5, 9, 9, 3, 3, C_METAL_LIGHT)  # small dish/bar radar
    # Recessed amber optic on front glacis
    c.set(5, 4, 8, C_VISOR_AMBER, 1)
    c.set(6, 4, 8, C_VISOR_AMBER, 1)

    # Elevated heavy breech-loading mortar / howitzer barrel + recoil cylinders
    # Uses barrel colors (#434a54, #2b3038, #5d6673) at y>=7, z>=6 for recoil animation!
    c.box(5, 6, 5, 6, 5, 6, C_METAL_DARK)
    c.box(5, 6, 6, 7, 6, 7, C_METAL_MID)
    c.box(5, 6, 7, 8, 7, 8, C_METAL_MID)
    c.box(5, 6, 8, 9, 8, 9, C_METAL_MID)
    c.box(5, 6, 9, 10, 9, 10, C_METAL_DARK)
    # Barrel muzzle collar highlight
    c.set(5, 10, 10, C_METAL_BRIGHT)
    c.set(6, 10, 10, C_METAL_BRIGHT)
    # Twin hydraulic recoil cylinders alongside breech
    c.set(4, 7, 6, C_METAL_BRIGHT)
    c.set(7, 7, 6, C_METAL_BRIGHT)
    c.set(4, 8, 7, C_METAL_DARK)
    c.set(7, 8, 7, C_METAL_DARK)

    return {
        "name": "mech_b",
        "category": "units",
        "description": "Cold War Artillery Quad-Walker Mech (neutral gunmetal spider chassis + elevated heavy mortar + modular team-color shrouds)",
        "size": [12, 11, 12],
        "voxels": c.to_json_list(),
    }


def build_mech_c() -> dict[str, Any]:
    """MECH-C // CANNON: Stocky, chunky stylized Cold War heavy assault cannon tank."""
    c = VoxelCanvas(10, 10, 11)

    # Oversized tall heavy armored treads (left x=8..9, right x=0..1, y=0..2, z=0..8)
    for tx0, tx1, outer in ((0, 1, 0), (8, 9, 9)):
        c.box(tx0, tx1, 0, 0, 1, 7, C_METAL_DARK)
        c.box(tx0, tx1, 1, 2, 0, 8, C_METAL_DARK)
        # Roadwheels on outer face
        for wz in (1, 3, 5, 7):
            c.set(outer, 1, wz, C_METAL_LIGHT)
        # Thick armored mudguard / side skirt
        c.box(tx0, tx1, 3, 3, 1, 7, C_METAL_MID)
        # Team-color side skirt armor panel
        c.box(outer, outer, 2, 3, 3, 5, C_TEAM_BASE, 0, "team_base")
        c.set(outer, 3, 4, C_TEAM_LIGHT, 0, "team_light")

    # Compact stocky lower & upper hull (x=2..7, y=1..4, z=1..7)
    c.box(2, 7, 1, 2, 1, 7, C_METAL_DARK)
    c.box(2, 7, 3, 4, 1, 7, C_METAL_MID)
    # Front sloped glacis with team-color identification stripe (z=7..8)
    c.box(2, 7, 2, 3, 8, 8, C_METAL_MID)
    c.box(3, 6, 3, 3, 8, 8, C_TEAM_BASE, 0, "team_base")
    c.box(4, 5, 4, 4, 7, 7, C_TEAM_LIGHT, 0, "team_light")
    # Rear engine exhaust grill
    c.box(3, 6, 4, 4, 1, 1, C_METAL_DARK)

    # Bulky oversized blocky-sloped bunker turret (x=2..7, y=5..8, z=2..6)
    c.box(2, 7, 5, 7, 2, 6, C_METAL_MID)
    c.box(3, 6, 8, 8, 2, 5, C_METAL_LIGHT)
    # Commander cupola & radio whip stubs on roof
    c.box(4, 5, 9, 9, 3, 4, C_METAL_MID)
    c.set(3, 9, 2, C_METAL_BRIGHT)
    c.set(6, 9, 2, C_METAL_BRIGHT)

    # ERA blocks & turret side cheeks — primary Team Color Zones!
    c.box(2, 2, 5, 7, 2, 6, C_TEAM_BASE, 0, "team_base")
    c.box(2, 2, 7, 7, 2, 5, C_TEAM_LIGHT, 0, "team_light")
    c.box(7, 7, 5, 7, 2, 6, C_TEAM_BASE, 0, "team_base")
    c.box(7, 7, 7, 7, 2, 5, C_TEAM_LIGHT, 0, "team_light")
    # Front turret ERA cheeks flanking mantlet
    c.box(2, 3, 5, 7, 6, 6, C_TEAM_DARK, 0, "team_dark")
    c.box(6, 7, 5, 7, 6, 6, C_TEAM_DARK, 0, "team_dark")
    # Recessed amber gunner optic slit
    c.set(3, 7, 6, C_VISOR_AMBER, 1)

    # Dramatically thick, oversized direct-fire recoil cannon + square muzzle brake!
    # Mantlet + thick 2x2 barrel (x=4..5, y=5..6, z=6..10)
    c.box(4, 5, 5, 6, 6, 6, C_METAL_DARK)
    c.box(4, 5, 5, 6, 7, 9, C_METAL_MID)
    c.set(4, 6, 8, C_METAL_LIGHT)  # bore evacuator / fume extractor bulge
    c.set(5, 6, 8, C_METAL_LIGHT)
    # Chunky square muzzle brake at z=10
    c.box(4, 5, 5, 6, 10, 10, C_METAL_DARK)
    c.set(4, 6, 10, C_METAL_BRIGHT)
    c.set(5, 6, 10, C_METAL_BRIGHT)

    return {
        "name": "mech_c",
        "category": "units",
        "description": "Cold War Heavy Assault Cannon Tank (stocky stylized gunmetal chassis + oversized recoil cannon + ERA team-color armor plates)",
        "size": [10, 10, 11],
        "voxels": c.to_json_list(),
    }


# ---------------------------------------------------------------------------
# Enemy Units (Cold War subterranean bio-mechanical chitinous horror)
# ---------------------------------------------------------------------------
def build_enemy_melee() -> dict[str, Any]:
    """ENEMY_MELEE // STALKER: Low-profile armored basalt-charcoal & rust-umber hexapod."""
    c = VoxelCanvas(10, 6, 10)

    # Six articulated obsidian-charcoal insectoid legs (3 per side: z=1, 3, 5)
    for lz in (1, 3, 5):
        # Left & right legs
        c.box(0, 0, 0, 2, lz, lz, C_CHITIN_VOID)
        c.set(1, 2, lz, C_CHITIN_DARK)
        c.box(9, 9, 0, 2, lz, lz, C_CHITIN_VOID)
        c.set(8, 2, lz, C_CHITIN_DARK)

    # Armored layered carapace body (x=2..7, y=2..4, z=0..6)
    c.box(2, 7, 2, 3, 0, 6, C_CHITIN_DARK)
    c.box(2, 7, 4, 4, 1, 5, C_CHITIN_MID)
    # Segmented dorsal carapace ridge with rust-umber chitin edges
    c.box(3, 6, 5, 5, 1, 4, C_CHITIN_DARK)
    for rz in (1, 3, 5):
        c.box(3, 6, 4, 4, rz, rz, C_CHITIN_RUST)
    c.box(4, 5, 5, 5, 2, 3, C_CHITIN_RUST)
    # Tapered armored tail tip (z=0)
    c.box(3, 6, 3, 3, 0, 0, C_CHITIN_VOID)

    # Armored head & recessed dull-amber compound eye slits (z=6..7)
    c.box(3, 6, 2, 4, 6, 7, C_CHITIN_DARK)
    c.set(3, 3, 7, C_EYE_AMBER, 1)
    c.set(6, 3, 7, C_EYE_AMBER, 1)

    # Jagged calcified bone-ash serrated mandibles (z=7..9)
    c.box(2, 2, 2, 2, 7, 9, C_BONE_ASH)
    c.set(3, 2, 9, C_BONE_ASH)
    c.box(7, 7, 2, 2, 7, 9, C_BONE_ASH)
    c.set(6, 2, 9, C_BONE_ASH)
    c.set(2, 3, 7, C_CHITIN_MID)
    c.set(7, 3, 7, C_CHITIN_MID)

    return {
        "name": "enemy_melee",
        "category": "units",
        "description": "Cold War Subterranean Stalker (obsidian-charcoal & rust-umber layered chitin hexapod + bone-ash mandibles + dull-amber eyes)",
        "size": [10, 6, 10],
        "voxels": c.to_json_list(),
    }


def build_enemy_projectile() -> dict[str, Any]:
    """ENEMY_PROJECTILE // SPITTER: Hunched bio-mortar crawler with ribbed pressurized ochre sac."""
    c = VoxelCanvas(10, 7, 11)

    # Six heavy armored stabilizer legs (z=2, 5, 7)
    for lz in (2, 5, 7):
        c.box(0, 0, 0, 2, lz, lz, C_CHITIN_VOID)
        c.set(1, 2, lz, C_CHITIN_DARK)
        c.box(9, 9, 0, 2, lz, lz, C_CHITIN_VOID)
        c.set(8, 2, lz, C_CHITIN_DARK)

    # Hunched segmented carapace chassis (x=2..7, y=2..4, z=1..8)
    c.box(2, 7, 2, 3, 1, 7, C_CHITIN_DARK)
    c.box(2, 7, 4, 4, 1, 7, C_CHITIN_MID)
    # Oxidized iron/rust chitinous rib cage bands
    for rz in (1, 3, 5, 7):
        c.box(2, 7, 3, 4, rz, rz, C_CHITIN_RUST)
    # Rear rounded abdomen
    c.box(3, 6, 2, 4, 0, 0, C_CHITIN_DARK)

    # Pressurized chemical-ochre / sickly olive-amber dorsal bio-mortar sac
    # Placed at y>=5 with emissive=1 so replay_player.js 'sac' animation pulses cleanly!
    c.box(3, 6, 5, 5, 2, 5, C_SAC_DARK, 1)
    c.box(4, 5, 6, 6, 2, 5, C_SAC_BRIGHT, 1)
    # Dark chitinous ribs partially caging the dorsal sac
    c.set(3, 5, 3, C_CHITIN_DARK, 0)
    c.set(6, 5, 3, C_CHITIN_DARK, 0)
    c.set(3, 5, 5, C_CHITIN_DARK, 0)
    c.set(6, 5, 5, C_CHITIN_DARK, 0)

    # Armored tubular bio-mortar spit-maw at front (z=8..10)
    c.box(3, 6, 2, 4, 8, 9, C_CHITIN_DARK)
    c.box(4, 5, 2, 4, 9, 10, C_CHITIN_MID)
    # Hollow dark mouth bore with muted chemical core
    c.set(4, 3, 10, C_SAC_BRIGHT, 1)
    c.set(5, 3, 10, C_CHITIN_VOID, 0)
    # Recessed dull-amber eyes flanking maw
    c.set(3, 4, 8, C_EYE_AMBER, 1)
    c.set(6, 4, 8, C_EYE_AMBER, 1)

    return {
        "name": "enemy_projectile",
        "category": "units",
        "description": "Cold War Bio-Mortar Spitter (oxidized iron-sienna carapace + ribbed chemical-ochre dorsal sac + tubular spit-maw)",
        "size": [10, 7, 11],
        "voxels": c.to_json_list(),
    }


# ---------------------------------------------------------------------------
# Terrain Tiles (all 12xHx12 with y=0..3 base so ground top is y=3)
# ---------------------------------------------------------------------------
def _fill_base_slab(c: VoxelCanvas, top_color: str = C_TUNDRA_MID) -> None:
    """Fill standard 12x4x12 Cold War subterranean cutaway base."""
    c.box(0, 11, 0, 1, 0, 11, C_SOIL_DEEP)
    c.box(0, 11, 2, 2, 0, 11, C_SOIL_MID)
    c.box(0, 11, 3, 3, 0, 11, top_color)


def build_tile_plain() -> dict[str, Any]:
    """01 // PLAIN: Desaturated Cold War northern steppe grass turf harmonizing with taiga & concrete."""
    c = VoxelCanvas(12, 4, 12)
    _fill_base_slab(c, C_GRASS_MID)
    # Subtle shadowed grass perimeter so adjacent tiles keep clean tactical grid readability
    for i in range(12):
        c.set(i, 3, 0, C_GRASS_DARK)
        c.set(i, 3, 11, C_GRASS_DARK)
        c.set(0, 3, i, C_GRASS_DARK)
        c.set(11, 3, i, C_GRASS_DARK)
    # Soft organic grass variation (light sage tufts, shadowed hollows, occasional dry flecks)
    light_tufts = (
        (2, 2), (3, 2), (2, 3),
        (7, 2), (8, 3),
        (4, 5), (5, 5), (5, 6),
        (8, 7), (9, 7), (8, 8),
        (2, 8), (3, 9),
    )
    for gx, gz in light_tufts:
        c.set(gx, 3, gz, C_GRASS_LIGHT)
    dark_hollows = (
        (5, 2), (6, 3),
        (3, 6), (4, 7),
        (9, 4), (7, 9), (6, 9),
        (1, 5), (10, 6),
    )
    for gx, gz in dark_hollows:
        c.set(gx, 3, gz, C_GRASS_DARK)
    dry_flecks = ((4, 3), (7, 5), (3, 8), (9, 9))
    for gx, gz in dry_flecks:
        c.set(gx, 3, gz, C_GRASS_DRY)
    return {
        "name": "tile_plain",
        "category": "terrain",
        "description": "Cold War Plain Tile (.) — desaturated overcast northern steppe grass turf",
        "size": [12, 4, 12],
        "voxels": c.to_json_list(),
    }


def build_tile_building() -> dict[str, Any]:
    """02 // BUILDING: Cold War brutalist monolithic concrete power-grid relay bunkers."""
    c = VoxelCanvas(12, 12, 12)
    _fill_base_slab(c, C_CONCRETE_DARK)
    # Concrete plaza top
    c.box(1, 10, 3, 3, 1, 10, C_CONCRETE_MID)

    # Taller Bunker Tower A (x=1..5, y=4..9, z=1..5)
    c.box(1, 5, 4, 9, 1, 5, C_CONCRETE_MID)
    c.box(1, 5, 9, 9, 1, 5, C_CONCRETE_LIGHT)
    c.box(2, 4, 9, 9, 2, 4, C_CONCRETE_DARK)  # recessed roof deck
    # Blast shutter door & muted warm-amber slit windows
    c.box(3, 3, 4, 5, 5, 5, C_BLDG_DOOR)
    c.set(2, 7, 5, C_BLDG_WIN, 1)
    c.set(4, 7, 5, C_BLDG_WIN, 1)
    c.set(5, 7, 2, C_BLDG_WIN, 1)
    c.set(5, 7, 4, C_BLDG_WIN, 1)
    # Rooftop ceramic grid insulators & comms antenna
    c.box(2, 2, 10, 11, 2, 2, C_RUST_STEEL)
    c.box(4, 4, 10, 10, 2, 2, C_RUST_STEEL)
    c.set(2, 11, 2, C_METAL_BRIGHT)

    # Fortified Relay Bunker B (x=6..10, y=4..8, z=5..10)
    c.box(6, 10, 4, 8, 5, 10, C_CONCRETE_MID)
    c.box(6, 10, 8, 8, 5, 10, C_CONCRETE_LIGHT)
    c.box(7, 9, 8, 8, 6, 9, C_CONCRETE_DARK)
    c.box(8, 8, 4, 5, 10, 10, C_BLDG_DOOR)
    c.set(7, 6, 10, C_BLDG_WIN, 1)
    c.set(9, 6, 10, C_BLDG_WIN, 1)
    c.set(10, 6, 7, C_BLDG_WIN, 1)
    c.set(10, 6, 9, C_BLDG_WIN, 1)
    # Rooftop power pylon / antenna
    c.box(8, 8, 9, 10, 7, 7, C_METAL_DARK)
    c.set(8, 11, 7, C_METAL_BRIGHT)

    return {
        "name": "tile_building",
        "category": "terrain",
        "description": "Cold War Grid Building Tile (B) — brutalist concrete relay bunkers with blast shutters, insulators & amber slits",
        "size": [12, 12, 12],
        "voxels": c.to_json_list(),
    }


def build_tile_forest() -> dict[str, Any]:
    """03 // FOREST: Cold northern taiga dark desaturated pine cluster on damp peat."""
    c = VoxelCanvas(12, 11, 12)
    _fill_base_slab(c, C_TUNDRA_DARK)
    # Damp peat patches
    c.box(2, 9, 3, 3, 2, 9, C_TUNDRA_TRACK)
    c.set(5, 3, 5, C_TUNDRA_MID)
    c.set(6, 3, 6, C_TUNDRA_MID)

    # Three stepped dark taiga pines: (cx, cz, height)
    trees = [(3, 3, 9), (8, 3, 10), (6, 8, 8)]
    for cx, cz, top_y in trees:
        c.set(cx, 4, cz, C_PINE_TRUNK)
        c.set(cx, 5, cz, C_PINE_TRUNK)
        # Lower boughs (3x3)
        for dx in (-1, 0, 1):
            for dz in (-1, 0, 1):
                col = C_PINE_DARK if (abs(dx) + abs(dz) == 2) else C_PINE_MID
                c.set(cx + dx, 5, cz + dz, col)
        # Mid boughs (cross + center)
        for dx, dz in ((0, 0), (-1, 0), (1, 0), (0, -1), (0, 1)):
            c.set(cx + dx, 6, cz + dz, C_PINE_MID if (dx or dz) else C_PINE_LIGHT)
        # Upper boughs
        if top_y >= 8:
            for dx, dz in ((0, 0), (-1, 0), (1, 0), (0, -1), (0, 1)):
                c.set(cx + dx, 7, cz + dz, C_PINE_DARK if (dx or dz) else C_PINE_MID)
            c.set(cx, 8, cz, C_PINE_LIGHT)
        if top_y >= 9:
            c.set(cx, 9, cz, C_PINE_MID)
        if top_y >= 10:
            c.set(cx, 10, cz, C_PINE_LIGHT)

    return {
        "name": "tile_forest",
        "category": "terrain",
        "description": "Cold War Forest Tile (F) — dense dark northern taiga pine cluster on damp peat soil",
        "size": [12, 11, 12],
        "voxels": c.to_json_list(),
    }


def build_tile_water() -> dict[str, Any]:
    """04 // WATER: Recessed dark slate-teal industrial coolant / cold sea basin with concrete walls."""
    c = VoxelCanvas(12, 4, 12)
    c.box(0, 11, 0, 1, 0, 11, C_SOIL_DEEP)
    c.box(0, 11, 2, 2, 0, 11, C_CONCRETE_DARK)
    # Concrete retaining embankment rim around perimeter (y=3)
    for i in range(12):
        c.set(i, 3, 0, C_CONCRETE_MID)
        c.set(i, 3, 11, C_CONCRETE_MID)
        c.set(0, 3, i, C_CONCRETE_MID)
        c.set(11, 3, i, C_CONCRETE_MID)
    # Recessed water basin (x=1..10, z=1..10, y=1..2)
    c.box(1, 10, 1, 1, 1, 10, C_WATER_DEEP)
    c.box(1, 10, 2, 2, 1, 10, C_WATER_MID)
    # Subtle pale-gray surface ripples
    for rx, rz in ((2, 3), (3, 3), (7, 8), (8, 8), (5, 5), (8, 3)):
        c.set(rx, 2, rz, C_WATER_FOAM)
    # Rusted industrial outflow pipe stubs on north embankment
    c.set(3, 3, 1, C_RUST_STEEL)
    c.set(7, 3, 1, C_RUST_STEEL)
    return {
        "name": "tile_water",
        "category": "terrain",
        "description": "Cold War Water Tile (W) — recessed dark slate-teal industrial coolant basin with concrete retaining walls",
        "size": [12, 4, 12],
        "voxels": c.to_json_list(),
    }


def build_tile_mountain() -> dict[str, Any]:
    """05 // MOUNTAIN: Sharp stepped dark basalt & weathered slate crag with sparse frost."""
    c = VoxelCanvas(12, 12, 12)
    _fill_base_slab(c, C_ROCK_DARK)
    # Tier 1 basalt base (y=4..5)
    c.box(1, 10, 4, 5, 1, 10, C_ROCK_DARK)
    c.box(2, 9, 5, 5, 2, 9, C_ROCK_MID)
    # Tier 2 jagged slate mass (y=6..8)
    c.box(2, 9, 6, 7, 2, 9, C_ROCK_MID)
    c.box(3, 8, 8, 8, 3, 8, C_ROCK_LIGHT)
    # Tier 3 craggy summit (y=9..11)
    c.box(4, 7, 9, 10, 4, 7, C_ROCK_LIGHT)
    c.box(5, 6, 11, 11, 5, 6, C_FROST)
    # Extra rocky outcrops & frost ledges
    c.box(2, 3, 6, 6, 8, 9, C_ROCK_DARK)
    c.set(4, 10, 4, C_FROST)
    c.set(7, 9, 7, C_FROST)
    c.set(3, 8, 4, C_FROST)
    return {
        "name": "tile_mountain",
        "category": "terrain",
        "description": "Cold War Mountain Tile (M) — stepped dark basalt & weathered slate crag with sparse frost",
        "size": [12, 12, 12],
        "voxels": c.to_json_list(),
    }


def build_tile_cracked_mountain() -> dict[str, Any]:
    """06 // CRACKED MOUNTAIN: Fractured dark basalt peak split by a deep fault fissure."""
    base = build_tile_mountain()
    c = VoxelCanvas(12, 12, 12)
    for v in base["voxels"]:
        c.set(v[0], v[1], v[2], v[3], v[4] if len(v) > 4 else 0)
    # Carve diagonal tectonic fault crack across the peak
    crack_coords = [
        (5, 11, 5), (6, 11, 6), (5, 10, 5), (6, 10, 6), (6, 10, 5),
        (5, 9, 6), (6, 9, 6), (6, 9, 7), (7, 8, 7), (6, 8, 7),
        (6, 7, 8), (7, 7, 8), (7, 6, 9), (8, 5, 9), (8, 4, 10),
        (5, 8, 5), (4, 7, 4), (4, 6, 3), (3, 5, 2), (3, 4, 2),
    ]
    for x, y, z in crack_coords:
        c.clear(x, y, z)
    # Darken exposed fracture interior & scatter loose rubble
    for x, y, z in ((5, 9, 5), (6, 8, 6), (7, 6, 8), (4, 6, 4), (5, 7, 6)):
        c.set(x, y, z, C_VOID_RIM)
    for rx, rz in ((2, 10), (9, 10), (1, 6), (10, 4)):
        c.set(rx, 4, rz, C_ROCK_LIGHT)
    return {
        "name": "tile_cracked_mountain",
        "category": "terrain",
        "description": "Cold War Cracked Mountain Tile (C) — fractured dark basalt peak split by deep fault fissure & rubble",
        "size": [12, 12, 12],
        "voxels": c.to_json_list(),
    }


def build_tile_cracked() -> dict[str, Any]:
    """07 // CRACKED GROUND: Shattered concrete slab with jagged dark tectonic fissure & rebar."""
    c = VoxelCanvas(12, 4, 12)
    _fill_base_slab(c, C_CONCRETE_MID)
    # Weathered concrete block seams
    for i in range(12):
        c.set(i, 3, 0, C_CONCRETE_DARK)
        c.set(i, 3, 11, C_CONCRETE_DARK)
        c.set(0, 3, i, C_CONCRETE_DARK)
        c.set(11, 3, i, C_CONCRETE_DARK)
    # Jagged cross-shaped fissure cutting through y=3 and darkening y=1..2
    fissure = [
        (5, 1), (5, 2), (5, 3), (5, 4), (6, 4), (6, 5), (5, 5), (6, 6),
        (6, 7), (5, 7), (5, 8), (6, 9), (6, 10),
        (2, 5), (3, 5), (4, 5), (7, 5), (8, 6), (9, 6),
        (4, 3), (7, 7),
    ]
    for fx, fz in fissure:
        c.clear(fx, 3, fz)
        c.set(fx, 2, fz, C_VOID_RIM)
        c.set(fx, 1, fz, C_VOID_BLACK)
    # Exposed bent rust-steel rebar hints along fissure rim
    for rx, rz in ((4, 4), (7, 6), (5, 6)):
        c.set(rx, 3, rz, C_RUST_STEEL)
    return {
        "name": "tile_cracked",
        "category": "terrain",
        "description": "Cold War Cracked Ground Tile (R) — shattered concrete slab with jagged abyssal fissure & exposed rebar",
        "size": [12, 4, 12],
        "voxels": c.to_json_list(),
    }


def build_tile_chasm() -> dict[str, Any]:
    """08 // CHASM: Collapsed concrete deck rim with rusted steel girders over pitch-black void."""
    c = VoxelCanvas(12, 4, 12)
    _fill_base_slab(c, C_CONCRETE_MID)
    # Carve central subterranean abyss (x=2..9, z=2..9)
    c.clear_box(2, 9, 1, 3, 2, 9)
    c.box(2, 9, 0, 0, 2, 9, C_VOID_BLACK)
    # Jagged broken concrete rim edges
    for bx, bz in ((1, 4), (1, 7), (10, 3), (10, 8), (4, 1), (8, 1), (3, 10), (7, 10)):
        c.set(bx, 3, bz, C_CONCRETE_DARK)
    for cx, cz in ((2, 2), (9, 2), (2, 9), (9, 9)):
        c.set(cx, 2, cz, C_CONCRETE_DARK)
    # Faded yellow-black hazard trim at outer corners
    for hx, hz in ((0, 0), (1, 0), (10, 11), (11, 11)):
        c.set(hx, 3, hz, C_HAZARD_YEL)
    for hx, hz in ((0, 1), (11, 10)):
        c.set(hx, 3, hz, C_METAL_DARK)
    # Exposed rusted steel I-beam girders jutting into the void
    for gx, gz in ((2, 4), (3, 4), (8, 7), (9, 7), (5, 2), (5, 3), (6, 8), (6, 9)):
        c.set(gx, 2, gz, C_RUST_STEEL)
    return {
        "name": "tile_chasm",
        "category": "terrain",
        "description": "Cold War Chasm Tile (H) — collapsed concrete deck rim with rusted steel girders over pitch-black void",
        "size": [12, 4, 12],
        "voxels": c.to_json_list(),
    }


# ---------------------------------------------------------------------------
# Exporters: MagicaVoxel (.vox v150) & glTF 2.0 Binary (.glb)
# ---------------------------------------------------------------------------
def hex_to_rgb(hex_color: str) -> tuple[int, int, int]:
    h = hex_color.lstrip("#")
    return int(h[0:2], 16), int(h[2:4], 16), int(h[4:6], 16)


def srgb_to_linear(c: float) -> float:
    return c / 12.92 if c <= 0.04045 else ((c + 0.055) / 1.055) ** 2.4


def write_vox(asset: dict[str, Any], out_path: Path) -> None:
    """Write a MagicaVoxel v150 .vox file matching existing repo coordinate conventions."""
    sx, sy, sz = asset["size"]
    voxels = asset["voxels"]
    palette: list[tuple[int, int, int]] = []
    color_to_idx: dict[str, int] = {}
    xyzi_entries: list[tuple[int, int, int, int]] = []

    for v in voxels:
        x, y, z, col = int(v[0]), int(v[1]), int(v[2]), str(v[3]).lower()
        if col not in color_to_idx:
            palette.append(hex_to_rgb(col))
            color_to_idx[col] = len(palette)  # 1-based index
        # MagicaVoxel is Z-up: vx = x, vy = sz - 1 - z, vz = y
        xyzi_entries.append((x, sz - 1 - z, y, color_to_idx[col]))

    def make_chunk(cid: bytes, content: bytes, children: bytes = b"") -> bytes:
        return struct.pack("<4sII", cid, len(content), len(children)) + content + children

    size_chunk = make_chunk(b"SIZE", struct.pack("<III", sx, sz, sy))
    xyzi_body = struct.pack("<I", len(xyzi_entries)) + b"".join(
        struct.pack("<BBBB", vx, vy, vz, ci) for vx, vy, vz, ci in xyzi_entries
    )
    xyzi_chunk = make_chunk(b"XYZI", xyzi_body)

    rgba_bytes = bytearray(256 * 4)
    for idx, (r, g, b) in enumerate(palette[:255]):
        off = idx * 4
        rgba_bytes[off : off + 4] = bytes((r, g, b, 255))
    rgba_chunk = make_chunk(b"RGBA", bytes(rgba_bytes))

    main_chunk = make_chunk(b"MAIN", b"", size_chunk + xyzi_chunk + rgba_chunk)
    out_path.write_bytes(b"VOX " + struct.pack("<I", 150) + main_chunk)


def write_glb(asset: dict[str, Any], out_path: Path) -> None:
    """Write a glTF 2.0 binary (.glb) voxel mesh with face culling and vertex colors."""
    sx, sy, sz = asset["size"]
    voxels = asset["voxels"]
    scale = 0.1
    cx = sx / 2.0
    cz = sz / 2.0

    occupied = {(int(v[0]), int(v[1]), int(v[2])) for v in voxels}

    # 6 cube faces: (dx, dy, dz, normal, 4 quad corners in CCW order)
    faces = [
        (1, 0, 0, (1, 0, 0), ((1, 0, 0), (1, 1, 0), (1, 1, 1), (1, 0, 1))),
        (-1, 0, 0, (-1, 0, 0), ((0, 0, 1), (0, 1, 1), (0, 1, 0), (0, 0, 0))),
        (0, 1, 0, (0, 1, 0), ((0, 1, 1), (1, 1, 1), (1, 1, 0), (0, 1, 0))),
        (0, -1, 0, (0, -1, 0), ((0, 0, 0), (1, 0, 0), (1, 0, 1), (0, 0, 1))),
        (0, 0, 1, (0, 0, 1), ((0, 0, 1), (1, 0, 1), (1, 1, 1), (0, 1, 1))),
        (0, 0, -1, (0, 0, -1), ((1, 0, 0), (0, 0, 0), (0, 1, 0), (1, 1, 0))),
    ]

    positions: list[float] = []
    normals: list[float] = []
    colors: list[float] = []
    indices: list[int] = []
    pmin = [math.inf, math.inf, math.inf]
    pmax = [-math.inf, -math.inf, -math.inf]

    vcount = 0
    for v in voxels:
        x, y, z, col_hex = int(v[0]), int(v[1]), int(v[2]), str(v[3])
        r, g, b = hex_to_rgb(col_hex)
        lr, lg, lb = srgb_to_linear(r / 255.0), srgb_to_linear(g / 255.0), srgb_to_linear(b / 255.0)
        for dx, dy, dz, norm, corners in faces:
            if (x + dx, y + dy, z + dz) in occupied:
                continue
            for ox, oy, oz in corners:
                px = (x + ox - cx) * scale
                py = (y + oy) * scale
                pz = (z + oz - cz) * scale
                positions.extend((px, py, pz))
                normals.extend(norm)
                colors.extend((lr, lg, lb))
                if px < pmin[0]: pmin[0] = px
                if py < pmin[1]: pmin[1] = py
                if pz < pmin[2]: pmin[2] = pz
                if px > pmax[0]: pmax[0] = px
                if py > pmax[1]: pmax[1] = py
                if pz > pmax[2]: pmax[2] = pz
            indices.extend((vcount, vcount + 1, vcount + 2, vcount, vcount + 2, vcount + 3))
            vcount += 4

    pos_bytes = struct.pack(f"<{len(positions)}f", *positions)
    norm_bytes = struct.pack(f"<{len(normals)}f", *normals)
    col_bytes = struct.pack(f"<{len(colors)}f", *colors)
    use_u32 = vcount > 65535
    idx_bytes = struct.pack(f"<{len(indices)}{'I' if use_u32 else 'H'}", *indices)

    def pad4(b: bytes, fill: bytes = b"\x00") -> bytes:
        rem = len(b) % 4
        return b if rem == 0 else b + fill * (4 - rem)

    pos_off = 0
    norm_off = len(pos_bytes)
    col_off = norm_off + len(norm_bytes)
    idx_off = col_off + len(col_bytes)
    bin_blob = pad4(pos_bytes + norm_bytes + col_bytes + idx_bytes)

    gltf = {
        "asset": {"version": "2.0", "generator": "itb-coldwar-voxel-builder"},
        "scene": 0,
        "scenes": [{"nodes": [0]}],
        "nodes": [{"mesh": 0, "name": asset["name"]}],
        "materials": [
            {
                "name": "voxel_matte",
                "pbrMetallicRoughness": {
                    "baseColorFactor": [1.0, 1.0, 1.0, 1.0],
                    "metallicFactor": 0.0,
                    "roughnessFactor": 0.92,
                },
            }
        ],
        "meshes": [
            {
                "name": asset["name"],
                "primitives": [
                    {
                        "attributes": {"POSITION": 0, "NORMAL": 1, "COLOR_0": 2},
                        "indices": 3,
                        "material": 0,
                    }
                ],
            }
        ],
        "buffers": [{"byteLength": len(bin_blob)}],
        "bufferViews": [
            {"buffer": 0, "byteOffset": pos_off, "byteLength": len(pos_bytes), "target": 34962},
            {"buffer": 0, "byteOffset": norm_off, "byteLength": len(norm_bytes), "target": 34962},
            {"buffer": 0, "byteOffset": col_off, "byteLength": len(col_bytes), "target": 34962},
            {"buffer": 0, "byteOffset": idx_off, "byteLength": len(idx_bytes), "target": 34963},
        ],
        "accessors": [
            {"bufferView": 0, "componentType": 5126, "count": vcount, "type": "VEC3", "min": pmin, "max": pmax},
            {"bufferView": 1, "componentType": 5126, "count": vcount, "type": "VEC3"},
            {"bufferView": 2, "componentType": 5126, "count": vcount, "type": "VEC3"},
            {"bufferView": 3, "componentType": 5125 if use_u32 else 5123, "count": len(indices), "type": "SCALAR"},
        ],
    }
    json_blob = pad4(json.dumps(gltf, separators=(",", ":")).encode("utf-8"), b" ")
    total_len = 12 + 8 + len(json_blob) + 8 + len(bin_blob)
    header = struct.pack("<4sII", b"glTF", 2, total_len)
    chunk_json = struct.pack("<II", len(json_blob), 0x4E4F534A) + json_blob
    chunk_bin = struct.pack("<II", len(bin_blob), 0x004E4942) + bin_blob
    out_path.write_bytes(header + chunk_json + chunk_bin)


def main() -> None:
    builders = [
        build_mech_a,
        build_mech_b,
        build_mech_c,
        build_enemy_melee,
        build_enemy_projectile,
        build_tile_plain,
        build_tile_building,
        build_tile_forest,
        build_tile_water,
        build_tile_mountain,
        build_tile_cracked_mountain,
        build_tile_cracked,
        build_tile_chasm,
    ]

    all_assets_path = JSON_DIR / "all_assets.json"
    all_assets = json.loads(all_assets_path.read_text(encoding="utf-8"))

    for fn in builders:
        asset = fn()
        asset["voxel_count"] = len(asset["voxels"])
        name = asset["name"]

        # 1. Individual JSON
        (JSON_DIR / f"{name}.json").write_text(
            json.dumps(asset, indent=2, ensure_ascii=False) + "\n",
            encoding="utf-8",
        )
        # 2. Update all_assets.json bundle
        all_assets[name] = asset
        # 3. VOX
        write_vox(asset, VOX_DIR / f"{name}.vox")
        # 4. GLB
        write_glb(asset, GLB_DIR / f"{name}.glb")
        print(f"Built {name:22s} | voxels={asset['voxel_count']:4d} | size={asset['size']}")

    all_assets_path.write_text(
        json.dumps(all_assets, separators=(",", ":"), ensure_ascii=False),
        encoding="utf-8",
    )
    print(f"Updated {all_assets_path} ({len(all_assets)} total assets)")


if __name__ == "__main__":
    main()
