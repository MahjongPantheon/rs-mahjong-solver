"""Generate one-shanten component and decision oracles, never a runtime dependency.

Usage: python scripts/generate_shanten_reference.py ../tenhou-python-bot tests/shanten-reference.json
Requires mahjong==1.2.0.dev7 from the reference's requirements.
"""
import json
import random
import subprocess
import sys
from pathlib import Path

sys.dont_write_bytecode = True
reference = Path(sys.argv[1]).resolve()
sys.path.insert(0, str(reference / "project"))
from game.table import Table
from game.ai.strategies.main import BaseStrategy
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
SEED = 20261123
rng = random.Random(SEED)
calculator = Shanten()


def allocate(types):
    used = [0] * 34
    result = []
    for t in types:
        if used[t] == 4:
            return None
        result.append(t * 4 + used[t])
        used[t] += 1
    return sorted(result)


def make_shape(open_strategy):
    # Two complete sets + a pair + three partial sets (one fewer complete set
    # when open). Accept by reference shanten only, never by policy agreement.
    while True:
        if open_strategy in ["honitsu", "chinitsu"]:
            suited = [0]
        else:
            suited = [0, 9, 18]
        def run(size):
            low = rng.randrange(1, 7 - size + 1) if open_strategy == "tanyao" else rng.randrange(10 - size)
            return [rng.choice(suited) + low + d for d in range(size)]
        types = []
        for _ in range(1 if open_strategy else 2):
            types += run(3)
        pair = 32 if open_strategy in ["yakuhai", "honitsu"] else rng.choice(suited) + rng.randrange(1, 8)
        types += [pair, pair]
        for _ in range(3):
            types += run(2)
        if open_strategy == "honitsu" and rng.random() < 0.5:
            types[-2:] = [10, 11]  # a transition toward the caller's retained flush plan
        meld_types = {"tanyao": [5, 6, 7], "yakuhai": [22, 22, 22],
                      "honitsu": [0, 1, 2], "chinitsu": [0, 1, 2]}.get(open_strategy, [])
        physical = allocate(types + meld_types)
        if physical is None:
            continue
        closed_counts = [types.count(t) for t in range(34)]
        if calculator.calculate_shanten(closed_counts, use_chiitoitsu=False, use_kokushi=False) != 1:
            continue
        # Allocate meld copies first so the concealed part cannot overlap them.
        all_tiles = allocate(meld_types + types)
        meld_tiles = all_tiles[:0]
        used = set()
        for t in meld_types:
            tile = next(tile for tile in all_tiles if tile // 4 == t and tile not in used)
            meld_tiles.append(tile)
            used.add(tile)
        hand = [tile for tile in all_tiles if tile not in used]
        return hand, meld_tiles


fixtures = []
for shape_index in range(48):
    strategy_name = None if shape_index < 32 else ["tanyao", "yakuhai", "honitsu", "chinitsu"][(shape_index - 32) // 4]
    hand, meld_tiles = make_shape(strategy_name)
    for stage, step in enumerate([2, 6, 12, 16]):
        index = len(fixtures)
        pool = [t for t in range(136) if t not in hand + meld_tiles]
        rng.shuffle(pool)
        indicator = pool.pop()
        table = Table()
        dealer = shape_index % 4
        table.init_round(0, index % 3, index % 2, indicator, dealer, [250] * 4)
        for seat, p in enumerate(table.players):
            p.first_seat = seat
        player = table.player
        player.init_hand(sorted(hand[:-1] + meld_tiles))
        public = [{"score": 25000, "initialSeat": s, "discards": []} for s in range(4)]
        context = {}
        if strategy_name:
            kind = "pon" if strategy_name == "yakuhai" else "chi"
            meld = MeldPrint(meld_type=kind, tiles=meld_tiles, opened=True, called_tile=meld_tiles[0], who=0, from_who=3)
            player.melds.append(meld)
            for tile in meld_tiles:
                table._add_revealed_tile(tile)
            public[0]["melds"] = [{"kind": kind, "tiles": meld_tiles, "calledTile": meld_tiles[0], "from": 3}]
            cls, strategy_id = {"tanyao": (TanyaoStrategy, BaseStrategy.TANYAO),
                               "yakuhai": (YakuhaiStrategy, BaseStrategy.YAKUHAI),
                               "honitsu": (HonitsuStrategy, BaseStrategy.HONITSU),
                               "chinitsu": (ChinitsuStrategy, BaseStrategy.CHINITSU)}[strategy_name]
            strategy = cls(strategy_id, player)
            if strategy_name in ["honitsu", "chinitsu"]:
                strategy.chosen_suit = is_man
            strategy.not_suitable_tiles = [t for t in range(34) if not strategy.is_tile_suitable(t * 4)]
            player.ai.open_hand_handler.current_strategy = strategy
            context = {"strategy": strategy_name, "suit": 0 if strategy_name in ["honitsu", "chinitsu"] else None}
            table.meld_was_called = True
        threat = shape_index % 2 == 1
        for turn in range(step * 4):
            seat = turn % 4
            declare = threat and seat == 1 and turn // 4 == min(step - 1, 5)
            tile = pool.pop()
            tsumogiri = rng.random() < 0.3
            if declare:
                table.players[seat].in_riichi = True
                public[seat].update(riichi=True, riichiTurn=turn)
            table.add_discarded_tile(seat, tile, tsumogiri)
            if declare:
                table.players[seat].discards[-1].riichi_discard = True
                table.players[seat].riichi_tile_136 = tile
            public[seat]["discards"].append({"tile": tile, "tsumogiri": tsumogiri, "riichi": declare, "turn": turn})
        table.count_of_remaining_tiles = max(0, 70 - step * 4)
        for seat in range(1, 4):
            public[seat]["safeTileTypes"] = table.players[seat].all_safe_tiles
        player.draw_tile(hand[-1])
        builder = player.ai.hand_builder
        raw, minimum = builder.find_discard_options()
        # Every fixture must actually exercise one-shanten structure, including
        # the reference's late seven-pairs selection rule.
        assert min(x.shanten for x in raw) == 1, (index, hand, minimum)
        components = []
        for candidate in raw:
            if candidate.shanten != 1:
                continue
            builder.calculate_second_level_ukeire(candidate)
            components.append({"tile": candidate.tile_to_discard_136, "shanten": candidate.shanten,
                "waits": candidate.waiting, "ukeire": candidate.ukeire,
                "secondUkeire": candidate.ukeire_second, "secondCost": candidate.second_level_cost,
                "averageSecondLevelWaits": candidate.average_second_level_waits,
                "averageSecondLevelCost": candidate.average_second_level_cost})
        selected = builder.choose_tile_to_discard()
        fixtures.append({"name": f"one-shanten-{strategy_name or 'closed'}-{shape_index}-{step}",
            "request": {"table": {"seat": 0, "dealer": dealer, "roundIndex": 0,
                "honba": index % 3, "riichiSticks": index % 2,
                "tilesRemaining": table.count_of_remaining_tiles, "hand": player.closed_hand[:], "drawnTile": hand[-1],
                "doraIndicators": [indicator // 4], "doraIndicatorTiles": [indicator], "players": public,
                "meldWasCalled": table.meld_was_called},
                "context": context, "legalActions": [{"type": "discard", "tile": t, "riichi": False} for t in hand]},
            "expected": {"tileType": selected.tile_to_discard_34, "riichi": selected.with_riichi,
                "shanten": selected.shanten, "ukeire": selected.ukeire, "secondLevel": components,
                "evaluationContext": context if strategy_name else {}},
        })
version = subprocess.check_output(["git", "-C", str(reference), "rev-parse", "HEAD"], text=True).strip()
header = json.dumps({"upstreamCommit": version, "seed": SEED}, indent=2)
rows = ",\n".join("    " + json.dumps(f, separators=(",", ":")) for f in fixtures)
Path(sys.argv[2]).write_text(header[:-2] + ',\n  "fixtures": [\n' + rows + '\n  ]\n}\n')
print(f"Wrote {len(fixtures)} one-shanten oracle cases from {version}")
