"""Calculation-independent discard-ranking boundaries from upstream helpers.

Usage: python scripts/generate_ranking_reference.py ../tenhou-python-bot tests/ranking-reference.json tests/wide-reference.json
Candidate metrics are controlled inputs; these are component tests, not game snapshots.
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
from game.ai.discard import DiscardOption
from utils.decisions_logger import MeldPrint
from utils.settings_handler import settings

settings.PRINT_LOGS = False
SEED = 20261129
rng = random.Random(SEED)
corpus = json.loads(Path(sys.argv[3]).read_text())
sources = []
for f in corpus["fixtures"]:
    minimum = min(c["shanten"] for c in f["expected"]["raw"])
    cs = [c for c in f["expected"]["raw"] if c["shanten"] == minimum]
    if len(cs) >= 2:
        sources.append((f, cs))
fixtures = []
for index in range(96):
    source, raw = sources[index * 17 % len(sources)]
    t = source["request"]["table"]
    table = Table()
    table.init_round(t["roundIndex"], 0, 0, t["doraIndicatorTiles"][0], t["dealer"], [250] * 4)
    player = table.player
    melds = t["players"][0].get("melds", [])
    player.init_hand(sorted(t["hand"] + [tile for m in melds for tile in m["tiles"]]))
    for m in melds:
        player.melds.append(MeldPrint(meld_type=m["kind"], tiles=m["tiles"], opened=True, called_tile=m["calledTile"], who=0, from_who=3))
    options = []
    candidates = []
    for position, c in enumerate(raw):
        if index % 4 == 0:
            ukeire = 40
            second = [1000, 751, 750, 749, 990, 500][position % 6]
        elif index % 4 == 1:
            ukeire = [40, 32, 31, 39, 40, 30][position % 6]
            second = 1000
        elif index % 4 == 2:
            ukeire = rng.choice([53, 43, 42, 41])
            second = rng.choice([2000, 1500, 1499.5, 1400, 1125, 1124.5])
        else:
            ukeire = rng.randrange(12, 61)
            second = rng.randrange(200, 2001) / 2
        option = DiscardOption(player=player, tile_to_discard_136=c["tile"], shanten=c["shanten"], waiting=c["waits"], ukeire=ukeire)
        option.ukeire_second = second
        option.valuation = c["value"]
        options.append(option)
        candidates.append({"tile":c["tile"],"shanten":c["shanten"],"waits":c["waits"],"ukeire":ukeire,
            "secondUkeire":second,"secondCost":0,"averageSecondLevelWaits":0,"averageSecondLevelCost":0,
            "value":c["value"],"danger":[0]*4,"dangerBorder":[0]*4,"withRiichi":False,"expectedValue":0,"furiten":position%2==0})
    builder = player.ai.hand_builder
    builder.calculate_second_level_ukeire = lambda *args, **kwargs: None
    selected = builder._choose_best_discard_with_2_3_shanten(options, False) if options[0].shanten <= 3 else builder._choose_best_discard_with_4_or_more_shanten(options)
    fixtures.append({"name":f"ranking-{index}","table":t,"candidates":candidates,"expectedTile":selected.tile_to_discard_136})
version = subprocess.check_output(["git","-C",str(reference),"rev-parse","HEAD"],text=True).strip()
header = json.dumps({"upstreamCommit":version,"seed":SEED},indent=2)
rows = ",\n".join("    "+json.dumps(f,separators=(",",":")) for f in fixtures)
Path(sys.argv[2]).write_text(header[:-2]+',\n  "fixtures": [\n'+rows+'\n  ]\n}\n')
print(f"Wrote {len(fixtures)} calculation-independent ranking oracles")
