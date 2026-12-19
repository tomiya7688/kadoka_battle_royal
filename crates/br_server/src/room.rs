//! 試合のルーム管理（W4-6）。
//! 1 プロセスで複数ルーム（match.max_rooms）を持ち、参加者の割り当て・開始判定・ボット補充・
//! World の進行・終了後の破棄を行う。server.rs の `RoomHost` を実装し、tick・入力・スナップショットを受ける。

use std::collections::BTreeMap;
use std::fmt;

use br_core::match_state::MatchPhase;
use br_core::protocol::{
    self, Buttons, Input, InputFrame, JoinAck, PlayerState, QuantCircle, Snapshot, StormState,
    MAX_INPUT_FRAMES, MAX_NAME_CHARS, MAX_PLAYERS, POS_STEP_M,
};
use br_core::rng::DetRng;
use br_core::units::{TICK_HZ, TICK_SECONDS};
use br_core::weapons::WeaponKind;
use br_core::world::{PlayerInput, StormInfo, World};
use renet::ClientId;

use crate::config::MatchSection;
use crate::server::RoomHost;

/// 乱数の親の種（DetRng の初期値）。ルームの seed はここから順に取り出す。
const MASTER_SEED: u64 = 0x4B41_4442_5255_4E31;
/// 1 人あたりに溜めておく入力の上限件数（古いものから捨てる）。
const MAX_PENDING_FRAMES: usize = 16;
/// 入力が届かない tick に直前の入力を繰り返す上限（tick 数）。config の net.max_input_buffer の既定値と揃える。
const DEFAULT_MAX_INPUT_REPEAT: u32 = 5;
/// スナップショットの flags で「生存」を表すビット。
const FLAG_ALIVE: u8 = 1;
/// スナップショットの weapon で「武器なし」を表す値。
const WEAPON_NONE: u8 = 255;

/*
{
  "責務": { "JoinInfo": "参加が決まった時に返す、ルーム・プレイヤー・試合の seed" },
  "フィールド": {
    "room_id": "割り当てられたルームの番号",
    "player_id": "試合の中でのプレイヤー ID（人間は 0 から順に空いている番号）",
    "seed": "そのルームの試合の seed"
  }
}
*/
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct JoinInfo {
    /// ルームの番号。
    pub room_id: u32,
    /// 試合の中でのプレイヤー ID。
    pub player_id: u32,
    /// 試合の seed。
    pub seed: u64,
}

/*
{
  "責務": { "RoomError": "ルーム管理の操作が失敗した理由を表す" },
  "補足": ["Display は利用者向けの日本語の文にする"]
}
*/
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RoomError {
    /// 空いているルームが無く、新しいルームも開けない（満員）。
    Full,
    /// そのクライアントは既に参加している。
    AlreadyJoined,
    /// そのクライアントは参加していない。
    NotJoined,
    /// 試合が始まっていないので入力を受けられない。
    NotRunning,
    /// 入力の件数が 0 件。
    EmptyInput,
    /// 入力の件数が上限（MAX_INPUT_FRAMES）を超えている。
    TooManyFrames { count: usize },
    /// 表示名が空、または最大文字数を超えている。
    BadName,
}

impl fmt::Display for RoomError {
    /*
    {
      "責務": { "fmt": "失敗の理由を日本語の一文にする" },
      "引数": { "f": "書き込み先" },
      "戻り値": { "result": "書式化の成否" }
    }
    */
    /// 失敗の理由を日本語で書く。
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            RoomError::Full => write!(f, "満員です"),
            RoomError::AlreadyJoined => write!(f, "すでに参加しています"),
            RoomError::NotJoined => write!(f, "参加していません"),
            RoomError::NotRunning => write!(f, "試合がまだ始まっていません"),
            RoomError::EmptyInput => write!(f, "入力が空です"),
            RoomError::TooManyFrames { count } => {
                write!(f, "入力が多すぎます（{count} 件）")
            }
            RoomError::BadName => write!(f, "表示名が不正です"),
        }
    }
}

/*
{
  "責務": { "InputQueue": "1 人分の入力を seq 順に溜め、tick ごとに 1 件ずつ取り出す" },
  "フィールド": {
    "pending": "まだ使っていない入力（seq をキーにする）",
    "last_seq": "最後に使った seq。これ以下の seq は古いので捨てる",
    "last": "最後に使った入力（繰り返しに使う）",
    "repeats": "入力が無い tick に last を繰り返した回数"
  },
  "補足": ["HashMap を使わず BTreeMap にして、反復順を決める"]
}
*/
#[derive(Debug, Clone, Default)]
struct InputQueue {
    /// まだ使っていない入力（seq をキーにする）。
    pending: BTreeMap<u32, PlayerInput>,
    /// 最後に使った seq。
    last_seq: Option<u32>,
    /// 最後に使った入力。
    last: Option<PlayerInput>,
    /// 繰り返した回数。
    repeats: u32,
}

impl InputQueue {
    /*
    {
      "責務": { "push": "受け取った入力を溜める。古い seq と上限超えは捨てる" },
      "引数": { "seq": "入力の通し番号", "input": "変換済みの入力" },
      "副作用": { "状態": "pending に入る。上限を超えたら最も古い seq を捨てる" }
    }
    */
    /// 入力を溜める。
    fn push(&mut self, seq: u32, input: PlayerInput) {
        // 既に使った seq 以下は古いので捨てる
        if let Some(last) = self.last_seq {
            if seq <= last {
                return;
            }
        }
        self.pending.insert(seq, input);
        // 溜めすぎた分は古い順に捨てる（メモリの上限）
        while self.pending.len() > MAX_PENDING_FRAMES {
            self.pending.pop_first();
        }
    }

    /*
    {
      "責務": { "next": "今 tick の入力を 1 件取り出す" },
      "処理": [
        "pending があれば最も古い seq を使い、last と repeats を更新する",
        "無ければ last を repeats が max_repeat 未満の間だけ繰り返す",
        "繰り返しの上限を超えたら None（その人は World 側でボットの直前の判断になる）"
      ],
      "引数": { "max_repeat": "入力が無い tick に繰り返す上限（tick 数）" },
      "戻り値": { "input": "今 tick の入力。無ければ None" }
    }
    */
    /// 今 tick の入力を 1 件取り出す。
    fn next(&mut self, max_repeat: u32) -> Option<PlayerInput> {
        if let Some((seq, input)) = self.pending.pop_first() {
            self.last_seq = Some(seq);
            self.last = Some(input);
            self.repeats = 0;
            return Some(input);
        }
        let last = self.last?;
        if self.repeats < max_repeat {
            self.repeats += 1;
            Some(last)
        } else {
            None
        }
    }
}

/*
{
  "責務": { "Member": "ルームに参加している人間 1 人分の情報" },
  "フィールド": {
    "player_id": "試合の中でのプレイヤー ID",
    "queue": "その人の入力キュー"
  }
}
*/
#[derive(Debug, Clone, Default)]
struct Member {
    /// 試合の中でのプレイヤー ID。
    player_id: u32,
    /// 入力キュー。
    queue: InputQueue,
}

/*
{
  "責務": { "Room": "1 つの試合（待機中または進行中）の状態を持つ" },
  "フィールド": {
    "seed": "試合の seed",
    "members": "参加中の人間（クライアント ID の昇順）",
    "elapsed_s": "待機中に最初の参加から経過した秒数",
    "player_ids": "World に渡した全プレイヤー ID（人間とボット）",
    "world": "試合の World。開始前は None",
    "finished": "試合が終わった（次の tick で破棄する）"
  }
}
*/
struct Room {
    /// 試合の seed。
    seed: u64,
    /// 参加中の人間（クライアント ID の昇順）。
    members: BTreeMap<u64, Member>,
    /// 待機中に最初の参加から経過した秒数。
    elapsed_s: f32,
    /// World に渡した全プレイヤー ID（人間とボット）。
    player_ids: Vec<u32>,
    /// 試合の World。開始前は None。
    world: Option<World>,
    /// 試合が終わった（次の tick で破棄する）。
    finished: bool,
}

impl Room {
    /*
    {
      "責務": { "new": "待機中の空のルームを作る" },
      "引数": { "seed": "試合の seed" },
      "戻り値": { "room": "待機中のルーム" }
    }
    */
    /// 待機中の空のルームを作る。
    fn new(seed: u64) -> Self {
        Self {
            seed,
            members: BTreeMap::new(),
            elapsed_s: 0.0,
            player_ids: Vec::new(),
            world: None,
            finished: false,
        }
    }
}

/*
{
  "責務": { "RoomManager": "全ルームの参加・開始・tick・スナップショット・破棄を管理する" },
  "フィールド": {
    "match_cfg": "[match] 節の設定（人数・ルーム数・開始待ち・ボット補充）",
    "rooms": "ルームの一覧（ルーム番号の昇順）",
    "client_room": "クライアント ID からルーム番号への対応",
    "next_room_id": "次に作るルームの番号",
    "rng": "ルームの seed を決める乱数"
  },
  "補足": ["試合の終了は tick で検出し、次の tick の先頭でルームを破棄する（最後の状態を1回送れるように）"]
}
*/
pub struct RoomManager {
    /// [match] 節の設定。
    match_cfg: MatchSection,
    /// ルームの一覧（ルーム番号の昇順）。
    rooms: BTreeMap<u32, Room>,
    /// クライアント ID からルーム番号への対応。
    client_room: BTreeMap<u64, u32>,
    /// 次に作るルームの番号。
    next_room_id: u32,
    /// ルームの seed を決める乱数。
    rng: DetRng,
}

impl RoomManager {
    /*
    {
      "責務": { "new": "[match] 節の設定から、ルームを持たない管理者を作る" },
      "引数": { "match_cfg": "[match] 節の設定" },
      "戻り値": { "manager": "ルームを持たない RoomManager" },
      "副作用": { "なし": "ルームは参加者が来た時に作る" }
    }
    */
    /// [match] 節の設定から管理者を作る。
    pub fn new(match_cfg: &MatchSection) -> RoomManager {
        RoomManager {
            match_cfg: match_cfg.clone(),
            rooms: BTreeMap::new(),
            client_room: BTreeMap::new(),
            next_room_id: 1,
            rng: DetRng::from_seed(MASTER_SEED),
        }
    }

    /*
    {
      "責務": { "join": "クライアントを空きルームへ割り当てる" },
      "処理": [
        "既に参加していれば AlreadyJoined、表示名が不正なら BadName",
        "待機中で空きのあるルームの中で最も古いものへ入れる（無ければ max_rooms の範囲で新しく作る）",
        "プレイヤー ID は空いている最小の番号（0 から）を割り当てる"
      ],
      "引数": { "client_id": "クライアント ID", "name": "表示名" },
      "戻り値": { "info": "ルーム番号・プレイヤー ID・seed", "error": "満員などの失敗" },
      "副作用": { "状態": "ルームとクライアントの対応を作る" }
    }
    */
    /// クライアントを空きルームへ割り当てる。
    pub fn join(&mut self, client_id: u64, name: &str) -> Result<JoinInfo, RoomError> {
        if self.client_room.contains_key(&client_id) {
            return Err(RoomError::AlreadyJoined);
        }
        if name.trim().is_empty() || name.chars().count() > MAX_NAME_CHARS {
            return Err(RoomError::BadName);
        }
        let ppm = self.match_cfg.players_per_match;

        // 待機中で空きのある最も古いルーム。無ければ新しく作る
        let open = self
            .rooms
            .iter()
            .find(|(_, r)| r.world.is_none() && (r.members.len() as u32) < ppm)
            .map(|(id, _)| *id);
        let room_id = match open {
            Some(id) => id,
            None => {
                if self.rooms.len() as u32 >= self.match_cfg.max_rooms {
                    return Err(RoomError::Full);
                }
                let id = self.next_room_id;
                self.next_room_id = self.next_room_id.wrapping_add(1);
                let seed = self.next_seed();
                self.rooms.insert(id, Room::new(seed));
                id
            }
        };

        let room = self.rooms.get_mut(&room_id).ok_or(RoomError::Full)?;
        // 空いている最小のプレイヤー ID（人間は 0 から順に使う）
        let player_id = (0..ppm)
            .find(|id| !room.members.values().any(|m| m.player_id == *id))
            .ok_or(RoomError::Full)?;
        room.members.insert(
            client_id,
            Member {
                player_id,
                queue: InputQueue::default(),
            },
        );
        let seed = room.seed;
        self.client_room.insert(client_id, room_id);
        Ok(JoinInfo {
            room_id,
            player_id,
            seed,
        })
    }

    /*
    {
      "責務": { "leave": "切断されたクライアントを外す" },
      "処理": [
        "参加していなければ何もしない",
        "待機中は外すだけ。人間が 0 人になったルームは破棄する",
        "試合中は外すだけ。その選手は入力が無くなり World のボット判断で動く（脱落にはできない。下記の補足）",
        "試合中でも人間が 0 人になったルームは破棄する"
      ],
      "引数": { "client_id": "切断したクライアント ID" },
      "副作用": { "状態": "対応を消し、必要ならルームを破棄する" },
      "補足": ["World に脱落を指示する公開 API が無いため、試合中の切断は『脱落』ではなくボット化になる（後続で World に API を足す）"]
    }
    */
    /// 切断されたクライアントを外す。
    pub fn leave(&mut self, client_id: u64) {
        let Some(room_id) = self.client_room.remove(&client_id) else {
            return;
        };
        let Some(room) = self.rooms.get_mut(&room_id) else {
            return;
        };
        room.members.remove(&client_id);
        if room.members.is_empty() {
            self.discard_room(room_id);
        }
    }

    /*
    {
      "責務": { "submit_input": "人間の入力を検査して、その人の入力キューへ溜める" },
      "処理": [
        "参加していなければ NotJoined、試合が始まっていなければ NotRunning",
        "件数が 0 件なら EmptyInput、MAX_INPUT_FRAMES を超えれば TooManyFrames",
        "各フレームを PlayerInput に直して seq つきでキューへ入れる（古い seq は捨てる）"
      ],
      "引数": { "client_id": "クライアント ID", "frames": "直近の入力フレーム（新しいものを末尾に）" },
      "戻り値": { "result": "受理なら Ok" },
      "副作用": { "状態": "その人の入力キューが増える" }
    }
    */
    /// 人間の入力を検査して、その人の入力キューへ溜める。
    pub fn submit_input(&mut self, client_id: u64, frames: &[InputFrame]) -> Result<(), RoomError> {
        let room_id = *self.client_room.get(&client_id).ok_or(RoomError::NotJoined)?;
        let room = self.rooms.get_mut(&room_id).ok_or(RoomError::NotJoined)?;
        if room.world.is_none() {
            return Err(RoomError::NotRunning);
        }
        if frames.is_empty() {
            return Err(RoomError::EmptyInput);
        }
        if frames.len() > MAX_INPUT_FRAMES {
            return Err(RoomError::TooManyFrames {
                count: frames.len(),
            });
        }
        let member = room.members.get_mut(&client_id).ok_or(RoomError::NotJoined)?;
        for frame in frames {
            let input = to_player_input(member.player_id, frame);
            member.queue.push(frame.seq, input);
        }
        Ok(())
    }

    /*
    {
      "責務": { "tick": "全ルームを 1 tick 進め、開始条件と試合の終了を見る" },
      "処理": [
        "前回の tick で終わった試合のルームを破棄する",
        "待機中は経過時間を足し、開始条件（min_humans と start_delay_s。満員なら待たない）を満たせば World を作る",
        "試合中は人間の入力を 1 件ずつ取り出して World::step で 1 tick 進める",
        "勝敗が決まった試合は finished を立てる（破棄は次の tick）"
      ],
      "引数": { "dt": "前回からの経過秒数（開始待ちの計時に使う）" },
      "副作用": { "状態": "World が進み、ルームの開始・終了が変わる" },
      "補足": ["World::take_events の結果は今は捨てる（イベントを送る公開 API を W4-5 で決める）"]
    }
    */
    /// 全ルームを 1 tick 進める。
    pub fn tick(&mut self, dt: f32) {
        // 前回の tick で終わった試合を破棄する（最後の状態を 1 回は送れるように）
        let finished: Vec<u32> = self
            .rooms
            .iter()
            .filter(|(_, r)| r.finished)
            .map(|(id, _)| *id)
            .collect();
        for id in finished {
            self.discard_room(id);
        }

        let cfg = self.match_cfg.clone();
        let mut failed: Vec<u32> = Vec::new();
        for (room_id, room) in self.rooms.iter_mut() {
            if room.world.is_none() {
                room.elapsed_s += dt;
                let humans = room.members.len() as u32;
                let ready = humans >= cfg.min_humans
                    && (room.elapsed_s >= cfg.start_delay_s as f32 || humans >= cfg.players_per_match);
                if ready {
                    match start_world(room.seed, &room.members, &cfg) {
                        Some((world, ids)) => {
                            room.world = Some(world);
                            room.player_ids = ids;
                        }
                        None => failed.push(*room_id),
                    }
                }
                continue;
            }

            let inputs: Vec<PlayerInput> = room
                .members
                .values_mut()
                .filter_map(|m| m.queue.next(DEFAULT_MAX_INPUT_REPEAT))
                .collect();
            if let Some(world) = room.world.as_mut() {
                world.step(&inputs);
                // イベントは今は使い道が無いので捨てる（溜め込みを防ぐ）
                let _ = world.take_events();
                if world.phase() == MatchPhase::Result {
                    room.finished = true;
                }
            }
        }
        for id in failed {
            self.discard_room(id);
        }
    }

    /*
    {
      "責務": { "build_snapshot": "試合中のルームの状態を、スナップショットの形にまとめる" },
      "処理": [
        "プレイヤーは World に渡した ID の順に並べ、最大 MAX_PLAYERS 人まで入れる（自分も他人も同じ形）",
        "ストームは現在の円と次の円を量子化して入れる"
      ],
      "引数": { "room_id": "ルームの番号" },
      "戻り値": { "snapshot": "スナップショット。試合中でなければ None" },
      "補足": ["ack_seq・own は受信者ごとの値なので、ここでは 0 と None を入れる。server.rs が受信者ごとに入れ替える"]
    }
    */
    /// 試合中のルームの状態を、スナップショットの形にまとめる。
    pub fn build_snapshot(&self, room_id: u32) -> Option<Snapshot> {
        let room = self.rooms.get(&room_id)?;
        let world = room.world.as_ref()?;

        let players: Vec<PlayerState> = room
            .player_ids
            .iter()
            .take(MAX_PLAYERS)
            .filter_map(|&id| {
                let v = world.self_view(id)?;
                Some(PlayerState {
                    id: id as u8,
                    pos: protocol::quantize_position(v.pos),
                    yaw: protocol::quantize_yaw8(v.yaw.to_degrees()),
                    pitch: protocol::quantize_pitch8(v.pitch.to_degrees()),
                    // 速度は World の読み出しに無いので 0 を入れる
                    vel: [0; 3],
                    flags: if v.alive { FLAG_ALIVE } else { 0 },
                    weapon: weapon_code(v.weapon),
                    hp: clamp_u8(v.hp),
                    armor: clamp_u8(v.armor),
                })
            })
            .collect();

        Some(Snapshot {
            server_tick: world.tick() as u32,
            ack_seq: 0,
            alive: world.alive_count() as u8,
            players,
            own: None,
            storm: Some(storm_state(&world.storm_view())),
        })
    }

    /*
    {
      "責務": { "members": "ルームに参加中の人間のクライアント ID を返す" },
      "引数": { "room_id": "ルームの番号" },
      "戻り値": { "ids": "クライアント ID の一覧（昇順）。ルームが無ければ空" }
    }
    */
    /// ルームに参加中の人間のクライアント ID を返す。
    pub fn members(&self, room_id: u32) -> Vec<u64> {
        self.rooms
            .get(&room_id)
            .map(|r| r.members.keys().copied().collect())
            .unwrap_or_default()
    }

    /*
    {
      "責務": { "room_of": "クライアントが参加しているルームの番号を返す" },
      "引数": { "client_id": "クライアント ID" },
      "戻り値": { "room_id": "ルームの番号。参加していなければ None" }
    }
    */
    /// クライアントが参加しているルームの番号を返す。
    pub fn room_of(&self, client_id: u64) -> Option<u32> {
        self.client_room.get(&client_id).copied()
    }

    /*
    {
      "責務": { "next_seed": "ルームの seed を乱数から 1 つ取り出す" },
      "戻り値": { "seed": "64bit の seed" },
      "副作用": { "状態": "乱数の状態が進む" }
    }
    */
    /// ルームの seed を乱数から 1 つ取り出す。
    fn next_seed(&mut self) -> u64 {
        let hi = u64::from(self.rng.next_u32());
        let lo = u64::from(self.rng.next_u32());
        (hi << 32) | lo
    }

    /*
    {
      "責務": { "discard_room": "ルームを消し、そこに属していたクライアントの対応も消す" },
      "引数": { "room_id": "ルームの番号" },
      "副作用": { "状態": "rooms と client_room から消す" }
    }
    */
    /// ルームを消し、そこに属していたクライアントの対応も消す。
    fn discard_room(&mut self, room_id: u32) {
        self.rooms.remove(&room_id);
        self.client_room.retain(|_, r| *r != room_id);
    }
}

/*
{
  "責務": { "start_world": "参加者とボット補充から World を作る" },
  "処理": [
    "人間のプレイヤー ID を集め、fill_with_bots なら空いている ID を players_per_match まで足す",
    "World::new に渡し、作れなければ None"
  ],
  "引数": { "seed": "試合の seed", "members": "参加中の人間", "cfg": "[match] 節の設定" },
  "戻り値": { "world_and_ids": "作った World と全プレイヤー ID。失敗なら None" }
}
*/
fn start_world(
    seed: u64,
    members: &BTreeMap<u64, Member>,
    cfg: &MatchSection,
) -> Option<(World, Vec<u32>)> {
    let mut ids: Vec<u32> = members.values().map(|m| m.player_id).collect();
    if cfg.fill_with_bots {
        let need = cfg.players_per_match.saturating_sub(ids.len() as u32) as usize;
        let fill: Vec<u32> = (0..cfg.players_per_match)
            .filter(|id| !ids.contains(id))
            .take(need)
            .collect();
        ids.extend(fill);
    }
    let world = World::new(seed, &ids).ok()?;
    Some((world, ids))
}

/*
{
  "責務": { "to_player_input": "量子化された入力フレームを World の入力に直す" },
  "処理": [
    "移動の 2 軸を -1.0〜1.0 に戻し、向き（yaw）のラジアンで前（sin, cos）と右（cos, -sin）に分けてワールドの x・z にする",
    "長さが 1 を超えたら正規化する（斜め同時押しで 1 を超えるため）",
    "視点は 16bit と 8bit の角度を戻してラジアンにする。ボタンは DASH・JUMP・CROUCH・FIRE を対応させる"
  ],
  "引数": { "player_id": "プレイヤー ID", "frame": "量子化された入力フレーム" },
  "戻り値": { "input": "World::step に渡す入力" },
  "補足": ["net_client.rs の frame_to_move_input と同じ量子化の規則。回復・拾得・開傘は入力フレームに無いので載せない"]
}
*/
fn to_player_input(player_id: u32, frame: &InputFrame) -> PlayerInput {
    let yaw = protocol::dequantize_angle16(frame.yaw).to_radians();
    let pitch = protocol::dequantize_pitch8(frame.pitch).to_radians();
    let fwd = dequantize_move(frame.move_fwd);
    let side = dequantize_move(frame.move_side);
    let (sin_y, cos_y) = (yaw.sin(), yaw.cos());

    // 前方向は (sin, cos)、右方向は (cos, -sin)
    let mut dir = [side * cos_y + fwd * sin_y, -side * sin_y + fwd * cos_y];
    let len = (dir[0] * dir[0] + dir[1] * dir[1]).sqrt();
    if len > 1.0 {
        dir[0] /= len;
        dir[1] /= len;
    }

    let has = |bit: u8| frame.buttons.has(bit);
    PlayerInput {
        id: player_id,
        move_dir: dir,
        sprint: has(Buttons::DASH),
        jump: has(Buttons::JUMP),
        crouch: has(Buttons::CROUCH),
        open_chute: false,
        aim_yaw: yaw,
        aim_pitch: pitch,
        fire: has(Buttons::FIRE),
        use_heal: false,
        pickup: None,
    }
}

/*
{
  "責務": { "dequantize_move": "移動の 1 軸（-127〜127）を -1.0〜1.0 に戻す" },
  "引数": { "code": "量子化された値" },
  "戻り値": { "value": "-1.0〜1.0 の値" }
}
*/
fn dequantize_move(code: i8) -> f32 {
    (f32::from(code) / 127.0).clamp(-1.0, 1.0)
}

/*
{
  "責務": { "weapon_code": "構えている武器をスナップショットの番号にする" },
  "処理": "ピストル 0、アサルトライフル 1、ショットガン 2、スナイパー 3。無い時は WEAPON_NONE",
  "引数": { "weapon": "構えている武器（無ければ None）" },
  "戻り値": { "code": "武器の番号" }
}
*/
fn weapon_code(weapon: Option<WeaponKind>) -> u8 {
    match weapon {
        Some(WeaponKind::Pistol) => 0,
        Some(WeaponKind::AssaultRifle) => 1,
        Some(WeaponKind::Shotgun) => 2,
        Some(WeaponKind::Sniper) => 3,
        None => WEAPON_NONE,
    }
}

/*
{
  "責務": { "clamp_u8": "実数を 0〜255 の整数に丸める（HP・防具の量子化用）" },
  "引数": { "v": "実数" },
  "戻り値": { "code": "丸めた値" }
}
*/
fn clamp_u8(v: f32) -> u8 {
    v.round().clamp(0.0, 255.0) as u8
}

/*
{
  "責務": { "storm_state": "ストームの読み出しをスナップショットの形に量子化する" },
  "処理": [
    "円の中心は位置と同じ量子化（x・z のみ）、半径は 0.02m 単位の 16bit",
    "次の縮小までの秒数は tick 数にする"
  ],
  "引数": { "info": "World のストームの読み出し" },
  "戻り値": { "state": "スナップショットのストーム" }
}
*/
fn storm_state(info: &StormInfo) -> StormState {
    let circle = |center: [f32; 2], radius: f32| {
        let q = protocol::quantize_position([center[0], 0.0, center[1]]);
        QuantCircle {
            cx: q.x,
            cz: q.z,
            r: (radius / POS_STEP_M).round().clamp(0.0, f32::from(u16::MAX)) as u16,
        }
    };
    StormState {
        current: circle(info.center, info.radius),
        next: circle(info.next_center, info.next_radius),
        ticks_to_shrink: (info.next_shrink_s * TICK_HZ as f32).round().max(0.0) as u32,
        stage: info.stage,
    }
}

/*
{
  "責務": { "RoomHost for RoomManager": "server.rs の試合操作口を RoomManager で実装する。接続 ID は renet の ClientId（u64）をそのまま使う" },
  "処理": [
    "join・leave・submit_input・room_of・build_snapshot は同名の inherent メソッドへ渡す（型を trait に合わせて直す）",
    "tick は TICK_SECONDS（固定 tick の長さ）を dt として渡す",
    "members は全ルームの参加者を集める"
  ],
  "補足": [
    "submit_input の結果は trait が戻り値を持たないため捨てる。未開始・件数超過などの拒否は正常な流れとして扱う",
    "join の JoinAck.start_tick は待機中の参加では試合開始の tick が未定のため 0 を入れる。実際の tick は snapshot の server_tick で分かる",
    "ack_seq と own は server.rs が受信者ごとに入れ替える"
  ]
}
*/
impl RoomHost for RoomManager {
    /*
    {
      "責務": { "join": "接続を空きルームへ参加させ、JoinAck の形で返す" },
      "引数": { "client": "接続 ID", "name": "表示名" },
      "戻り値": { "ack": "JoinAck。失敗時は利用者向けの理由の文字列" },
      "副作用": { "状態": "ルームと接続の対応を作る" }
    }
    */
    /// 接続を試合へ参加させ、JoinAck を返す。
    fn join(&mut self, client: ClientId, name: &str) -> Result<JoinAck, String> {
        let info = RoomManager::join(self, client, name).map_err(|e| e.to_string())?;
        let player_id = u8::try_from(info.player_id)
            .map_err(|_| "プレイヤー ID が u8 の範囲を超えています".to_string())?;
        Ok(JoinAck {
            player_id,
            room_id: info.room_id,
            map_seed: info.seed,
            start_tick: 0,
        })
    }

    /*
    {
      "責務": { "leave": "接続を試合から外す" },
      "引数": { "client": "接続 ID" },
      "副作用": { "状態": "対応を消し、必要ならルームを破棄する" }
    }
    */
    /// 接続を試合から外す。
    fn leave(&mut self, client: ClientId) {
        RoomManager::leave(self, client);
    }

    /*
    {
      "責務": { "submit_input": "検査済みの入力を試合へ渡す" },
      "引数": { "client": "接続 ID", "input": "検査済みの入力（直近の入力フレーム）" },
      "副作用": { "状態": "その人の入力キューが増える（拒否時は何もしない）" }
    }
    */
    /// 検査済みの入力を試合へ渡す。
    fn submit_input(&mut self, client: ClientId, input: Input) {
        // 拒否（未参加・未開始・件数の超過など）は正常な流れなので結果を捨てる
        let _ = RoomManager::submit_input(self, client, &input.frames);
    }

    /*
    {
      "責務": { "tick": "全ルームを 1 tick 進める" },
      "処理": ["固定 tick の長さ TICK_SECONDS を dt として RoomManager::tick に渡す"],
      "副作用": { "状態": "World が進み、ルームの開始・終了が変わる" }
    }
    */
    /// 全ての試合を 1 tick 進める。
    fn tick(&mut self) {
        RoomManager::tick(self, TICK_SECONDS);
    }

    /*
    {
      "責務": { "build_snapshot": "接続の所属ルームのスナップショットを作る" },
      "引数": { "client": "接続 ID" },
      "戻り値": { "snapshot": "所属ルームのスナップショット。参加していない・試合中でなければ None" }
    }
    */
    /// 接続向けのスナップショットを作る。
    fn build_snapshot(&self, client: ClientId) -> Option<Snapshot> {
        let room_id = RoomManager::room_of(self, client)?;
        RoomManager::build_snapshot(self, room_id)
    }

    /*
    {
      "責務": { "members": "全ルームに参加中の接続 ID を集める" },
      "戻り値": { "ids": "接続 ID の一覧（ルーム順、同じルーム内は ID の昇順）" }
    }
    */
    /// 試合に参加している接続の一覧を返す。
    fn members(&self) -> Vec<ClientId> {
        self.rooms
            .keys()
            .flat_map(|room_id| RoomManager::members(self, *room_id))
            .collect()
    }

    /*
    {
      "責務": { "room_of": "接続の所属ルーム番号を返す" },
      "引数": { "client": "接続 ID" },
      "戻り値": { "room_id": "参加中ならルーム番号、なければ None" }
    }
    */
    /// 接続の所属ルーム番号を返す。
    fn room_of(&self, client: ClientId) -> Option<u32> {
        RoomManager::room_of(self, client)
    }
}

#[cfg(test)]
mod tests {
    //! ルーム管理の参加・開始・入力変換・破棄のテスト。

    use super::*;

    /*
    {
      "責務": { "room_host_join_tick_snapshot": "RoomHost 経由で 参加 → tick → スナップショット が通ることを確かめる（ソケットは使わない）" },
      "処理": [
        "開始待ちを 0 秒にし、1 人の参加で最初の tick に試合を始める",
        "参加・所属・一覧が RoomHost の口から見えることを確かめる",
        "tick の後、接続のスナップショットが Some で人数が入っていることを確かめる"
      ],
      "補足": ["join などは inherent メソッドと名前が重なるため、RoomHost:: の完全修飾で呼ぶ"]
    }
    */
    #[test]
    fn room_host_join_tick_snapshot_round_trip() {
        // 参加 → tick → スナップショットが RoomHost の口で通る
        let mut host = RoomManager::new(&cfg(4, 2, true, 0, 1));
        let ack = RoomHost::join(&mut host, 7, "tester").expect("参加できる");
        assert_eq!(ack.room_id, 1);
        assert_eq!(RoomHost::room_of(&host, 7), Some(1));
        assert_eq!(RoomHost::members(&host), vec![7]);

        RoomHost::tick(&mut host);

        let snap = RoomHost::build_snapshot(&host, 7).expect("試合中ならスナップショットができる");
        assert!(!snap.players.is_empty());
        assert!(snap.players.len() <= MAX_PLAYERS);
    }

    /// テスト用の [match] 設定を作る。
    fn cfg(ppm: u32, max_rooms: u32, fill: bool, delay_s: u32, min_humans: u32) -> MatchSection {
        MatchSection {
            players_per_match: ppm,
            max_rooms,
            fill_with_bots: fill,
            start_delay_s: delay_s,
            min_humans,
        }
    }

    /// テスト用の入力フレームを作る。
    fn frame(seq: u32, fwd: i8, side: i8, yaw_deg: f32, pitch_deg: f32, bits: u8) -> InputFrame {
        InputFrame {
            seq,
            move_fwd: fwd,
            move_side: side,
            yaw: protocol::quantize_angle16(yaw_deg),
            pitch: protocol::quantize_pitch8(pitch_deg),
            buttons: Buttons { bits },
        }
    }

    /// 2 つの実数が誤差 eps 以内で等しいかを返す。
    fn near(a: f32, b: f32, eps: f32) -> bool {
        (a - b).abs() <= eps
    }

    #[test]
    fn join_fills_oldest_room_then_opens_new_one() {
        // 空きのある最も古いルームへ入り、満員になったら新しいルームを開く
        let mut m = RoomManager::new(&cfg(2, 2, true, 30, 1));
        let a = m.join(1, "a").expect("参加できる");
        let b = m.join(2, "b").expect("同じルームに入れる");
        let c = m.join(3, "c").expect("新しいルームに入れる");
        assert_eq!(a.room_id, b.room_id);
        assert_ne!(a.room_id, c.room_id);
        assert_eq!(a.player_id, 0);
        assert_eq!(b.player_id, 1);
        assert_eq!(c.player_id, 0);
        assert_eq!(m.room_of(2), Some(a.room_id));
        assert_eq!(m.members(a.room_id), vec![1, 2]);
    }

    #[test]
    fn join_fails_when_all_rooms_are_full() {
        // max_rooms まで開いて満員なら Full になる
        let mut m = RoomManager::new(&cfg(2, 1, true, 30, 1));
        m.join(1, "a").expect("参加できる");
        m.join(2, "b").expect("参加できる");
        assert_eq!(m.join(3, "c"), Err(RoomError::Full));
        assert_eq!(m.room_of(3), None);
    }

    #[test]
    fn join_rejects_duplicate_and_bad_name() {
        // 二重参加と不正な表示名は拒否する
        let mut m = RoomManager::new(&cfg(4, 1, true, 30, 1));
        m.join(1, "a").expect("参加できる");
        assert_eq!(m.join(1, "a"), Err(RoomError::AlreadyJoined));
        assert_eq!(m.join(2, "  "), Err(RoomError::BadName));
    }

    #[test]
    fn start_waits_for_min_humans() {
        // 開始待ちが 0 でも、人間が min_humans に足りなければ始まらない
        let mut m = RoomManager::new(&cfg(4, 1, true, 0, 2));
        let info = m.join(1, "a").expect("参加できる");
        m.tick(1.0 / 60.0);
        assert!(m.build_snapshot(info.room_id).is_none());
        m.join(2, "b").expect("参加できる");
        m.tick(1.0 / 60.0);
        assert!(m.build_snapshot(info.room_id).is_some());
    }

    #[test]
    fn start_waits_for_start_delay() {
        // 最初の参加から start_delay_s 秒たつまで始まらない
        let mut m = RoomManager::new(&cfg(4, 1, true, 1, 1));
        let info = m.join(1, "a").expect("参加できる");
        m.tick(0.5);
        assert!(m.build_snapshot(info.room_id).is_none());
        m.tick(0.6);
        assert!(m.build_snapshot(info.room_id).is_some());
    }

    #[test]
    fn full_room_starts_without_waiting_delay() {
        // 満員になったら開始待ちを待たずに始まる
        let mut m = RoomManager::new(&cfg(2, 1, true, 30, 1));
        let info = m.join(1, "a").expect("参加できる");
        m.join(2, "b").expect("参加できる");
        m.tick(1.0 / 60.0);
        assert!(m.build_snapshot(info.room_id).is_some());
    }

    #[test]
    fn bots_fill_to_players_per_match_and_snapshot_has_self() {
        // ボット補充で人数が揃い、自分の ID がスナップショットに入る。補充しない設定では人間だけ
        let mut filled = RoomManager::new(&cfg(4, 1, true, 0, 1));
        let info = filled.join(1, "a").expect("参加できる");
        filled.tick(1.0 / 60.0);
        let snap = filled.build_snapshot(info.room_id).expect("試合中");
        assert_eq!(snap.players.len(), 4);
        assert!(snap.players.iter().any(|p| u32::from(p.id) == info.player_id));

        let mut humans_only = RoomManager::new(&cfg(4, 1, false, 0, 1));
        let info = humans_only.join(1, "a").expect("参加できる");
        humans_only.tick(1.0 / 60.0);
        let snap = humans_only.build_snapshot(info.room_id).expect("試合中");
        assert_eq!(snap.players.len(), 1);
    }

    #[test]
    fn to_player_input_maps_axes_and_sign() {
        // 前が +、右が + の符号と、向きによる回転を確かめる
        let right = to_player_input(0, &frame(1, 0, 127, 0.0, 0.0, 0));
        assert!(near(right.move_dir[0], 1.0, 1e-4) && near(right.move_dir[1], 0.0, 1e-4));

        let forward = to_player_input(0, &frame(1, 127, 0, 0.0, 0.0, 0));
        assert!(near(forward.move_dir[0], 0.0, 1e-4) && near(forward.move_dir[1], 1.0, 1e-4));

        // 向きが 90 度のとき、前は +x、右は -z
        let forward90 = to_player_input(0, &frame(1, 127, 0, 90.0, 0.0, 0));
        assert!(near(forward90.move_dir[0], 1.0, 1e-4) && near(forward90.move_dir[1], 0.0, 1e-4));
        let right90 = to_player_input(0, &frame(1, 0, 127, 90.0, 0.0, 0));
        assert!(near(right90.move_dir[0], 0.0, 1e-4) && near(right90.move_dir[1], -1.0, 1e-4));

        // 後退は負
        let back = to_player_input(0, &frame(1, -127, 0, 0.0, 0.0, 0));
        assert!(near(back.move_dir[1], -1.0, 1e-4));

        // 斜め同時押しは長さ 1 に正規化される
        let diag = to_player_input(0, &frame(1, 127, 127, 0.0, 0.0, 0));
        let len = (diag.move_dir[0].powi(2) + diag.move_dir[1].powi(2)).sqrt();
        assert!(near(len, 1.0, 1e-4));
    }

    #[test]
    fn to_player_input_maps_aim_and_buttons() {
        // 視点の角度とボタンの対応を確かめる（量子化の往復で誤差は小さい）
        let input = to_player_input(7, &frame(1, 0, 0, 90.0, 30.0, Buttons::FIRE | Buttons::DASH));
        assert_eq!(input.id, 7);
        assert!(near(input.aim_yaw, std::f32::consts::FRAC_PI_2, 1e-3));
        assert!(near(input.aim_pitch, 30.0_f32.to_radians(), 1e-3));
        assert!(input.fire);
        assert!(input.sprint);
        assert!(!input.jump);
        assert!(!input.crouch);
        assert_eq!(input.pickup, None);
    }

    #[test]
    fn input_queue_consumes_in_seq_order_and_skips_stale() {
        // seq の小さい順に使い、既に使った seq 以下は捨てる
        let mark = |v: f32| PlayerInput {
            aim_yaw: v,
            ..PlayerInput::default()
        };
        let mut q = InputQueue::default();
        q.push(2, mark(2.0));
        q.push(1, mark(1.0));
        assert_eq!(q.next(5).map(|i| i.aim_yaw), Some(1.0));
        assert_eq!(q.next(5).map(|i| i.aim_yaw), Some(2.0));
        // seq 2 は使用済みなので、新しい値は捨てられ、直前の入力を繰り返す
        q.push(2, mark(9.0));
        assert_eq!(q.next(5).map(|i| i.aim_yaw), Some(2.0));
    }

    #[test]
    fn input_queue_repeats_last_then_gives_up() {
        // 入力が無い tick は直前の入力を上限まで繰り返し、その後は None
        let mut q = InputQueue::default();
        q.push(1, PlayerInput::default());
        assert!(q.next(2).is_some());
        assert!(q.next(2).is_some());
        assert!(q.next(2).is_some());
        assert!(q.next(2).is_none());
    }

    #[test]
    fn input_queue_caps_pending_frames() {
        // 溜めすぎた分は古い順に捨てる
        let mut q = InputQueue::default();
        for seq in 1..=20u32 {
            q.push(
                seq,
                PlayerInput {
                    aim_yaw: seq as f32,
                    ..PlayerInput::default()
                },
            );
        }
        assert_eq!(q.pending.len(), MAX_PENDING_FRAMES);
        assert_eq!(q.next(0).map(|i| i.aim_yaw), Some(5.0));
    }

    #[test]
    fn submit_input_checks_membership_state_and_count() {
        // 未参加・未開始・空・件数超過をそれぞれ拒否する
        let mut m = RoomManager::new(&cfg(2, 1, true, 0, 1));
        let f = frame(1, 127, 0, 0.0, 0.0, 0);
        assert_eq!(m.submit_input(9, &[f]), Err(RoomError::NotJoined));

        m.join(1, "a").expect("参加できる");
        assert_eq!(m.submit_input(1, &[f]), Err(RoomError::NotRunning));

        m.tick(1.0 / 60.0);
        assert_eq!(m.submit_input(1, &[]), Err(RoomError::EmptyInput));
        let four = [f, f, f, f];
        assert_eq!(
            m.submit_input(1, &four),
            Err(RoomError::TooManyFrames { count: 4 })
        );
        assert_eq!(m.submit_input(1, &[f, f, f]), Ok(()));
    }

    #[test]
    fn leave_discards_empty_waiting_room() {
        // 待機中に最後の人間が抜けたらルームを消す
        let mut m = RoomManager::new(&cfg(4, 1, true, 30, 1));
        let info = m.join(1, "a").expect("参加できる");
        m.leave(1);
        assert_eq!(m.room_of(1), None);
        assert!(m.members(info.room_id).is_empty());
        assert!(m.rooms.is_empty());
        // 抜けた後は同じ枠に新しく入れる
        assert!(m.join(2, "b").is_ok());
    }

    #[test]
    fn leave_keeps_running_room_until_last_human_leaves() {
        // 試合中は人間が残っている限りルームを残し、最後の人間が抜けたら消す
        let mut m = RoomManager::new(&cfg(4, 1, true, 0, 1));
        let info = m.join(1, "a").expect("参加できる");
        m.join(2, "b").expect("参加できる");
        m.tick(1.0 / 60.0);
        m.leave(1);
        assert!(m.build_snapshot(info.room_id).is_some());
        m.leave(2);
        assert!(m.build_snapshot(info.room_id).is_none());
    }

    #[test]
    fn finished_room_is_discarded_on_next_tick() {
        // 勝敗が決まった試合は finished になり、次の tick で破棄される
        let mut m = RoomManager::new(&cfg(2, 1, true, 0, 1));
        let info = m.join(1, "a").expect("参加できる");
        m.tick(1.0 / 60.0);
        let mut done = false;
        for _ in 0..300_000 {
            m.tick(1.0 / 60.0);
            if m.rooms.get(&info.room_id).is_some_and(|r| r.finished) {
                done = true;
                break;
            }
        }
        assert!(done, "試合が終わるまでに tick が足りない");
        // 終わった直後はまだ最後の状態を返せる
        assert!(m.build_snapshot(info.room_id).is_some());
        m.tick(1.0 / 60.0);
        assert!(m.build_snapshot(info.room_id).is_none());
        assert_eq!(m.room_of(1), None);
    }
}
