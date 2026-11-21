"""Generate tenpai/tanki oracles using the default upstream policy.

Usage: python scripts/generate_tenpai_reference.py ../tenhou-python-bot tests/tenpai-reference.json
Requires mahjong==1.2.0.dev7. No runtime dependency on Python.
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
from utils.decisions_logger import MeldPrint
from utils.settings_handler import settings

settings.PRINT_LOGS = False
SEED = 20261124
rng = random.Random(SEED)


def allocate(types):
    used = [0] * 34
    result = []
    for t in types:
        if used[t] == 4:
            return None
        result.append(t * 4 + used[t])
        used[t] += 1
    return result


def notation(text):
    return ["mpsz".index(s) * 9 + int(n) - 1
            for ranks, s in re.findall(r"([1-9]+)([mpsz])", text) for n in ranks]


shapes = []
for index in range(40):
    while True:
        opened = index >= 30
        types = []
        if index < 20:
            for t in rng.sample(range(34), 6):
                types += [t, t]
        else:
            for _ in range(3 if opened else 4):
                if rng.random() < 0.5:
                    t = rng.randrange(34)
                    types += [t] * 3
                else:
                    t = rng.randrange(3) * 9 + rng.randrange(7)
                    types += [t, t + 1, t + 2]
        singletons = rng.sample([t for t in range(34) if t not in types], 2)
        meld = [31] * 3 if opened else []
        if allocate(meld + types + singletons) is not None:
            shapes.append((f"{'open' if opened else 'regular' if index >= 20 else 'pairs'}-{index}", types + singletons, meld))
            break
# Sequence/pair ambiguity and upstream suji/kabe examples, with distinct copies.
for index, text in enumerate(["1122334455667m1z", "1112223334445m1z", "1112345678999m1z",
                              "22336688m99p19s22z", "55669m224477p119s",
                              "55668m224477p118s", "11557m224477p117s",
                              "11226m224477p116s", "11225m224477p115s"]):
    shapes.append((f"fixed-{index}", notation(text), []))

fixtures = []
for shape_index, (name, types, meld_types) in enumerate(shapes):
    physical = allocate(meld_types + types)
    meld_tiles = physical[:len(meld_types)]
    hand = physical[len(meld_types):]
    for stage, step in enumerate([2, 7, 12, 16]):
        pool = [t for t in range(136) if t not in physical]
        rng.shuffle(pool)
        indicator = pool.pop()
        table = Table()
        dealer = shape_index % 4
        table.init_round(0, stage % 3, stage % 2, indicator, dealer, [250] * 4)
        for seat, player in enumerate(table.players):
            player.first_seat = seat
        player = table.player
        player.init_hand(sorted(hand[:-1] + meld_tiles))
        public = [{"score": 25000, "initialSeat": s, "discards": []} for s in range(4)]
        context = {}
        if meld_types:
            meld = MeldPrint(meld_type="pon", tiles=meld_tiles, opened=True, called_tile=meld_tiles[0], who=0, from_who=3)
            player.melds.append(meld)
            for tile in meld_tiles:
                table._add_revealed_tile(tile)
            public[0]["melds"] = [{"kind": "pon", "tiles": meld_tiles, "calledTile": meld_tiles[0], "from": 3}]
            table.meld_was_called = True
        # Explicitly vary own suji, strong walls and live/furiten singletons.
        preferred = []
        last = types[-1]
        if stage == 0 and last < 27:
            suji = last + 3 if last % 9 < 6 else last - 3
            preferred = [(0, suji)]
        elif stage == 1 and last < 27:
            neighbor = last + 1 if last % 9 < 8 else last - 1
            preferred = [(1, neighbor)] * sum(t // 4 == neighbor for t in pool)
        elif stage == 2:
            preferred = [(0, last)]
        else:
            preferred = [(1, last)] * sum(t // 4 == last for t in pool)
        scheduled = {s: [] for s in range(4)}
        for seat, t in preferred:
            copy = next((x for x in pool if x // 4 == t), None)
            if copy is not None:
                pool.remove(copy)
                scheduled[seat].append(copy)
        threat = shape_index % 5 == 0
        for turn in range(step * 4):
            seat = turn % 4
            tile = scheduled[seat].pop(0) if scheduled[seat] else pool.pop()
            declare = threat and seat == 1 and turn // 4 == min(step - 1, 5)
            if declare:
                table.players[seat].in_riichi = True
                public[seat].update(riichi=True, riichiTurn=turn)
            table.add_discarded_tile(seat, tile, False)
            if declare:
                table.players[seat].discards[-1].riichi_discard = True
                table.players[seat].riichi_tile_136 = tile
            public[seat]["discards"].append({"tile": tile, "tsumogiri": False, "riichi": declare, "turn": turn})
        table.count_of_remaining_tiles = max(0, 70 - step * 4)
        for seat in range(1, 4):
            public[seat]["safeTileTypes"] = table.players[seat].all_safe_tiles
        player.draw_tile(hand[-1])
        builder = player.ai.hand_builder
        captured = []
        original = builder._choose_best_discard_in_tempai
        def capture(options, after_meld):
            result = original(options, after_meld)
            captured.extend(options)
            return result
        builder._choose_best_discard_in_tempai = capture
        raw, _ = builder.find_discard_options()
        assert min(c.shanten for c in raw) == 0, name
        legal = [{"type": "discard", "tile": t, "riichi": False} for t in hand]
        if not meld_types:
            for t in hand:
                if any(c.shanten == 0 and c.tile_to_discard_34 == t // 4 for c in raw):
                    legal.append({"type": "discard", "tile": t, "riichi": True})
        selected = builder.choose_tile_to_discard()
        components = []
        for c in captured:
            d = c.tempai_descriptor
            pattern = None
            if len(c.waiting) == 1:
                after = [t for t in player.tiles if t != c.tile_to_discard_136]
                pattern = builder.divide_hand(after, c.waiting[0])[0][0]
            components.append({"tile": c.tile_to_discard_136, "waits": c.waiting,
                "withRiichi": c.with_riichi, "expectedValue": d["cost_x_ukeire"],
                "handCost": d["hand_cost"], "furiten": d["is_furiten"],
                "tankiType": d["tanki_type"], "pattern": pattern})
        fixtures.append({"name": f"tenpai-{name}-{step}", "request": {"table": {
            "seat": 0, "dealer": dealer, "roundIndex": 0, "honba": stage % 3, "riichiSticks": stage % 2,
            "tilesRemaining": table.count_of_remaining_tiles, "hand": player.closed_hand[:], "drawnTile": hand[-1],
            "doraIndicators": [indicator // 4], "doraIndicatorTiles": [indicator], "players": public,
            "meldWasCalled": table.meld_was_called}, "context": context, "legalActions": legal},
            "expected": {"tileType": selected.tile_to_discard_34, "riichi": selected.with_riichi,
                "shanten": selected.shanten, "ukeire": selected.ukeire, "tenpai": components}})
version = subprocess.check_output(["git", "-C", str(reference), "rev-parse", "HEAD"], text=True).strip()
header = json.dumps({"upstreamCommit": version, "seed": SEED}, indent=2)
rows = ",\n".join("    " + json.dumps(f, separators=(",", ":")) for f in fixtures)
Path(sys.argv[2]).write_text(header[:-2] + ',\n  "fixtures": [\n' + rows + '\n  ]\n}\n')
print(f"Wrote {len(fixtures)} tenpai oracle cases from {version}")
