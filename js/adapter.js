// Shared source: build.mjs adds the package's CommonJS or ESM exports.
function fromNjord(snapshot, request, playerId, options = {}) {
  const ids = snapshot.players;
  if (!Array.isArray(ids) || ids.length !== 4 || new Set(ids).size !== 4) throw new Error('Snapshot requires four distinct players');
  const seat = ids.indexOf(playerId);
  if (seat < 0) throw new Error('Player is not part of the snapshot');
  const actions = [];
  let offeredTile;
  let offeredBy;
  const kind = request.type;
  const status = request.status ?? {};
  const meld = (set) => ({ kind: set.type, tiles: [...set.tileIds], ...(set.takenId === undefined ? {} : { calledTile: set.takenId }), ...(set.takenFrom === undefined ? {} : { from: ids.indexOf(set.takenFrom) }) });
  const hand = [...snapshot.hand];
  if (kind === 'egress_tileTaken' && request.player !== playerId || kind === 'meldDeclared' && request.player !== playerId || kind === 'egress_tileDiscarded' && request.player === playerId) throw new Error('Request is not addressed to this player');
  if (kind === 'egress_tileTaken' || kind === 'meldDeclared') {
    if (kind === 'egress_tileTaken' && !hand.includes(status.takenTile)) throw new Error('Snapshot must include the requested draw');
    const called = kind === 'meldDeclared' ? request.meld ?? snapshot.melds[playerId]?.at(-1) : undefined;
    for (const tile of hand) {
      if (called?.takenId !== undefined) {
        const taken = Math.floor(called.takenId / 4);
        const type = Math.floor(tile / 4);
        const low = Math.min(...called.tileIds.map((id) => Math.floor(id / 4)));
        if (type === taken || called.type === 'chi' && Math.floor(type / 9) === Math.floor(taken / 9) && (taken === low && type === low + 3 || taken === low + 2 && type === low - 1)) continue;
      }
      actions.push({ type: 'discard', tile, riichi: false });
      if (kind === 'egress_tileTaken' && status.canRiichi && Object.hasOwn(status.canRiichi, tile)) actions.push({ type: 'discard', tile, riichi: true });
    }
    if (status.canTsumo) actions.push({ type: 'tsumo' });
    if (status.canAbort) actions.push({ type: 'abort' });
    for (const tiles of Array.isArray(status.canAnkan) ? status.canAnkan : []) actions.push({ type: 'meld', meld: { kind: 'ankan', tiles: [...tiles] } });
    for (const [, tile] of Array.isArray(status.canShominkan) ? status.canShominkan : []) {
      const pon = (snapshot.melds[playerId] ?? []).find((set) => set.type === 'pon' && Math.floor(set.tileIds[0] / 4) === Math.floor(tile / 4));
      if (!pon) throw new Error('Shominkan has no matching pon');
      actions.push({ type: 'meld', meld: { ...meld(pon), kind: 'shominkan', tiles: [...pon.tileIds, tile] } });
    }
  } else if (kind === 'egress_tileDiscarded' || kind === 'egress_ankanDeclared' || kind === 'egress_shominkanDeclared') {
    offeredTile = kind === 'egress_tileDiscarded' ? status.discardedTile : status.meld?.tileIds?.at(-1);
    offeredBy = ids.indexOf(kind === 'egress_tileDiscarded' ? request.player : status.player);
    if (offeredBy < 0 || offeredBy === seat) throw new Error('Invalid offering player');
    actions.push({ type: 'pass' });
    if (status.canRon) actions.push({ type: 'ron' });
    if (kind === 'egress_tileDiscarded') {
      for (const [name, choices] of [['chi', status.canChi], ['pon', status.canPon]]) {
        for (const owned of Array.isArray(choices) ? choices : []) actions.push({ type: 'meld', meld: { kind: name, tiles: [...owned, offeredTile], calledTile: offeredTile, from: offeredBy } });
      }
      if (status.canKan) {
        const owned = hand.filter((tile) => Math.floor(tile / 4) === Math.floor(offeredTile / 4));
        if (owned.length === 3) actions.push({ type: 'meld', meld: { kind: 'daiminkan', tiles: [...owned, offeredTile], calledTile: offeredTile, from: offeredBy } });
      }
    }
  } else if (kind === 'egress_endOfRoundConfirmation') actions.push({ type: 'confirm' });
  else throw new Error(`Unsupported Njord decision request: ${kind}`);
  const round = snapshot.currentRound;
  const table = {
    seat, dealer: round % 4, roundIndex: round,
    honba: snapshot.honbaCount, riichiSticks: snapshot.riichiCount,
    tilesRemaining: snapshot.tilesRemaining,
    hand, drawnTile: snapshot.drawnTile?.player === playerId ? snapshot.drawnTile.tile : undefined,
    // Despite the field name, Njord getIndicators() returns one-based DORA values.
    // Recover the actual public indicator before passing it to the policy/scorer.
    doraIndicatorTiles: options.doraIndicatorTiles ?? [],
    doraIndicators: (snapshot.indicators ?? []).map((tile) => {
      if (!Number.isInteger(tile) || tile < 1 || tile > 34) throw new Error('Invalid Njord dora value');
      const type = tile - 1;
      if (type < 27) return Math.floor(type / 9) * 9 + (type % 9 + 8) % 9;
      if (type < 31) return 27 + (type - 27 + 3) % 4;
      return 31 + (type - 31 + 2) % 3;
    }),
    players: ids.map((id, index) => ({
      score: snapshot.scores[id], initialSeat: index,
      melds: (snapshot.melds[id] ?? []).map(meld),
      discards: (snapshot.discards[id] ?? []).map((tile, position) => ({ tile, tsumogiri: false, riichi: snapshot.riichi[id] === position + 1 })),
      riichi: snapshot.riichi[id] !== undefined,
      ...(options.publicPlayers?.[id] ?? {}),
    })),
    meldWasCalled: ids.some((id) => (snapshot.melds[id] ?? []).length > 0),
    rules: { openTanyao: true, redFives: [19, 55, 91], lastRound: 7, ...options.rules },
  };
  if (!Number.isInteger(table.tilesRemaining)) throw new Error('Snapshot must include the authoritative live-wall count');
  return { table, legalActions: actions, context: options.context ?? {}, offeredTile, offeredBy };
}

function toNjordReaction(decision, player, playerIds) {
  const action = decision.action;
  switch (action.type) {
    case 'discard': return { type: 'discardTile', player, tile: action.tile, riichi: action.riichi };
    case 'meld': {
      const set = action.meld;
      const id = playerIds?.[set.from];
      if (set.from !== undefined && id === undefined) throw new Error('Player IDs are required to translate a called meld');
      return { type: 'declareMeld', player, meld: { type: set.kind, tileIds: [...set.tiles], ...(set.calledTile === undefined ? {} : { takenId: set.calledTile }), ...(id === undefined ? {} : { takenFrom: id }) } };
    }
    case 'ron': return { type: 'declareRon', player };
    case 'tsumo': return { type: 'declareTsumo', player };
    case 'abort': return { type: 'declareKyushukyuhai', player };
    case 'pass': return { type: 'pass', player };
    case 'confirm': return { type: 'confirm', player };
    default: throw new Error('Unknown bot action');
  }
}
