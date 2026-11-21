"""Adapt actual upstream chi/pon test opportunities into legal snapshot oracles.

Usage: python scripts/generate_upstream_call_reference.py ../tenhou-python-bot tests/upstream-call-reference.json
Requires pytest and mahjong==1.2.0.dev7. Four fresh public allocations per shape;
these are adapted unit-test opportunities, not replay or history ingestion.
"""
import contextlib
import copy
import inspect
import io
import itertools
import json
import random
import subprocess
import sys
from pathlib import Path

sys.dont_write_bytecode = True
reference = Path(sys.argv[1]).resolve()
sys.path.insert(0, str(reference / "project"))
import pytest
from game.player import Player
from game.table import Table
from game.ai.strategies.tanyao import TanyaoStrategy
from game.ai.strategies.yakuhai import YakuhaiStrategy
from game.ai.strategies.honitsu import HonitsuStrategy
from game.ai.strategies.chinitsu import ChinitsuStrategy
from game.ai.strategies.formal_tempai import FormalTempaiStrategy
from game.ai.strategies.common_open_tempai import CommonOpenTempaiStrategy
from mahjong.tile import TilesConverter
from mahjong.utils import is_man, is_pin, is_sou
from utils.decisions_logger import MeldPrint
from utils.settings_handler import settings

settings.PRINT_LOGS = False
SEED = 20261130
rng = random.Random(SEED)
CLASSES = {0:YakuhaiStrategy, 1:HonitsuStrategy, 2:TanyaoStrategy, 3:FormalTempaiStrategy,
           4:ChinitsuStrategy, 6:CommonOpenTempaiStrategy}
NAMES = {0:"yakuhai",1:"honitsu",2:"tanyao",3:"formal_tenpai",4:"chinitsu",6:"open_tenpai"}
SUITS = [is_man,is_pin,is_sou]
original = Player.try_to_call_meld
shapes = {}


def capture(self, tile, left):
    frame = next((f for f in inspect.stack() if f.function.startswith("test_")), None)
    strategy = self.ai.open_hand_handler.current_strategy
    shape = {"closed":[t//4 for t in self.closed_hand],
        "melds":[(m.type,[t//4 for t in m.tiles],m.opened) for m in self.melds],
        "offered":tile//4,"left":left,"strategy":strategy.type if strategy else None,
        "suit":SUITS.index(strategy.chosen_suit) if strategy and strategy.type in [1,4] and strategy.chosen_suit else None,
        "indicators":[t//4 for t in self.table.dora_indicators], "dealer":self.dealer_seat,
        "openTanyao":self.table.has_open_tanyao,"red":self.table.has_aka_dora}
    key = json.dumps(shape,sort_keys=True)
    shapes.setdefault(key,{"origin":f"{Path(frame.filename).stem}:{frame.function}:{frame.lineno}",**shape})
    return original(self,tile,left)


source_output = io.StringIO()
Player.try_to_call_meld = capture
try:
    with contextlib.redirect_stdout(source_output), contextlib.redirect_stderr(source_output):
        status = pytest.main(["-q","-p","no:cacheprovider",str(reference/"project/game/ai/strategies/tests"),
                             str(reference/"project/game/ai/tests/test_kan.py")])
finally:
    Player.try_to_call_meld = original
if status != 0:
    raise RuntimeError(f"Upstream tests failed ({status}):\n{source_output.getvalue()}")
fixtures = []
skipped = []
oracle_errors = []
for index, shape in enumerate(shapes.values()):
    full = [t for _,ts,_ in shape["melds"] for t in ts] + shape["closed"] + [shape["offered"]] + shape["indicators"]
    if any(full.count(t) > 4 for t in range(34)) or len(shape["closed"]) % 3 != 1:
        skipped.append({"origin":shape["origin"],"reason":"unallocatable upstream shape"})
        continue
    for stage,step in enumerate([3,8,13,16]):
        used = [0]*34
        def allocate(ts):
            tiles = []
            for t in ts:
                tiles.append(t*4+used[t])
                used[t] += 1
            return tiles
        melds = []
        for kind,ts,opened in shape["melds"]:
            copies = allocate(ts)
            melds.append({"kind":kind if kind in ["chi","pon"] else "shominkan" if kind=="shouminkan" else "daiminkan" if opened else "ankan",
                "tiles":copies,"calledTile":copies[0],"from":3} if opened else {"kind":"ankan","tiles":copies})
        hand = allocate(shape["closed"])
        offered = allocate([shape["offered"]])[0]
        indicators = allocate(shape["indicators"])
        pool = [t for t in range(136) if t%4 >= used[t//4]]
        rng.shuffle(pool)
        table = Table()
        table.dealer_seat = shape["dealer"]
        table.round_wind_number = 7 if stage==3 else 0
        scores = [180,300,260,260] if stage==3 and index%2 else [250]*4
        table.set_players_scores(scores)
        table.has_open_tanyao = shape["openTanyao"]
        table.has_aka_dora = shape["red"]
        public = [{"score":scores[s]*100,"initialSeat":s,"discards":[]} for s in range(4)]
        for seat,p in enumerate(table.players):
            p.dealer_seat = shape["dealer"]
            p.first_seat = seat
        for tile in indicators:
            table.add_dora_indicator(tile)
        player = table.player
        player.init_hand(sorted(hand + [t for m in melds for t in m["tiles"]]))
        for m in melds:
            source_kind = "kan" if m["kind"] in ["ankan","daiminkan"] else "shouminkan" if m["kind"]=="shominkan" else m["kind"]
            player.melds.append(MeldPrint(meld_type=source_kind,tiles=m["tiles"],opened=m["kind"]!="ankan",
                called_tile=m.get("calledTile"),who=0,from_who=m.get("from")))
            for tile in m["tiles"]:
                table._add_revealed_tile(tile)
        public[0]["melds"] = melds
        for turn in range(step*4):
            seat = turn%4
            declare = stage==1 and index%2==1 and seat==2 and turn//4==3
            tile = pool.pop()
            if declare:
                table.players[seat].in_riichi = True
                public[seat].update(riichi=True,riichiTurn=turn)
            table.add_discarded_tile(seat,tile,False)
            if declare:
                table.players[seat].discards[-1].riichi_discard = True
                table.players[seat].riichi_tile_136 = tile
            public[seat]["discards"].append({"tile":tile,"tsumogiri":False,"riichi":declare,"turn":turn})
        source_seat = 3 if shape["left"] else 1
        table.add_discarded_tile(source_seat,offered,False)
        public[source_seat]["discards"].append({"tile":offered,"tsumogiri":False,"turn":step*4+source_seat})
        table.count_of_remaining_tiles = max(1,70-step*4)
        table.meld_was_called = bool(melds)
        builder = player.ai.hand_builder
        counts = TilesConverter.to_34_array(hand)
        shanten,pairs = builder.calculate_shanten_and_decide_hand_structure(counts)
        waits,_ = builder.calculate_waits(counts,TilesConverter.to_34_array(player.tiles),use_chiitoitsu=pairs)
        ukeire = builder.count_tiles(waits,counts)
        player.ai.shanten,player.ai.waiting,player.ai.ukeire = shanten,waits,ukeire
        player.in_tempai = shanten==0
        context = {"handState":{"shanten":shanten,"waits":waits,"ukeire":ukeire}}
        if shape["strategy"] is not None:
            strategy = CLASSES[shape["strategy"]](shape["strategy"],player)
            strategy.should_activate_strategy(player.tiles)
            if strategy.type in [1,4]:
                strategy.chosen_suit = SUITS[shape["suit"]]
            strategy.not_suitable_tiles = [t for t in range(34) if not strategy.is_tile_suitable(t*4)]
            player.ai.open_hand_handler.current_strategy = strategy
            context.update(strategy=NAMES[strategy.type],suit=shape["suit"])
        legal = [{"type":"pass"}]
        ty = offered//4
        patterns = []
        if sum(t//4==ty for t in hand)>=2:
            patterns.append(("pon",[ty,ty]))
        if source_seat==3 and ty<27:
            for start in range(max(ty//9*9,ty-2),min(ty//9*9+6,ty)+1):
                patterns.append(("chi",[t for t in range(start,start+3) if t!=ty]))
        for kind,needed in patterns:
            combos = itertools.combinations([t for t in hand if t//4==needed[0]],2) if kind=="pon" else itertools.product(*[[t for t in hand if t//4==n] for n in needed])
            for copies in combos:
                legal.append({"type":"meld","meld":{"kind":kind,"tiles":sorted([*copies,offered]),"calledTile":offered,"from":source_seat}})
        if len(legal)==1:
            continue
        for seat in range(1,4):
            public[seat]["safeTileTypes"] = table.players[seat].all_safe_tiles
        name = f"upstream-call-{index}-{step}"
        try:
            meld,choice = player.try_to_call_meld(offered,shape["left"])
        except AssertionError as error:
            oracle_errors.append({"name":name,"origin":shape["origin"],"error":str(error)})
            continue
        strategy = player.ai.open_hand_handler.current_strategy
        plan = NAMES[strategy.type] if strategy else None
        suit = SUITS.index(strategy.chosen_suit) if strategy and strategy.type in [1,4] else None
        action = {"type":"meld","meld":{"kind":meld.type,"tiles":meld.tiles,"calledTile":offered,"from":source_seat}} if meld else {"type":"pass"}
        assert action in legal,(name,action)
        expected = {"action":action,"strategy":plan,"suit":suit,"plannedDiscard":choice.tile_to_discard_136 if choice else None,
            "shanten":choice.shanten if choice else None,"ukeire":choice.ukeire if choice else None}
        fixture = {"name":name,"origin":shape["origin"],"request":{"table":{"seat":0,"dealer":shape["dealer"],
            "roundIndex":table.round_wind_number,"tilesRemaining":table.count_of_remaining_tiles,"hand":sorted(hand),
            "doraIndicators":shape["indicators"],"doraIndicatorTiles":indicators,"players":public,"meldWasCalled":bool(melds),
            "rules":{"openTanyao":shape["openTanyao"],"redFives":[16,52,88] if shape["red"] else []}},
            "offeredTile":offered,"offeredBy":source_seat,"context":context,"legalActions":legal},"expected":expected}
        if meld:
            post = copy.deepcopy(fixture["request"]["table"])
            post["hand"] = [t for t in hand if t not in meld.tiles]
            post["players"][0]["melds"].append(action["meld"])
            post["meldWasCalled"] = True
            def kuikae(tile):
                t,call = tile//4,offered//4
                mt = sorted(t//4 for t in meld.tiles)
                return t==call or meld.type=="chi" and t//9==call//9 and (call==mt[0] and t==call+3 or call==mt[2] and t==call-3)
            post_legal = [{"type":"discard","tile":t,"riichi":False} for t in post["hand"] if not kuikae(t)]
            expected["postCallAction"] = {"type":"discard","tile":choice.tile_to_discard_136,"riichi":False}
            assert expected["postCallAction"] in post_legal
            fixture["postCall"] = {"table":post,"legalActions":post_legal}
        fixtures.append(fixture)
version = subprocess.check_output(["git","-C",str(reference),"rev-parse","HEAD"],text=True).strip()
header = json.dumps({"upstreamCommit":version,"seed":SEED,"shapes":len(shapes),"skipped":skipped,"oracleErrors":oracle_errors},indent=2)
rows = ",\n".join("    "+json.dumps(f,separators=(",",":")) for f in fixtures)
Path(sys.argv[2]).write_text(header[:-2]+',\n  "fixtures": [\n'+rows+'\n  ]\n}\n')
print(f"Wrote {len(fixtures)} calls from {len(shapes)} upstream opportunities; {len(skipped)} unallocatable shapes, {len(oracle_errors)} upstream errors")
