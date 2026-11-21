"""Generate reproducible public-information defense and placement oracle cases.

Usage: python scripts/generate_defence_reference.py ../tenhou-python-bot tests/defence-reference.json
Requires the reference's mahjong==1.2.0.dev7. No Python code runs in production.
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
from utils.settings_handler import settings
from utils.decisions_logger import MeldPrint

settings.PRINT_LOGS = False
SEED = 20261122
rng = random.Random(SEED)


def tiles(notation):
    values = {"m": "", "p": "", "s": "", "z": ""}
    for numbers, suit in re.findall(r"([0-9]+)([mpsz])", notation):
        values[suit] += numbers
    return TilesConverter.string_to_136_array(
        man=values["m"], pin=values["p"], sou=values["s"], honors=values["z"], has_aka_dora=True
    )


hands = [
    "11134567s159p459m", "123456789m123p11z", "123m456m789p234s11z",
    "234456m345p234s22z", "1122334455667m1z", "123456m123p678s11z",
    "11134567s456p455m", "123456789p11223z",
]
fixtures = []
for index in range(256):
    step = [4, 8, 13, 16][index % 4]
    hand = tiles(hands[(index // 4) % len(hands)]) if index < 96 or index >= 128 else rng.sample(range(136), 14)
    pool = [tile for tile in range(136) if tile not in hand]
    rng.shuffle(pool)
    indicator = pool.pop()
    dealer = index % 4
    round_index = 7 if index % 5 == 0 else 0
    scores = ([180, 320, 270, 230] if index % 10 == 0 else
              [500, 250, 150, 100] if index % 5 == 0 else [250] * 4)
    table = Table()
    table.init_round(round_index, index % 3, index % 2, indicator, dealer, scores)
    for seat, p in enumerate(table.players):
        p.first_seat = seat
    table.recalculate_players_position()
    player = table.player
    player.init_hand(sorted(hand[:-1]))
    public = [{"score": scores[seat] * 100, "initialSeat": p.first_seat, "discards": []}
              for seat, p in enumerate(table.players)]
    if index >= 128:
        suit = index % 3
        patterns = [
            [("pon", [31] * 3)],
            [("chi", [1, 2, 3]), ("chi", [10, 11, 12])],
            [("chi", [0, 1, 2]), ("chi", [15, 16, 17])],
            [("pon", [1] * 3), ("pon", [13] * 3), ("pon", [26] * 3)],
            [("pon", [31] * 3), ("chi", [suit * 9 + r for r in [3, 4, 5]])],
            [("chi", [suit * 9 + r for r in [0, 1, 2]]), ("chi", [suit * 9 + r for r in [6, 7, 8]])],
            [("chi", [suit * 9 + r for r in [1, 2, 3]])],
            [("ankan", [32] * 4), ("pon", [31] * 3)],
        ][index % 8]
        for kind, types in patterns:
            # Allocate distinct physical copies; choose an available equivalent
            # shape when a fixed hand or the indicator already uses too many.
            variants = [types]
            if kind != "chi":
                variants += [[t] * len(types) for t in range(34)]
            else:
                variants += [[base + r for r in range(low, low + 3)] for base in [0, 9, 18] for low in range(7)]
            chosen = next(shape for shape in variants
                          if all(sum(tile // 4 == t for tile in pool) >= shape.count(t) for t in set(shape)))
            physical = []
            for t in chosen:
                tile = next(tile for tile in pool if tile // 4 == t)
                pool.remove(tile)
                physical.append(tile)
            opened = kind != "ankan"
            meld = MeldPrint(meld_type=MeldPrint.CHI if kind == "chi" else MeldPrint.PON if kind == "pon" else MeldPrint.KAN,
                             tiles=physical, opened=opened, called_tile=physical[0] if opened else None,
                             who=1, from_who=(0 if kind == "chi" else 3) if opened else 1)
            table.players[1].melds.append(meld)
            for tile in physical:
                table._add_revealed_tile(tile)
            public[1].setdefault("melds", []).append({"kind": kind, "tiles": physical,
                **({"calledTile": physical[0], "from": 0 if kind == "chi" else 3} if opened else {})})
        table.meld_was_called = True
    threatening = ([1, 2] if index % 3 == 0 else [1]) if index < 128 else ([2] if index % 3 == 0 else [])
    riichi_steps = {seat: min(step - 1, [3, 6, 12][index % 3]) for seat in threatening}
    turn = 0
    for own_step in range(step):
        for seat in range(4):
            # Flush-like rivers stay in other suits until a late hand discard;
            # other cases retain random rivers, including misleading early suji.
            if index >= 128 and seat == 1 and index % 8 in [4, 5]:
                choices = [t for t in pool if (t // 4 // 9 == suit) == (own_step >= step - 2)]
                tile = choices[-1] if choices else pool[-1]
                pool.remove(tile)
            else:
                tile = pool.pop()
            tsumogiri = rng.random() < 0.35 or seat in riichi_steps and own_step > riichi_steps[seat]
            declare = seat in riichi_steps and own_step == riichi_steps[seat]
            if declare:
                table.players[seat].in_riichi = True
                public[seat]["riichi"] = True
                public[seat]["riichiTurn"] = turn
            table.add_discarded_tile(seat, tile, tsumogiri)
            if declare:
                table.players[seat].discards[-1].riichi_discard = True
                table.players[seat].riichi_tile_136 = tile
            public[seat]["discards"].append({"tile": tile, "tsumogiri": tsumogiri, "riichi": declare, "turn": turn})
            turn += 1
    remaining = max(0, 70 - 4 * step)
    table.count_of_remaining_tiles = remaining
    for seat in range(1, 4):
        public[seat]["safeTileTypes"] = table.players[seat].all_safe_tiles
    player.draw_tile(hand[-1])
    raw, _ = player.ai.hand_builder.find_discard_options()
    riichi_types = {x.tile_to_discard_34 for x in raw if x.shanten == 0}
    legal = []
    for tile in player.closed_hand:
        legal.append({"type": "discard", "tile": tile, "riichi": False})
        if tile // 4 in riichi_types and remaining > 4 and scores[0] >= 10:
            legal.append({"type": "discard", "tile": tile, "riichi": True})
    threats = player.ai.defence.get_threatening_players()
    for enemy in threats:
        player.ai.defence.calculate_tiles_danger(raw, enemy)
    danger = [{"tile": x.tile_to_discard_136,
               "danger": [0] + [x.danger.get_total_danger_for_player(s) for s in range(1, 4)]}
              for x in raw]
    player.ai.hand_builder.mark_tiles_riichi_decision(raw)
    for x, detail in zip(raw, danger):
        detail.update(shanten=x.shanten, ukeire=x.ukeire, riichi=x.with_riichi)
        detail["cost"] = [0] * 4
        detail["ryanmenCost"] = [0] * 4
        for enemy in threats:
            detail["cost"][enemy.enemy.seat] = enemy.get_assumed_hand_cost(x.tile_to_discard_136, False)
            detail["ryanmenCost"][enemy.enemy.seat] = enemy.get_assumed_hand_cost(x.tile_to_discard_136, True)
        if x.shanten == 0:
            saved_hand, saved_discards = player.ai.hand_builder.emulate_discard(x)
            detail["expectedValue"], detail["handCost"] = player.ai.hand_builder._estimate_cost_x_ukeire(x, x.with_riichi)
            player.ai.hand_builder.restore_after_emulate_discard(saved_hand, saved_discards)
    selected = player.ai.hand_builder.choose_tile_to_discard()
    fixtures.append({
        "name": f"{'riichi' if index < 128 else 'open'}-defence-{index}",
        "request": {"table": {
            "seat": 0, "dealer": dealer, "roundIndex": round_index,
            "honba": index % 3, "riichiSticks": index % 2,
            "tilesRemaining": remaining, "hand": player.closed_hand[:], "drawnTile": hand[-1],
            "doraIndicators": [indicator // 4], "doraIndicatorTiles": [indicator],
            "players": public, "meldWasCalled": table.meld_was_called,
        }, "legalActions": legal},
        "expected": {"tileType": selected.tile_to_discard_34, "riichi": selected.with_riichi,
                     "shanten": selected.shanten, "ukeire": selected.ukeire,
                     "threats": [x.enemy.seat for x in threats], "candidates": danger},
    })

version = subprocess.check_output(["git", "-C", str(reference), "rev-parse", "HEAD"], text=True).strip()
# Keep one generated case per line so fixture changes remain bounded in diffs.
header = json.dumps({"upstreamCommit": version, "seed": SEED}, indent=2)
rows = ",\n".join("    " + json.dumps(f, separators=(",", ":")) for f in fixtures)
Path(sys.argv[2]).write_text(header[:-2] + ',\n  "fixtures": [\n' + rows + '\n  ]\n}\n')
print(f"Wrote {len(fixtures)} defense oracle decisions from {version}")
