"""Own-turn strategy regressions; no calculator substitution or history ingestion.

Usage: python scripts/generate_discard_strategy_reference.py ../tenhou-python-bot tests/discard-strategy-reference.json
Requires mahjong==1.2.0.dev7.
"""
import json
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
from game.ai.strategies.chinitsu import ChinitsuStrategy
from mahjong.utils import is_man
from utils.decisions_logger import MeldPrint
from utils.settings_handler import settings

settings.PRINT_LOGS = False


def types(text):
    return ["mpsz".index(s) * 9 + int(n) - 1 for ranks,s in re.findall(r"([1-9]+)([mpsz])",text) for n in ranks]


cases = [
    # Prefer a valid tanyao route over a live no-yaku branch, but allow
    # that branch when every 1s is already visible.
    ("tanyao-live-terminal", "234p", "234m345p23555s", "5s", "tanyao", "3s"),
    ("tanyao-dead-terminal", "234p", "234m345p23555s", "5s", "tanyao", "13s"),
    ("yakuhai-required-pair", "111m", "244m567p567s77z", "2m", "yakuhai", "4m"),
    ("chinitsu-unsuitable-pair", "789m", "111234678m11s", "1s", "chinitsu", None),
]
fixtures = []
for index,(name,meld_text,closed_text,draw_text,plan,exhausted_text) in enumerate(cases):
    counts = [0] * 34
    physical = []
    for t in types(meld_text) + types(closed_text):
        assert counts[t] < 4
        physical.append(t * 4 + counts[t])
        counts[t] += 1
    meld_tiles = physical[:3]
    hand = sorted(physical[3:])
    assert len(hand) == 11, (name,len(hand))
    drawn = max(t for t in hand if t // 4 == types(draw_text)[0])
    for step in [2,8,13]:
        pool = [t for t in range(136) if t not in physical]
        indicator = next(t for t in range(132,136) if t in pool)
        pool.remove(indicator)
        table = Table()
        table.init_round(0,0,0,indicator,1,[250]*4)
        player = table.player
        player.init_hand(sorted([t for t in hand if t != drawn] + meld_tiles))
        kind = "pon" if plan == "yakuhai" else "chi"
        player.melds.append(MeldPrint(meld_type=kind,tiles=meld_tiles,opened=True,called_tile=meld_tiles[0],who=0,from_who=3))
        for tile in meld_tiles:
            table._add_revealed_tile(tile)
        public = [{"score":25000,"initialSeat":s,"discards":[]} for s in range(4)]
        public[0]["melds"] = [{"kind":kind,"tiles":meld_tiles,"calledTile":meld_tiles[0],"from":3}]
        if exhausted_text:
            for ty in types(exhausted_text):
                for tile in [t for t in pool if t // 4 == ty]:
                    pool.remove(tile)
                    table.add_discarded_tile(1,tile,False)
                    public[1]["discards"].append({"tile":tile,"tsumogiri":False})
        for _ in range(step):
            tile = pool.pop()
            table.add_discarded_tile(0,tile,False)
            public[0]["discards"].append({"tile":tile,"tsumogiri":False})
        cls,ident = {"tanyao":(TanyaoStrategy,2),"yakuhai":(YakuhaiStrategy,0),"chinitsu":(ChinitsuStrategy,4)}[plan]
        strategy = cls(ident,player)
        strategy.should_activate_strategy(player.tiles)
        if plan == "chinitsu":
            strategy.chosen_suit = is_man
        strategy.not_suitable_tiles = [t for t in range(34) if not strategy.is_tile_suitable(t*4)]
        player.ai.open_hand_handler.current_strategy = strategy
        table.meld_was_called = True
        table.count_of_remaining_tiles = max(1,70-step*4)
        player.draw_tile(drawn)
        selected = player.ai.hand_builder.choose_tile_to_discard()
        fixtures.append({"name":f"discard-{name}-{step}","request":{"table":{
            "seat":0,"dealer":1,"roundIndex":0,"tilesRemaining":table.count_of_remaining_tiles,"hand":hand,"drawnTile":drawn,
            "doraIndicators":[33],"doraIndicatorTiles":[indicator],"players":public,"meldWasCalled":True},
            "context":{"strategy":plan,"suit":0 if plan=="chinitsu" else None},
            "legalActions":[{"type":"discard","tile":tile,"riichi":False} for tile in hand]},
            "expected":{"tileType":selected.tile_to_discard_34,"riichi":False,"shanten":selected.shanten,"ukeire":selected.ukeire,
                        "strategy":plan,"suit":0 if plan=="chinitsu" else None}})
version = subprocess.check_output(["git","-C",str(reference),"rev-parse","HEAD"],text=True).strip()
Path(sys.argv[2]).write_text(json.dumps({"upstreamCommit":version,"fixtures":fixtures},indent=2)+"\n")
print(f"Wrote {len(fixtures)} own-turn strategy regressions")
