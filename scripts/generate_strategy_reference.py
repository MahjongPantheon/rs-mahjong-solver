"""Check default strategy activation on shapes extracted from upstream unit tests.

Usage: python scripts/generate_strategy_reference.py ../tenhou-python-bot tests/strategy-reference.json
Requires mahjong==1.2.0.dev7. The Rust port is not consulted during generation.
"""
import ast
import json
import random
import subprocess
import sys
from pathlib import Path

sys.dont_write_bytecode = True
reference = Path(sys.argv[1]).resolve()
sys.path.insert(0, str(reference / "project"))
from game.table import Table
from mahjong.tile import TilesConverter
from mahjong.utils import is_man, is_pin, is_sou
from utils.settings_handler import settings

settings.PRINT_LOGS = False
SEED = 20261128
rng = random.Random(SEED)
NAMES = {0:"yakuhai", 1:"honitsu", 2:"tanyao", 3:"formal_tenpai", 4:"chinitsu", 6:"open_tenpai"}

shapes = {}
for filename in sorted((reference / "project/game/ai/strategies/tests").glob("test_*.py")):
    tree = ast.parse(filename.read_text())
    for call in ast.walk(tree):
        if not isinstance(call, ast.Call) or not isinstance(call.func, ast.Name) or call.func.id != "string_to_136_array":
            continue
        if not all(k.arg in ["man", "pin", "sou", "honors"] and isinstance(k.value, ast.Constant) and isinstance(k.value.value, str) for k in call.keywords):
            continue
        tile_types = sorted([base + int(rank) - 1 for k in call.keywords for rank in k.value.value
                             for base in [{"man":0, "pin":9, "sou":18, "honors":27}[k.arg]]])
        if len(tile_types) not in [13, 14] or max(tile_types, default=0) > 33 or any(tile_types.count(t) > 4 for t in tile_types):
            continue
        shapes.setdefault(tuple(tile_types), f"{filename.stem}:{call.lineno}")
fixtures = []
for index, (shape, origin) in enumerate(shapes.items()):
    used = [0] * 34
    tiles = []
    for t in shape:
        tiles.append(t * 4 + used[t])
        used[t] += 1
    offered = tiles[-1] if len(tiles) == 14 else None
    hand = tiles[:-1] if offered is not None else tiles[:]
    for stage, step in enumerate([0, 5, 10, 11, 13, 16]):
        pool = [t for t in range(136) if t not in tiles]
        rng.shuffle(pool)
        if stage % 3 == 0:
            preferred = [t for t in range(27) if 1 <= t % 9 <= 7 and used[t] >= 2]
            dora = max(preferred, key=lambda t:(used[t],t)) if preferred else 1
            indicator_type = dora // 9 * 9 + (dora % 9 - 1) % 9
        elif stage % 3 == 1:
            indicator_type = 31  # green dragon dora, with varied valued-pair opportunities
        else:
            indicator_type = pool[-1] // 4
        indicator = next((t for t in pool if t // 4 == indicator_type), pool[-1])
        pool.remove(indicator)
        dealer = (index + stage) % 4
        round_index = 7 if stage == 5 else 0
        scores = [210, 300, 250, 240] if round_index else [250] * 4
        table = Table()
        table.init_round(round_index, 0, 0, indicator, dealer, scores)
        player = table.player
        player.init_hand(hand[:])
        public = [{"score":scores[s]*100,"initialSeat":s,"discards":[]} for s in range(4)]
        for seat, p in enumerate(table.players):
            p.first_seat = seat
        for turn in range(step * 4):
            seat = turn % 4
            tile = pool.pop()
            table.add_discarded_tile(seat, tile, False)
            public[seat]["discards"].append({"tile":tile,"tsumogiri":False,"turn":turn})
        if offered is not None:
            table.add_discarded_tile(3, offered, False)
            public[3]["discards"].append({"tile":offered,"tsumogiri":False,"turn":step*4+3})
        table.count_of_remaining_tiles = max(1, 70 - step * 4)
        builder = player.ai.hand_builder
        counts = TilesConverter.to_34_array(hand)
        shanten, pairs = builder.calculate_shanten_and_decide_hand_structure(counts)
        waits, _ = builder.calculate_waits(counts, counts, use_chiitoitsu=pairs)
        ukeire = builder.count_tiles(waits, counts)
        player.ai.shanten = shanten
        player.ai.waiting = waits
        player.ai.ukeire = ukeire
        player.in_tempai = shanten == 0
        player.ai.open_hand_handler.determine_strategy(player.tiles[:] + ([offered] if offered is not None else []), meld_tile=offered)
        strategy = player.ai.open_hand_handler.current_strategy
        name = NAMES[strategy.type] if strategy else None
        suit = [is_man,is_pin,is_sou].index(strategy.chosen_suit) if name in ["honitsu","chinitsu"] else None
        fixtures.append({"name":f"strategy-{index}-{step}", "origin":origin, "request":{"table":{
            "seat":0,"dealer":dealer,"roundIndex":round_index,"tilesRemaining":table.count_of_remaining_tiles,
            "hand":hand,"doraIndicators":[indicator//4],"doraIndicatorTiles":[indicator],"players":public},
            "offeredTile":offered,"offeredBy":3 if offered is not None else None,"context":{"handState":{"shanten":shanten,"waits":waits,"ukeire":ukeire}},
            "legalActions":[{"type":"pass"}]}, "expected":{"strategy":name,"suit":suit}})
version = subprocess.check_output(["git","-C",str(reference),"rev-parse","HEAD"],text=True).strip()
header = json.dumps({"upstreamCommit":version,"seed":SEED,"shapes":len(shapes)},indent=2)
rows = ",\n".join("    " + json.dumps(f,separators=(",",":")) for f in fixtures)
Path(sys.argv[2]).write_text(header[:-2]+',\n  "fixtures": [\n'+rows+'\n  ]\n}\n')
print(f"Wrote {len(fixtures)} strategy oracles from {len(shapes)} upstream shapes")
