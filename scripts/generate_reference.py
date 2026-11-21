"""Generate an oracle corpus; Python is a development tool, never a bot dependency.

Usage: python scripts/generate_reference.py /path/to/tenhou-python-bot output.json
Requires the reference's mahjong==1.2.0.dev7 dependency.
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

settings.PRINT_LOGS = False

def tiles(notation):
    values = {"m": "", "p": "", "s": "", "z": ""}
    for numbers, suit in re.findall(r"([0-9]+)([mpsz])", notation):
        values[suit] += numbers
    return TilesConverter.string_to_136_array(man=values["m"], pin=values["p"], sou=values["s"], honors=values["z"], has_aka_dora=True)

hands = [
    "11134567s159p459m", "123456789m123p11z", "123m456m789p234s11z",
    "234456m345p234s22z", "1122334455667m1z", "123456m123p678s11z",
    "11134567s456p455m", "123456789p11223z",
]
rng = random.Random(20261121)
cases = [("reference-hand-"+str(i),tiles(s)) for i,s in enumerate(hands)]
cases += [("random-"+str(i),rng.sample(range(136),14)) for i in range(32)]
fixtures = []
for name, hand in cases:
    table=Table()
    indicator=next(t for t in reversed(range(136)) if t not in hand)
    table.init_round(0,0,0,indicator,1,[250]*4)
    table.count_of_remaining_tiles=60
    player=table.player
    player.init_hand(sorted(hand[:-1]))
    player.draw_tile(hand[-1])
    legal=[]
    raw,_=player.ai.hand_builder.find_discard_options()
    riichi_types={x.tile_to_discard_34 for x in raw if x.shanten==0}
    for tile in player.closed_hand:
        legal.append({"type":"discard","tile":tile,"riichi":False})
        if tile//4 in riichi_types: legal.append({"type":"discard","tile":tile,"riichi":True})
    request={"table":{
        "seat":0,"dealer":1,"roundIndex":0,"tilesRemaining":60,
        "hand":player.closed_hand[:],"drawnTile":hand[-1],
        "doraIndicators":[indicator//4],"players":[{"score":25000,"initialSeat":i} for i in range(4)],
    },"legalActions":legal}
    selected=player.ai.hand_builder.choose_tile_to_discard()
    fixtures.append({"name":name,"request":request,"expected":{"tileType":selected.tile_to_discard_34,"riichi":selected.with_riichi,"shanten":selected.shanten,"ukeire":selected.ukeire}})
version=subprocess.check_output(["git","-C",str(reference),"rev-parse","HEAD"],text=True).strip()
Path(sys.argv[2]).write_text(json.dumps({"upstreamCommit":version,"seed":20261121,"fixtures":fixtures},indent=2)+"\n")
print(f"Wrote {len(fixtures)} oracle decisions from {version}")
