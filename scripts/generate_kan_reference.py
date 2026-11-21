"""Generate isolated kan decisions from the upstream policy.

Usage: python scripts/generate_kan_reference.py ../tenhou-python-bot tests/kan-reference.json
Requires mahjong==1.2.0.dev7. Synthetic snapshots include caller-owned saved hand metrics.
"""
import json
import random
import re
import subprocess
import sys
from pathlib import Path

sys.dont_write_bytecode = True
reference = Path(sys.argv[1]).resolve()
sys.path.insert(0, str(reference / "project"))
from game.table import Table
from mahjong.tile import TilesConverter
from utils.decisions_logger import MeldPrint
from utils.settings_handler import settings

settings.PRINT_LOGS = False
SEED = 20261125
rng = random.Random(SEED)


def notation(text):
    return ["mpsz".index(s) * 9 + int(n) - 1
            for ranks, s in re.findall(r"([1-9]+)([mpsz])", text) for n in ranks]


def allocate(types):
    used = [0] * 34
    result = []
    for t in types:
        if used[t] == 4:
            return None
        result.append(t * 4 + used[t])
        used[t] += 1
    return result


# Concealed hands include the draw for own-turn kans. Melds allocate copies first.
shapes = [
    ("split-run", "ankan", notation("122223m111456s12p"), [], 1),
    ("preserve-run", "ankan", notation("12223m1111456s12p"), [], 18),
    ("unnecessary", "ankan", notation("568m14789999s669p"), [], 26),
    ("same-ukeire", "ankan", notation("4557889m3333z"), [("pon", notation("333m"))], 29),
    ("bad-ukeire", "ankan", notation("4557888899m3z"), [("pon", notation("333m"))], 7),
    ("added-good", "shominkan", notation("3455567m222s6z"), [("pon", notation("666z"))], 32),
    ("added-weak", "shominkan", notation("135567m248s5p6z"), [("pon", notation("666z"))], 32),
    ("added-split", "shominkan", notation("344445m123456s89p").copy(), [], 3),
    ("added-two-melds", "shominkan", notation("34567m222s"), [("pon", notation("555m")), ("pon", notation("666z"))], 4),
    ("agari-no-yaku", "ankan", notation("456m789999p33z"), [("pon", notation("666s"))], 17),
    ("open-good", "daiminkan", notation("2399m111456s"), [("pon", notation("111z"))], 18),
    ("open-bad-wait", "daiminkan", notation("456m55567s66z"), [("chi", notation("678s"))], 22),
    ("open-closed-hand", "daiminkan", notation("299m111456s1p111z"), [], 18),
    ("riichi-good", "riichi", notation("456m78999p6666s33z"), [], 23),
]
shapes[7] = ("added-split", "shominkan", notation("345m123456s89p"), [("pon", notation("444m"))], 3)
for index in range(48):
    kind = ["ankan", "shominkan", "daiminkan"][index % 3]
    while True:
        t = rng.randrange(31)
        def run():
            if rng.random() < 0.5:
                n = rng.randrange(34)
                return [n] * 3
            n = rng.randrange(3) * 9 + rng.randrange(7)
            return [n, n + 1, n + 2]
        a = rng.randrange(34)
        b = rng.randrange(3) * 9 + rng.randrange(8)
        rest = run() + ([] if kind == "daiminkan" else run()) + [a, a, b, b + 1]
        closed = [t] * {"ankan": 4, "shominkan": 1, "daiminkan": 3}[kind] + rest
        melds = [] if kind == "ankan" else [("pon", [t] * 3 if kind == "shominkan" else [32] * 3)]
        all_types = [x for _, m in melds for x in m] + closed
        if allocate(all_types) is not None:
            shapes.append((f"random-{index}", kind, closed, melds, t))
            break

fixtures = []
oracle_errors = []
for index, (name, kind, types, meld_shapes, kan_type) in enumerate(shapes):
    for stage in range(4):
        is_open = kind == "daiminkan"
        own_riichi = kind == "riichi"
        own_kind = "ankan" if own_riichi else kind
        physical = allocate([t for _, m in meld_shapes for t in m] + types)
        assert physical is not None, name
        offset = 0
        melds = []
        for meld_kind, mt in meld_shapes:
            copies = physical[offset:offset + len(mt)]
            offset += len(mt)
            melds.append({"kind": meld_kind, "tiles": copies, "calledTile": copies[0], "from": 3})
        hand = sorted(physical[offset:])
        assert len(hand) == (13 if is_open else 14) - 3 * len(melds), (name, hand)
        # A real fourth copy, never the duplicated physical ID used by some upstream tests.
        tile = next(t for t in hand if t // 4 == kan_type) if not is_open else next(t for t in range(kan_type * 4, kan_type * 4 + 4) if t not in physical)
        if own_kind == "shominkan":
            tile = next(t for t in hand if t // 4 == kan_type)
        drawn = None if is_open else (tile if kind in ["shominkan", "riichi"] else hand[-1])
        pool = [t for t in range(136) if t not in physical and t != tile]
        rng.shuffle(pool)
        indicator = pool.pop()
        table = Table()
        table.init_round(0, 0, 0, indicator, index % 4, [250] * 4)
        player = table.player
        player.init_hand([t for t in physical if t != drawn])
        public = [{"score": 25000, "initialSeat": s, "discards": []} for s in range(4)]
        for m in melds:
            player.melds.append(MeldPrint(meld_type=m["kind"], tiles=m["tiles"], opened=True,
                                         called_tile=m["calledTile"], who=0, from_who=3))
            for t in m["tiles"]:
                table._add_revealed_tile(t)
        public[0]["melds"] = melds
        for turn in range((3 + min(stage, 2) * 5) * 4):
            seat = turn % 4
            declare = stage == 1 and seat == 2 and turn // 4 == 2
            discard = pool.pop()
            if declare:
                table.players[seat].in_riichi = True
                public[seat].update(riichi=True, riichiTurn=turn)
            table.add_discarded_tile(seat, discard, False)
            if declare:
                table.players[seat].discards[-1].riichi_discard = True
                table.players[seat].riichi_tile_136 = discard
            public[seat]["discards"].append({"tile": discard, "tsumogiri": False, "riichi": declare, "turn": turn})
        # Save the last hand evaluation before the draw, as the service bot does.
        builder = player.ai.hand_builder
        previous = player.closed_hand[:]
        waiting, shanten = builder.calculate_waits(TilesConverter.to_34_array(previous), TilesConverter.to_34_array(player.tiles))
        ukeire = builder.count_tiles(waiting, TilesConverter.to_34_array(previous))
        player.ai.shanten = shanten
        player.ai.waiting = waiting
        player.ai.ukeire = ukeire
        player.in_tempai = shanten == 0
        saved = {"shanten": shanten, "waits": waiting, "ukeire": ukeire}
        if stage == 3:
            # Two public discards since our last evaluation: the service retains
            # its previous uke-ire, even though current live waits have decreased.
            recent = [t for t in pool if t // 4 in waiting][:2]
            for offset, discarded in enumerate(recent):
                pool.remove(discarded)
                seat = 1 + offset
                table.add_discarded_tile(seat, discarded, False)
                public[seat]["discards"].append({"tile": discarded, "tsumogiri": False, "turn": 80 + offset})
        if drawn is not None:
            player.draw_tile(drawn)
        if own_riichi:
            player.in_riichi = True
            public[0]["riichi"] = True
        table.count_of_remaining_tiles = 1 if stage == 2 else 40 - (stage % 2) * 20
        if is_open:
            table.add_discarded_tile(1, tile, False)
            public[1]["discards"].append({"tile": tile, "tsumogiri": False, "turn": 100})
        for seat in range(1, 4):
            public[seat]["safeTileTypes"] = table.players[seat].all_safe_tiles
        if own_kind == "shominkan":
            original = next(m for m in melds if m["tiles"][0] // 4 == kan_type)
            kan = {**original, "kind": own_kind, "tiles": sorted(original["tiles"] + [tile])}
        else:
            kan = {"kind": own_kind, "tiles": list(range(kan_type * 4, kan_type * 4 + 4))}
            if is_open:
                kan.update(calledTile=tile, **{"from": 1})
        allowed = [{"type": "pass"}] if is_open else [{"type": "discard", "tile": t, "riichi": False} for t in hand]
        allowed.append({"type": "meld", "meld": kan})
        try:
            result = player.should_call_kan(tile, is_open, from_riichi=own_riichi)
        except AssertionError as error:
            # Keep upstream assertion failures visible in corpus metadata. They
            # provide no decision oracle and must not be silently treated as passes.
            oracle_errors.append({"name": f"kan-{name}-{stage}", "error": str(error)})
            continue
        fixtures.append({"name": f"kan-{name}-{stage}", "request": {"table": {
            "seat": 0, "dealer": index % 4, "roundIndex": 0, "tilesRemaining": table.count_of_remaining_tiles,
            "hand": hand, "drawnTile": drawn, "doraIndicators": [indicator // 4], "doraIndicatorTiles": [indicator],
            "players": public, "meldWasCalled": bool(melds)}, "context": {"handState": saved},
            "offeredTile": tile if is_open else None, "offeredBy": 1 if is_open else None, "legalActions": allowed},
            "expected": {"kan": result is not None, "action": {"type": "meld", "meld": kan} if result else None}})
version = subprocess.check_output(["git", "-C", str(reference), "rev-parse", "HEAD"], text=True).strip()
header = json.dumps({"upstreamCommit": version, "seed": SEED, "oracleErrors": oracle_errors}, indent=2)
rows = ",\n".join("    " + json.dumps(f, separators=(",", ":")) for f in fixtures)
Path(sys.argv[2]).write_text(header[:-2] + ',\n  "fixtures": [\n' + rows + '\n  ]\n}\n')
print(f"Wrote {len(fixtures)} kan oracle cases from {version}")
