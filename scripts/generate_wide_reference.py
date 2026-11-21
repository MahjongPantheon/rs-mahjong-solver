"""Generate 2+-shanten discard and opening-plan oracles.

Usage: python scripts/generate_wide_reference.py ../tenhou-python-bot tests/wide-reference.json
Requires mahjong==1.2.0.dev7. All sampling precedes Rust comparisons.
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
from game.ai.strategies.tanyao import TanyaoStrategy
from game.ai.strategies.yakuhai import YakuhaiStrategy
from game.ai.strategies.honitsu import HonitsuStrategy
from game.ai.strategies.chinitsu import ChinitsuStrategy
from mahjong.shanten import Shanten
from mahjong.tile import TilesConverter
from mahjong.utils import is_man
from utils.decisions_logger import MeldPrint
from utils.settings_handler import settings

settings.PRINT_LOGS = False
SEED = 20261127
rng = random.Random(SEED)
calc = Shanten()
CLASSES = {"tanyao": (TanyaoStrategy, 2), "yakuhai": (YakuhaiStrategy, 0),
           "honitsu": (HonitsuStrategy, 1), "chinitsu": (ChinitsuStrategy, 4)}
NAMES = {0:"yakuhai", 1:"honitsu", 2:"tanyao", 3:"formal_tenpai", 4:"chinitsu", 6:"open_tenpai"}


def types(text):
    return ["mpsz".index(s) * 9 + int(n) - 1
            for ranks, s in re.findall(r"([1-9]+)([mpsz])", text) for n in ranks]


def allocate(ts):
    used = [0] * 34
    result = []
    for t in ts:
        if used[t] == 4:
            return None
        result.append(t * 4 + used[t])
        used[t] += 1
    return result


shapes = []
for index in range(64):
    plan = None if index < 32 else ["tanyao", "yakuhai", "honitsu", "chinitsu"][(index - 32) // 8]
    fixed = [] if plan is None else [31] * 3 if plan == "yakuhai" else [0, 1, 2] if plan in ["honitsu", "chinitsu"] else [5, 6, 7]
    target = 2 + (index % 2) if plan in ["honitsu", "chinitsu"] else 2 + index % 4
    while True:
        if target >= 4:
            ts = [t // 4 for t in rng.sample(range(136), 11 if fixed else 14)]
        elif plan in ["honitsu", "chinitsu"]:
            n = 8 if target == 2 else 6
            ts = [rng.randrange(9) for _ in range(n)] + rng.sample(range(9, 34), 11 - n)
        else:
            suited = [0, 9, 18]
            def run(size):
                start = rng.choice(suited) + rng.randrange(10 - size)
                return [start + d for d in range(size)]
            pair = 32 if plan == "yakuhai" else rng.randrange(34)
            ts = [pair, pair]
            for _ in range(3 if target == 2 else 2):
                ts += run(2)
            if not fixed and target == 2:
                ts += run(3)
            while len(ts) < (11 if fixed else 14):
                ts.append(rng.randrange(34))
        physical = allocate(fixed + ts)
        if physical is None:
            continue
        c = [ts.count(t) for t in range(34)]
        regular = calc.calculate_shanten(c, use_chiitoitsu=False, use_kokushi=False)
        pairs = calc.calculate_shanten(c, use_chiitoitsu=True, use_kokushi=False)
        if regular == target and (fixed or pairs >= 2):
            shapes.append((f"sample-{index}", ts, fixed, plan))
            break
fixtures = []
for index, (name, ts, fixed, plan) in enumerate(shapes):
    physical = allocate(fixed + ts)
    meld_tiles = physical[:len(fixed)]
    hand = sorted(physical[len(fixed):])
    drawn = hand[(index * 7) % len(hand)]
    for stage, step in enumerate([2, 6, 11, 15]):
        pool = [t for t in range(136) if t not in physical]
        rng.shuffle(pool)
        # Mix random indicators and indicators pointing at a retained pair/set.
        dora_type = max(set(ts), key=lambda t: (ts.count(t), t))
        indicator_type = dora_type // 9 * 9 + (dora_type % 9 - 1) % 9 if dora_type < 27 else 27 + (dora_type - 28) % 4 if dora_type < 31 else 31 + (dora_type - 32) % 3
        indicator = next((t for t in pool if t // 4 == indicator_type), pool[-1]) if stage % 2 == 0 else pool[-1]
        pool.remove(indicator)
        dealer = index % 4
        round_index = 7 if stage == 3 and index % 3 == 1 else 0
        scores = [180, 300, 260, 260] if round_index else [250] * 4
        table = Table()
        table.init_round(round_index, 0, 0, indicator, dealer, scores)
        player = table.player
        player.init_hand(sorted([t for t in hand if t != drawn] + meld_tiles))
        public = [{"score": scores[s] * 100, "initialSeat": s, "discards": []} for s in range(4)]
        for seat, p in enumerate(table.players):
            p.first_seat = seat
        context = {}
        if plan:
            kind = "pon" if plan == "yakuhai" else "chi"
            player.melds.append(MeldPrint(meld_type=kind, tiles=meld_tiles, opened=True, called_tile=meld_tiles[0], who=0, from_who=3))
            for tile in meld_tiles:
                table._add_revealed_tile(tile)
            public[0]["melds"] = [{"kind": kind, "tiles": meld_tiles, "calledTile": meld_tiles[0], "from": 3}]
            cls, strategy_id = CLASSES[plan]
            strategy = cls(strategy_id, player)
            strategy.should_activate_strategy(player.tiles)
            if plan in ["honitsu", "chinitsu"]:
                strategy.chosen_suit = is_man
            strategy.not_suitable_tiles = [t for t in range(34) if not strategy.is_tile_suitable(t * 4)]
            player.ai.open_hand_handler.current_strategy = strategy
            context.update(strategy=plan, suit=0 if plan in ["honitsu", "chinitsu"] else None)
            table.meld_was_called = True
        for turn in range(step * 4):
            seat = turn % 4
            declare = index % 3 == 2 and seat in ([1, 2] if stage == 2 else [1]) and turn // 4 == min(step - 1, 4)
            tile = pool.pop()
            if declare:
                table.players[seat].in_riichi = True
                public[seat].update(riichi=True, riichiTurn=turn)
            table.add_discarded_tile(seat, tile, turn % 7 == 0)
            if declare:
                table.players[seat].discards[-1].riichi_discard = True
                table.players[seat].riichi_tile_136 = tile
            public[seat]["discards"].append({"tile": tile, "tsumogiri": turn % 7 == 0, "riichi": declare, "turn": turn})
        table.count_of_remaining_tiles = max(1, 70 - step * 4)
        for seat in range(1, 4):
            public[seat]["safeTileTypes"] = table.players[seat].all_safe_tiles
        builder = player.ai.hand_builder
        pre = TilesConverter.to_34_array(player.closed_hand)
        previous_shanten, pairs = builder.calculate_shanten_and_decide_hand_structure(pre)
        waiting, _ = builder.calculate_waits(pre, TilesConverter.to_34_array(player.tiles), use_chiitoitsu=pairs)
        previous_ukeire = builder.count_tiles(waiting, pre)
        player.ai.shanten = previous_shanten
        player.ai.ukeire = previous_ukeire
        player.ai.waiting = waiting
        player.in_tempai = previous_shanten == 0
        context["handState"] = {"shanten": previous_shanten, "waits": waiting, "ukeire": previous_ukeire}
        player.draw_tile(drawn)
        raw, minimum = builder.find_discard_options()
        assert min(c.shanten for c in raw) >= 2, name
        first = max((c for c in raw if c.shanten == min(x.shanten for x in raw)), key=lambda c: c.ukeire)
        width = max(8, round(first.ukeire * 0.2))
        components = []
        for c in raw:
            if c.shanten == first.shanten and c.shanten <= 3 and c.ukeire + width >= first.ukeire:
                builder.calculate_second_level_ukeire(c)
            components.append({"tile": c.tile_to_discard_136, "shanten": c.shanten, "waits": c.waiting, "ukeire": c.ukeire,
                               "secondUkeire": c.ukeire_second, "value": c.valuation})
        selected = builder.choose_tile_to_discard()
        strategy = player.ai.open_hand_handler.current_strategy
        strategy_name = NAMES[strategy.type] if strategy else None
        suit = 0 if strategy_name in ["honitsu", "chinitsu"] and strategy.chosen_suit == is_man else 1 if strategy_name in ["honitsu", "chinitsu"] and strategy.chosen_suit.__name__ == "is_pin" else 2 if strategy_name in ["honitsu", "chinitsu"] else None
        fixtures.append({"name": f"wide-{name}-{step}", "request": {"table": {
            "seat": 0, "dealer": dealer, "roundIndex": round_index, "tilesRemaining": table.count_of_remaining_tiles,
            "hand": player.closed_hand[:], "drawnTile": drawn, "doraIndicators": [indicator // 4], "doraIndicatorTiles": [indicator],
            "players": public, "meldWasCalled": table.meld_was_called}, "context": context,
            "legalActions": [{"type": "discard", "tile": t, "riichi": False} for t in hand]},
            "expected": {"tileType": selected.tile_to_discard_34, "riichi": selected.with_riichi,
                         "shanten": selected.shanten, "ukeire": selected.ukeire, "strategy": strategy_name, "suit": suit,
                         "raw": components}})
version = subprocess.check_output(["git", "-C", str(reference), "rev-parse", "HEAD"], text=True).strip()
header = json.dumps({"upstreamCommit": version, "seed": SEED}, indent=2)
rows = ",\n".join("    " + json.dumps(f, separators=(",", ":")) for f in fixtures)
Path(sys.argv[2]).write_text(header[:-2] + ',\n  "fixtures": [\n' + rows + '\n  ]\n}\n')
print(f"Wrote {len(fixtures)} wide-hand oracles from {version}")
