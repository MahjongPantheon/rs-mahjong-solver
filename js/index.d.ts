/** Physical tile copy 0..135. Tile types are floor(tile / 4). */
export type Tile = number;
export type MeldKind = 'chi' | 'pon' | 'ankan' | 'daiminkan' | 'shominkan';
export interface Meld { kind: MeldKind; tiles: Tile[]; calledTile?: Tile; from?: number }
export interface Discard { tile: Tile; tsumogiri?: boolean; riichi?: boolean; turn?: number }
export interface Player { score: number; initialSeat: number; discards?: Discard[]; melds?: Meld[]; riichi?: boolean; ippatsu?: boolean; riichiTurn?: number; safeTileTypes?: number[] }
export interface Rules { openTanyao?: boolean; redFives?: Tile[]; lastRound?: number }
export interface TableState {
  seat: number; dealer: number; roundIndex: number; honba?: number; riichiSticks?: number;
  tilesRemaining: number; hand: Tile[]; drawnTile?: Tile;
  /** Zero-based TYPES, unlike physical tile IDs in hand/melds/discards. */
  doraIndicators?: number[];
  /** Optional physical indicators in the same order, for visible red-five accounting. */
  doraIndicatorTiles?: Tile[];
  players: [Player, Player, Player, Player]; rules?: Rules; meldWasCalled?: boolean;
}
export type Action = { type: 'discard'; tile: Tile; riichi?: boolean } | { type: 'meld'; meld: Meld } | { type: 'ron' | 'tsumo' | 'abort' | 'pass' | 'confirm' };
export type Strategy = 'tanyao' | 'yakuhai' | 'honitsu' | 'chinitsu' | 'formal_tenpai' | 'open_tenpai';
/** Previous discard assessment: waits are zero-based types; ukeire is live tile count. */
export interface HandState { shanten: number; waits: number[]; ukeire: number }
/** Pass returned context back per player; reset at every new deal. No internal state is retained. */
export interface PolicyContext { handState?: HandState | null; strategy?: Strategy | null; suit?: number | null; plannedDiscard?: Tile | null }
export interface Request { table: TableState; legalActions: Action[]; context?: PolicyContext; offeredTile?: Tile; offeredBy?: number }
export interface DiscardCandidate { tile: Tile; shanten: number; waits: number[]; ukeire: number; secondUkeire: number; secondCost: number; averageSecondLevelWaits: number; averageSecondLevelCost: number; value: number; danger: [number,number,number,number]; dangerBorder: [number,number,number,number]; withRiichi: boolean; expectedValue: number; furiten: boolean }
export interface Decision { action: Action; context: PolicyContext; reason: string; candidates: DiscardCandidate[] }
/** Synchronous, deterministic, does not mutate input. Throws Error for invalid input. */
export function decide(request: Request): Decision;
export function decideJson(request: string): string;

export interface NjordMeld { type: MeldKind; tileIds: Tile[]; takenId?: Tile; takenFrom?: number }
export interface NjordSnapshot {
  players: number[]; hand: Tile[]; drawnTile?: { player: number; tile: Tile };
  currentRound: number; honbaCount: number; riichiCount: number; tilesRemaining: number;
  scores: Record<number,number>; discards: Record<number,Tile[]>; melds: Record<number,NjordMeld[]>;
  riichi: Record<number,number>;
  /** One-based dora values, as returned by Njord getIndicators(). */
  indicators: number[];
}
export interface NjordStatus { takenTile?: Tile; discardedTile?: Tile; canTsumo?: boolean; canAbort?: boolean; canRon?: boolean; canKan?: boolean; canRiichi?: boolean | Record<number,number[]>; canChi?: boolean | number[][]; canPon?: boolean | number[][]; canAnkan?: boolean | number[][]; canShominkan?: boolean | [number[],number][]; meld?: NjordMeld; player?: number }
export interface NjordRequest { type: string; player?: number; meld?: NjordMeld; status?: NjordStatus }
export interface AdapterOptions { context?: PolicyContext; rules?: Rules; publicPlayers?: Record<number,Partial<Player>>; doraIndicatorTiles?: Tile[] }
/** Snapshot must already reflect the draw/meld being answered. Rich history improves defense. */
export function fromNjord(snapshot: NjordSnapshot, request: NjordRequest, playerId: number, options?: AdapterOptions): Request;
export type NjordReaction = { type: 'discardTile'; player: number; tile: Tile; riichi?: boolean } | { type: 'declareMeld'; player: number; meld: NjordMeld } | { type: 'declareRon' | 'declareTsumo' | 'declareKyushukyuhai' | 'pass' | 'confirm'; player: number };
export function toNjordReaction(decision: Decision, player: number, playerIds?: number[]): NjordReaction;
