"""Riichi checks at the reference's hypothetical-discard visibility boundary.

Usage: python scripts/generate_riichi_visibility_reference.py ../tenhou-python-bot tests/riichi-visibility-reference.json
Requires mahjong==1.2.0.dev7. Complete and partial walls are controls for walls
completed only by the proposed discard; tanki selection uses its own earlier snapshot.
"""
import json
import subprocess
import sys
from pathlib import Path

sys.dont_write_bytecode = True
reference = Path(sys.argv[1]).resolve()
sys.path.insert(0,str(reference / "project"))
from game.table import Table
from utils.settings_handler import settings

settings.PRINT_LOGS = False
fixtures = []
for suit in range(3):
    for shape,(wait,wall) in enumerate([(0,1),(0,2),(1,2),(2,1),(6,7),(7,6),(8,6),(8,7)]):
        for stage,step in enumerate([6,12,16]):
            for visibility in ["proposed-fourth","partial-wall","existing-wall"]:
                used = [0]*34
                def allocate(t):
                    tile = t*4+used[t]
                    used[t] += 1
                    assert used[t]<=4
                    return tile
                wait_type,wall_type = suit*9+wait,suit*9+wall
                discard_type = wall_type if visibility!="existing-wall" else suit*9+(8 if wait<4 else 0)
                other_suits = [s for s in range(3) if s!=suit]
                pairs = [other_suits[0]*9+t for t in [0,2,4]] + [other_suits[1]*9+t for t in [1,3,5]]
                hand = [allocate(t) for t in [wait_type,discard_type,*[t for t in pairs for _ in range(2)]]]
                indicator = allocate(33)
                dealer = 0 if shape%3==0 else 1
                table = Table()
                table.init_round(0,0,0,indicator,dealer,[250]*4)
                player = table.player
                player.init_hand(sorted(hand))
                public = [{"score":25000,"initialSeat":s,"discards":[]} for s in range(4)]
                for _ in range({"proposed-fourth":3,"partial-wall":2,"existing-wall":4}[visibility]):
                    tile = allocate(wall_type)
                    table.add_discarded_tile(1,tile,False)
                    public[1]["discards"].append({"tile":tile,"tsumogiri":False})
                # Keep the wait's suit out of our river, isolating kabe from suji.
                pool = [t for t in range(136) if t//36!=suit and t%4>=used[t//4]]
                for _ in range(step):
                    tile = pool.pop()
                    table.add_discarded_tile(0,tile,False)
                    public[0]["discards"].append({"tile":tile,"tsumogiri":False})
                table.count_of_remaining_tiles = max(5,70-step*4)
                raw,_ = player.ai.hand_builder.find_discard_options()
                player.ai.hand_builder.mark_tiles_riichi_decision(raw)
                selected = player.ai.hand_builder.choose_tile_to_discard()
                legal = [{"type":"discard","tile":t,"riichi":r} for t in hand
                         for r in ([False,True] if any(c.tile_to_discard_136==t and c.shanten==0 for c in raw) else [False])]
                fixtures.append({"name":f"riichi-visibility-{suit}-{shape}-{step}-{visibility}",
                    "request":{"table":{"seat":0,"dealer":dealer,"roundIndex":0,
                        "tilesRemaining":table.count_of_remaining_tiles,"hand":hand,"drawnTile":hand[1],
                        "doraIndicators":[33],"doraIndicatorTiles":[indicator],"players":public},"legalActions":legal},
                    "expected":{"tileType":selected.tile_to_discard_34,"riichi":selected.with_riichi,
                        "shanten":selected.shanten,"ukeire":selected.ukeire},
                    "riichiCandidates":[{"tile":c.tile_to_discard_136,"withRiichi":c.with_riichi} for c in raw if c.shanten==0]})
version = subprocess.check_output(["git","-C",str(reference),"rev-parse","HEAD"],text=True).strip()
header = json.dumps({"upstreamCommit":version},indent=2)
rows = ",\n".join("    "+json.dumps(f,separators=(",",":")) for f in fixtures)
Path(sys.argv[2]).write_text(header[:-2]+',\n  "fixtures": [\n'+rows+'\n  ]\n}\n')
print(f"Wrote {len(fixtures)} riichi visibility cases")
