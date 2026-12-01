"""Every piece the map editor can place.

Map files name pieces by `id`, so ids must never change once maps use them.
`gen.py` reads this list, fits collision shapes to each model and writes
`crates/ink-map/src/pieces.rs`.

Each entry: (id, label, category, model under assets/, options). Options:
  scenery  - nothing collides with it (ground decor, grass, bushes).
  decals   - whether paint splats stick to it (default: yes unless its
             shapes are rough fits of an organic shape).
  limit    - most collision shapes to use (default 16).
  skip     - material name parts to leave out of the collision (water).
  parts    - hand-written shapes in Rust, used instead of fitting.
"""

import os

# Every placeable model is the Armory V3 version, in the same sub-folders as the originals.
V3 = "models/props-v3"

# Pieces that were in the game before; they keep their ids and labels.
EXISTING = [
    # Inflatable bunkers.
    ("can", "Can", "Bunkers", "models/props-v3/bunkers/can_v3.glb", {}),
    ("mini_can", "Mini can", "Bunkers", "models/props-v3/bunkers/mini_can_v3.glb", {}),
    ("cake", "Cake", "Bunkers", "models/props-v3/bunkers/cake_v3.glb", {}),
    ("bunker_tree", "Tree bunker", "Bunkers", "models/props-v3/bunkers/tree_v3.glb", {"decals": False}),
    ("brick", "Brick", "Bunkers", "models/props-v3/bunkers/brick_v3.glb", {}),
    ("dorito", "Dorito", "Bunkers", "models/props-v3/bunkers/dorito_v3.glb", {}),
    ("snake", "Snake", "Bunkers", "models/props-v3/bunkers/snake_v3.glb", {}),
    ("tall_wall", "Tall wall", "Bunkers", "models/props-v3/bunkers/tall_wall_v3.glb", {}),
    ("temple", "Temple", "Bunkers", "models/props-v3/bunkers/temple_v3.glb", {}),
    # Walls.
    ("wall_2m", "Wall 2 m", "Walls", "models/props-v3/map-kit/walls/wall_2m_v3.glb", {}),
    ("wall_1m", "Wall 1 m", "Walls", "models/props-v3/map-kit/walls/wall_1m_v3.glb", {}),
    ("wall_low", "Low cover wall", "Walls", "models/props-v3/map-kit/walls/wall_low_cover_v3.glb", {}),
    ("wall_window", "Window wall", "Walls", "models/props-v3/map-kit/walls/wall_window_v3.glb", {}),
    ("wall_door", "Doorway wall", "Walls", "models/props-v3/map-kit/walls/wall_doorway_v3.glb", {}),
    ("concrete_wall", "Concrete wall", "Walls", "models/props-v3/map-kit/walls/concrete_wall_2m_v3.glb", {}),
    ("jersey_barrier", "Jersey barrier", "Walls", "models/props-v3/map-kit/walls/jersey_barrier_v3.glb", {}),
    ("sandbags", "Sandbag wall", "Walls", "models/props-v3/props/sandbag_wall_v3.glb", {}),
    ("barricade", "Barricade", "Walls", "models/props-v3/weapons/gadgets/deployable_barricade_v3.glb", {}),
    ("fence_wood", "Wood fence", "Walls", "models/props-v3/map-kit/structures/fence_wood_2m_v3.glb", {}),
    ("gate", "Gate", "Walls", "models/props-v3/map-kit/structures/gate_2m_v3.glb", {}),
    ("net_section", "Net section", "Walls", "models/props-v3/props/netting_fence_section_v3.glb", {}),
    # Structures.
    ("container_green", "Container (green)", "Structures", "models/props-v3/map-kit/structures/shipping_container_green_v3.glb", {}),
    ("container_rust", "Container (rust)", "Structures", "models/props-v3/map-kit/structures/shipping_container_rust_v3.glb", {}),
    ("container_blue", "Container (blue)", "Structures", "models/props-v3/map-kit/structures/shipping_container_blue_v3.glb", {}),
    ("platform", "Platform 2x2", "Structures", "models/props-v3/map-kit/structures/platform_2x2_v3.glb", {}),
    ("ramp", "Ramp 2 m", "Structures", "models/props-v3/map-kit/structures/ramp_2m_v3.glb", {}),
    ("stairs", "Stairs 1 m", "Structures", "models/props-v3/map-kit/structures/stairs_1m_v3.glb", {}),
    ("bridge", "Bridge 4 m", "Structures", "models/props-v3/map-kit/structures/bridge_4m_v3.glb", {}),
    ("shack", "Field shack", "Structures", "models/props-v3/map-kit/structures/field_shack_v3.glb", {}),
    ("watch_tower", "Watch tower", "Structures", "models/props-v3/map-kit/structures/watch_tower_v3.glb", {}),
    ("scoreboard", "Scoreboard", "Structures", "models/props-v3/map-kit/structures/scoreboard_stand_v3.glb", {}),
    # Props.
    ("barrel", "Barrel", "Props", "models/props-v3/props/barrel_v3.glb", {}),
    ("crate", "Crate", "Props", "models/props-v3/props/crate_v3.glb", {}),
    ("pallet_stack", "Pallet stack", "Props", "models/props-v3/map-kit/props/pallet_stack_v3.glb", {}),
    ("pallet", "Pallet", "Props", "models/props-v3/map-kit/props/pallet_v3.glb", {}),
    ("tires", "Tire stack", "Props", "models/props-v3/map-kit/props/tire_stack_v3.glb", {}),
    ("spool", "Cable spool", "Props", "models/props-v3/map-kit/props/cable_spool_v3.glb", {}),
    ("hay", "Hay bale", "Props", "models/props-v3/map-kit/props/hay_bale_v3.glb", {}),
    ("log_pile", "Log pile", "Props", "models/props-v3/map-kit/props/log_pile_v3.glb", {}),
    ("floodlight", "Floodlight", "Props", "models/props-v3/map-kit/props/floodlight_pole_v3.glb", {}),
    ("sign", "Sign post", "Props", "models/props-v3/map-kit/props/sign_post_v3.glb", {}),
    ("boundary_post", "Boundary post", "Props", "models/props-v3/map-kit/props/boundary_post_v3.glb", {}),
    ("cone", "Field cone", "Props", "models/props-v3/props/field_cone_v3.glb", {}),
    ("grenade_crate", "Grenade crate", "Props", "models/props-v3/weapons/gadgets/grenade_crate_v3.glb", {}),
    # Nature.
    ("oak", "Oak", "Nature", "models/props-v3/map-kit/nature/tree_oak_v3.glb", {"decals": False}),
    ("pine", "Pine", "Nature", "models/props-v3/map-kit/nature/tree_pine_v3.glb", {"decals": False}),
    ("pine_tall", "Tall pine", "Nature", "models/props-v3/map-kit/nature/tree_pine_tall_v3.glb", {"decals": False}),
    ("bush", "Bush", "Nature", "models/props-v3/map-kit/nature/bush_v3.glb", {"scenery": True}),
    ("grass", "Grass clump", "Nature", "models/props-v3/map-kit/nature/grass_clump_v3.glb", {"scenery": True}),
    ("rock_large", "Large rock", "Nature", "models/props-v3/map-kit/nature/rock_large_v3.glb", {"decals": False}),
    ("rock_medium", "Medium rock", "Nature", "models/props-v3/map-kit/nature/rock_medium_v3.glb", {"decals": False}),
    ("rock_small", "Small rock", "Nature", "models/props-v3/map-kit/nature/rock_small_v3.glb", {"decals": False}),
    ("log", "Fallen log", "Nature", "models/props-v3/map-kit/nature/fallen_log_v3.glb", {"decals": False}),
    ("stump", "Tree stump", "Nature", "models/props-v3/map-kit/nature/tree_stump_v3.glb", {"decals": False}),
    # Pickups (they don't do anything yet).
    ("paint_case", "Paint case", "Pickups", "models/props-v3/pickups/paint_case_v3.glb", {}),
    ("pod_pickup", "Pod pickup", "Pickups", "models/props-v3/pickups/pod_pickup_v3.glb", {}),
    ("air_refill", "Air refill station", "Pickups", "models/props-v3/pickups/air_refill_station_v3.glb", {}),
]

# Which palette page each new model folder goes on.
FOLDERS = [
    ("models/props-v3/paintball-field/bunkers", "Bunkers"),
    ("models/props-v3/map-kit/walls", "Walls"),
    ("models/props-v3/props/structures", "Walls"),
    ("models/props-v3/props", "Props"),
    ("models/props-v3/paintball-field", "Field"),
    ("models/props-v3/building-blocks", "Building"),
    ("models/props-v3/interior", "Interior"),
    ("models/props-v3/industrial", "Industrial"),
    ("models/props-v3/urban", "Urban"),
    ("models/props-v3/props/street", "Urban"),
    ("models/props-v3/environment/trees", "Nature"),
    ("models/props-v3/environment/plants", "Nature"),
    ("models/props-v3/nature", "Nature"),
    ("models/props-v3/environment", "Terrain"),
]

# Better names than the file names give.
LABELS = {
    "big_can": "Big can",
    "big_dorito": "Big dorito",
    "pin": "Pin",
    "snake_corner": "Snake corner",
    "tombstone": "Tombstone",
    "wall_with_ports": "Wall with ports",
    "wedge": "Wedge",
    "wall_corner": "Corner wall",
    "flag_blue": "Flag (blue)",
    "flag_orange": "Flag (orange)",
    "spawn_pad_blue": "Spawn pad (blue)",
    "spawn_pad_orange": "Spawn pad (orange)",
    "respawn_beacon_blue": "Respawn beacon (blue)",
    "respawn_beacon_orange": "Respawn beacon (orange)",
    "team_banner_blue": "Team banner (blue)",
    "team_banner_orange": "Team banner (orange)",
    "tree_big_oak": "Big oak",
    "tree_birch": "Birch",
    "tree_cypress": "Cypress",
    "tree_dead": "Dead tree",
    "tree_palm": "Palm",
    "tree_pine_snowy": "Snowy pine",
    "tree_small_round": "Small round tree",
    "tree_autumn_orange": "Autumn tree (orange)",
    "tree_autumn_red": "Autumn tree (red)",
    "tree_apple": "Apple tree",
    "tree_willow": "Willow",
    "tree_bare_snowy": "Bare snowy tree",
    "hay_bale_round": "Round hay bale",
    "barrel_stack_military": "Military barrel stack",
    "supply_crate_military": "Military supply crate",
    "ammo_box_military": "Military ammo box",
    "oil_drum_rusty": "Rusty oil drum",
    "kitchen_counter_sink": "Kitchen counter",
    "stairs_interior_storey": "Indoor stairs (1 storey)",
    "floor_stair_opening_2x2": "Floor 2x2 (stair hole)",
    "wall_plaster_window_broken": "Plaster wall (broken window)",
    "wall_corrugated_metal_4m": "Corrugated metal wall (4 m)",
    "wall_concrete_fence_2m": "Concrete fence 2 m",
}

# Stems that get no collision at all.
SCENERY = {
    "moss_patch", "flower_patch", "dry_grass_tuft", "tall_grass_patch", "fern", "fallen_leaves",
    "lily_pads", "wheat_patch", "reeds", "sunflowers", "mushroom_cluster", "pebbles", "puddle",
    "dirt_patch", "rug", "manhole_cover", "road_straight_4m", "road_crossing_4m", "capture_point",
    "bush_flowering", "bush_autumn",
}

# Organic shapes: the fit is close but not flat enough for paint splats.
NO_DECALS_DIRS = ("environment/trees", "environment/rocks", "environment/terrain", "nature/", "environment/plants")

OPTIONS = {
    "pond": {"skip": ("water_",), "decals": False},
    "stream_section_4m": {"skip": ("water_",), "decals": False},
}

# Older models that were never placeable.
EXTRA = [
    "models/props-v3/map-kit/walls/wall_corner_v3.glb",
    "models/props-v3/props/flag_blue_v3.glb",
    "models/props-v3/props/flag_orange_v3.glb",
    "models/props-v3/props/spawn_pad_blue_v3.glb",
    "models/props-v3/props/spawn_pad_orange_v3.glb",
]

# Pieces that belong on another page than their folder's.
CATEGORY = {"water_tower_small": "Structures", "catwalk_2m": "Structures", "metal_stairs": "Structures"}

def label_for(stem):
    if stem in LABELS:
        return LABELS[stem]
    words = stem.split("_")
    out = []
    for w in words:
        if w[:-1].isdigit() and w[-1] == "m":
            out.append(w[:-1] + " m")
        else:
            out.append(w)
    s = " ".join(out)
    return s[0].upper() + s[1:]


def stem_of(model):
    """The piece's name: the file name without `.glb` and the `_v3` suffix."""
    stem = os.path.basename(model)[:-4]
    return stem[:-3] if stem.endswith("_v3") else stem


def category_for(model):
    best = None
    for folder, cat in FOLDERS:
        if model.startswith(folder + "/") and (best is None or len(folder) > len(best[0])):
            best = (folder, cat)
    return best[1]


def all_pieces(assets):
    """Every piece, in palette order."""
    out = list(EXISTING)
    known = {p[3] for p in out}
    ids = {p[0] for p in out}
    new = list(EXTRA)
    roots = ["paintball-field", "building-blocks", "interior", "industrial", "urban", "props", "environment", "nature"]
    roots = [V3 + "/" + r for r in roots]
    for root in roots:
        for dirpath, _, files in sorted(os.walk(os.path.join(assets, root))):
            for f in sorted(files, key=lambda f: stem_of(f)):
                if f.endswith(".glb"):
                    rel = os.path.relpath(os.path.join(dirpath, f), assets).replace(os.sep, "/")
                    if rel.count("/") >= 4 and rel not in known:
                        new.append(rel)
    for model in new:
        stem = stem_of(model)
        pid = stem if stem not in ids else stem + "_2"
        assert pid not in ids, pid
        ids.add(pid)
        opts = dict(OPTIONS.get(stem, {}))
        if stem in SCENERY:
            opts["scenery"] = True
        if any(d in model for d in NO_DECALS_DIRS):
            opts.setdefault("decals", False)
        out.append((pid, label_for(stem), CATEGORY.get(stem) or category_for(model), model, opts))
    return out
