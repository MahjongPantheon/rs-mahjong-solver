"""Generate chi/pon policy oracles, with legal physical alternatives from snapshots.

Usage: python scripts/generate_call_reference.py ../tenhou-python-bot tests/call-reference.json
Requires mahjong==1.2.0.dev7. Python remains development-only.
"""
import copy
import itertools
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
from game.ai.strategies.main import BaseStrategy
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
SEED = 20261126
rng = random.Random(SEED)
CLASSES = {"tanyao": TanyaoStrategy, "yakuhai": YakuhaiStrategy, "honitsu": HonitsuStrategy,
           "chinitsu": ChinitsuStrategy, "formal_tenpai": FormalTempaiStrategy, "open_tenpai": CommonOpenTempaiStrategy}
IDS = {"tanyao": 2, "yakuhai": 0, "honitsu": 1, "chinitsu": 4, "formal_tenpai": 3, "open_tenpai": 6}
NAMES = {v: k for k, v in IDS.items()}


def types(text):
    return ["mpsz".index(s) * 9 + int(n) - 1
            for ranks, s in re.findall(r"([1-9]+)([mpsz])", text) for n in ranks]


def allocate(tile_types):
    counts = [0] * 34
    result = []
    for t in tile_types:
        if counts[t] == 4:
            return None
        result.append(t * 4 + counts[t])
        counts[t] += 1
    return result


# Full pre-call hand includes fixed melds. Shapes come from upstream regressions;
# all physical copies are allocated afresh rather than duplicating test IDs.
shapes = [
    ("sanshoku", "13999m12899p123s", "3p", [], None, "8m"),
    ("honroutou", "11999m99p112s333z", "9p", [], None, "7z"),
    ("sandoko", "222m222899p2278s", "2s", [], None, "1m"),
    ("atodzuke-bad", "23789m99p3s33444z", "9p", [], None, "7z"),
    ("no-yaku", "23499m55p112s333z", "9m", [], None, "7z"),
    ("yakuhai-shanten", "34468m678p123s66z", "7m", [], None, "3m"),
    ("yakuhai-pair", "44556m366789s77z", "7z", [], None, "5s"),
    ("tanyao-high", "236m247p2488s123z", "3s", [], None, "1m"),
    ("tanyao-poor", "269m247p2488s123z", "3s", [], None, "1m"),
    ("tanyao-same", "2257m68p3456899s", "2m", [], None, "1m"),
    ("tanyao-good-one", "3488m1345p34578s", "5s", [], None, "2p"),
    ("tanyao-two", "34788m135p34578s", "6s", [], None, "2p"),
    ("kuikae-allowed", "234678m3335p135s", "4s", [("chi", "234m")], "tanyao", "2p"),
    ("kuikae-blocked", "234678m3335p123s", "4s", [("chi", "234m")], "tanyao", "2p"),
    ("kuikae-pon", "234678m3335p144s", "4s", [("chi", "234m")], "tanyao", "2p"),
    ("kuikae-suit", "234678m3335p237s", "4s", [("chi", "234m")], "tanyao", "2p"),
    ("kuikae-multiple", "234m33359p23456s", "4s", [("chi", "234m")], "tanyao", "2p"),
    ("kuikae-edge", "234m3335p123456s", "4s", [("chi", "234m")], "tanyao", "2p"),
    ("kuikae-ambiguous", "234m3335p123345s", "4s", [("chi", "234m")], "tanyao", "2p"),
    ("chinitsu-same", "1134556999m3p78s", "1m", [("chi", "345m")], "chinitsu", "7z"),
    ("chinitsu-agari", "11123455589m22p", "7m", [("chi", "234m")], "chinitsu", "7z"),
    ("honitsu-same", "113456m78s33344z", "3z", [("chi", "345m")], "honitsu", "7z"),
]
shapes += [
    ("yakuhai-no-second-pair", "59m12789p1235s11z", "3p", [], None, "7p"),
    ("yakuhai-second-pair", "59m12788p1235s11z", "3p", [], None, "7p"),
    ("yakuhai-closed-pon", "46m4679p1348s666z", "2s", [], None, "5z"),
    ("yakuhai-atodzuke-run", "111445m56p567s77z", "6m", [("pon", "111m")], "yakuhai", "9m"),
    ("yakuhai-atodzuke-pon", "111445m56p567s77z", "4m", [("pon", "111m")], "yakuhai", "9m"),
    ("yakuhai-atodzuke-good", "111445m56p567s77z", "7p", [("pon", "111m")], "yakuhai", "9m"),
    ("honitsu-honor-pair", "34556778m3p78s77z", "7z", [("chi", "345m")], "honitsu", "7z"),
    ("honitsu-suited-pair", "1134556m3p78s777z", "1m", [("chi", "345m")], "honitsu", "7z"),
]
for index in range(48):
    plan = [None, "tanyao", "yakuhai", "honitsu", "chinitsu", "formal_tenpai"][index % 6]
    opened = index % 4 >= 2
    while True:
        suited = [0] if plan in ["honitsu", "chinitsu"] else [0, 9, 18]
        def run(size):
            low = rng.randrange(1, 8 - size + 1) if plan == "tanyao" else rng.randrange(10 - size)
            return [rng.choice(suited) + low + d for d in range(size)]
        pair = 32 if plan in ["yakuhai", "honitsu"] else rng.choice(suited) + rng.randrange(1, 8)
        concealed = []
        for _ in range(1 if opened else 2):
            concealed += run(3)
        concealed += [pair, pair] + run(2) + run(2) + [rng.randrange(34)]
        meld = [("pon", "555z")] if plan == "yakuhai" and opened else [("chi", "234m")] if opened else []
        fixed = [t for _, text in meld for t in types(text)]
        offer = pair if index % 3 == 0 else concealed[-2] + 1 if concealed[-2] < 27 and concealed[-2] % 9 < 8 else pair
        combined = fixed + concealed
        if allocate(combined + [offer]) is not None:
            shapes.append((f"structured-{index}", combined, [offer], meld, plan if opened else None, "1m" if plan == "tanyao" else "7z"))
            break

fixtures = []
for index, (name, full_text, offered_text, fixed, retained, indicator_text) in enumerate(shapes):
    full = types(full_text) if isinstance(full_text, str) else full_text[:]
    offered_type = types(offered_text)[0] if isinstance(offered_text, str) else offered_text[0]
    fixed_types = [types(text) for _, text in fixed]
    closed = full[:]
    for t in itertools.chain.from_iterable(fixed_types):
        closed.remove(t)
    physical = allocate(list(itertools.chain.from_iterable(fixed_types)) + closed + [offered_type])
    assert physical is not None and len(full) == 13, name
    for stage, step in enumerate([3, 8, 13, 16]):
        offset = 0
        melds = []
        for (kind, _), mt in zip(fixed, fixed_types):
            copies = physical[offset:offset + len(mt)]
            offset += len(mt)
            melds.append({"kind": kind, "tiles": copies, "calledTile": copies[0], "from": 3})
        hand = sorted(physical[offset:-1])
        offered = physical[-1]
        pool = [t for t in range(136) if t not in physical]
        rng.shuffle(pool)
        indicator_type = types(indicator_text)[0]
        indicator = next(t for t in pool if t // 4 == indicator_type)
        pool.remove(indicator)
        dealer = index % 4
        round_index = 7 if stage == 3 else 0
        scores = [180, 300, 260, 260] if stage == 3 and index % 2 else [250] * 4
        table = Table()
        table.init_round(round_index, 0, 0, indicator, dealer, scores)
        player = table.player
        player.init_hand(sorted(physical[:-1]))
        public = [{"score": scores[s] * 100, "initialSeat": s, "discards": []} for s in range(4)]
        for seat, p in enumerate(table.players):
            p.first_seat = seat
        for m in melds:
            player.melds.append(MeldPrint(meld_type=m["kind"], tiles=m["tiles"], opened=True,
                                         called_tile=m["calledTile"], who=0, from_who=3))
            for tile in m["tiles"]:
                table._add_revealed_tile(tile)
        public[0]["melds"] = melds
        for turn in range(step * 4):
            seat = turn % 4
            declare = stage == 1 and index % 2 == 1 and seat == 2 and turn // 4 == 3
            tile = pool.pop()
            if declare:
                table.players[seat].in_riichi = True
                public[seat].update(riichi=True, riichiTurn=turn)
            table.add_discarded_tile(seat, tile, False)
            if declare:
                table.players[seat].discards[-1].riichi_discard = True
                table.players[seat].riichi_tile_136 = tile
            public[seat]["discards"].append({"tile": tile, "tsumogiri": False, "riichi": declare, "turn": turn})
        from_seat = 1 if index % 4 == 2 else 3
        table.add_discarded_tile(from_seat, offered, False)
        public[from_seat]["discards"].append({"tile": offered, "tsumogiri": False, "turn": step * 4 + from_seat})
        table.count_of_remaining_tiles = max(1, 70 - step * 4)
        table.meld_was_called = bool(melds)
        builder = player.ai.hand_builder
        shanten, pairs = builder.calculate_shanten_and_decide_hand_structure(TilesConverter.to_34_array(hand))
        waiting, _ = builder.calculate_waits(TilesConverter.to_34_array(hand), TilesConverter.to_34_array(player.tiles), use_chiitoitsu=pairs)
        ukeire = builder.count_tiles(waiting, TilesConverter.to_34_array(hand))
        player.ai.shanten = shanten
        player.ai.waiting = waiting
        player.ai.ukeire = ukeire
        player.in_tempai = shanten == 0
        context = {"handState": {"shanten": shanten, "waits": waiting, "ukeire": ukeire}}
        if retained:
            strategy = CLASSES[retained](IDS[retained], player)
            strategy.should_activate_strategy(player.tiles)
            if retained in ["honitsu", "chinitsu"]:
                strategy.chosen_suit = is_man
            strategy.not_suitable_tiles = [t for t in range(34) if not strategy.is_tile_suitable(t * 4)]
            player.ai.open_hand_handler.current_strategy = strategy
            context.update(strategy=retained, suit=0 if retained in ["honitsu", "chinitsu"] else None)
        legal = [{"type": "pass"}]
        patterns = []
        if sum(t // 4 == offered_type for t in hand) >= 2:
            patterns.append(("pon", [offered_type, offered_type]))
        if from_seat == 3 and offered_type < 27:
            for start in range(max(offered_type // 9 * 9, offered_type - 2), min(offered_type // 9 * 9 + 6, offered_type) + 1):
                patterns.append(("chi", [t for t in range(start, start + 3) if t != offered_type]))
        for kind, needed in patterns:
            combos = itertools.combinations([t for t in hand if t // 4 == needed[0]], 2) if kind == "pon" else itertools.product(*[[t for t in hand if t // 4 == n] for n in needed])
            for copies in combos:
                legal.append({"type": "meld", "meld": {"kind": kind, "tiles": sorted([*copies, offered]), "calledTile": offered, "from": from_seat}})
        if len(legal) == 1:
            # Absence of a legal chi/pon is a generation constraint, not a policy filter.
            continue
        for seat in range(1, 4):
            public[seat]["safeTileTypes"] = table.players[seat].all_safe_tiles
        meld, choice = player.try_to_call_meld(offered, from_seat == 3)
        strategy = player.ai.open_hand_handler.current_strategy
        strategy_name = NAMES[strategy.type] if strategy else None
        suit = [is_man, is_pin, is_sou].index(strategy.chosen_suit) if strategy_name in ["honitsu", "chinitsu"] else None
        action = {"type": "meld", "meld": {"kind": meld.type, "tiles": meld.tiles, "calledTile": offered, "from": from_seat}} if meld else {"type": "pass"}
        assert action in legal, (name, action, legal)
        expected = {"action": action, "strategy": strategy_name, "suit": suit, "plannedDiscard": choice.tile_to_discard_136 if choice else None,
                    "shanten": choice.shanten if choice else None, "ukeire": choice.ukeire if choice else None}
        fixture = {"name": f"call-{name}-{step}", "request": {"table": {"seat": 0, "dealer": dealer,
            "roundIndex": round_index, "tilesRemaining": table.count_of_remaining_tiles, "hand": hand,
            "doraIndicators": [indicator_type], "doraIndicatorTiles": [indicator], "players": public,
            "meldWasCalled": table.meld_was_called}, "offeredTile": offered, "offeredBy": from_seat,
            "context": context, "legalActions": legal}, "expected": expected}
        if meld:
            post_table = copy.deepcopy(fixture["request"]["table"])
            post_table["hand"] = [t for t in hand if t not in meld.tiles]
            post_table["players"][0]["melds"].append(action["meld"])
            post_table["meldWasCalled"] = True
            def kuikae(tile):
                t = tile // 4
                call = offered // 4
                if t == call:
                    return True
                mt = sorted(t // 4 for t in meld.tiles)
                return meld.type == "chi" and t // 9 == call // 9 and (call == mt[0] and t == call + 3 or call == mt[2] and t == call - 3)
            post_legal = [{"type": "discard", "tile": t, "riichi": False} for t in post_table["hand"] if not kuikae(t)]
            post_action = {"type": "discard", "tile": choice.tile_to_discard_136, "riichi": False}
            assert post_action in post_legal, (name, post_action, post_legal)
            fixture["postCall"] = {"table": post_table, "legalActions": post_legal}
            expected["postCallAction"] = post_action
        fixtures.append(fixture)
version = subprocess.check_output(["git", "-C", str(reference), "rev-parse", "HEAD"], text=True).strip()
header = json.dumps({"upstreamCommit": version, "seed": SEED}, indent=2)
rows = ",\n".join("    " + json.dumps(f, separators=(",", ":")) for f in fixtures)
Path(sys.argv[2]).write_text(header[:-2] + ',\n  "fixtures": [\n' + rows + '\n  ]\n}\n')
print(f"Wrote {len(fixtures)} call decisions from {version}")
