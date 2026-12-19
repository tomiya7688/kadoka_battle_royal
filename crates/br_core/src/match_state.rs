//! 試合状態・順位・勝敗。
//! 待機・降下・探索・結果の遷移を管理し、脱落時の順位と最後の1人での勝敗を確定する。

/*
{
  "責務": { "MatchPhase": "試合の現在の段階（待機・降下・探索・結果）を表す" },
  "補足": ["遷移は transition と eliminate と restart だけで行う", "Result から Descent へは restart でのみ移る（再戦）"]
}
*/
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MatchPhase {
    /// 開始画面（待機）。
    Waiting,
    /// 島の上空から降下中。
    Descent,
    /// 着地後に拾得・交戦している。
    Exploring,
    /// 試合が終わり、結果を表示している。
    Result,
}

/*
{
  "責務": { "Elimination": "1人の脱落と、その人が脱落までに与えたダメージを表す" },
  "フィールド": {
    "player": "脱落したプレイヤーの ID",
    "damage_dealt": "脱落までに与えたダメージの合計（同時脱落の順位決めに使う）"
  }
}
*/
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Elimination {
    /// 脱落したプレイヤーの ID。
    pub player: u32,
    /// 脱落までに与えたダメージの合計。
    pub damage_dealt: u32,
}

/*
{
  "責務": { "Placement": "1人の確定した順位を表す" },
  "フィールド": {
    "player": "プレイヤーの ID",
    "rank": "順位（1 が優勝、人数が最下位）"
  }
}
*/
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Placement {
    /// プレイヤーの ID。
    pub player: u32,
    /// 順位（1 が優勝）。
    pub rank: u32,
}

/*
{
  "責務": { "MatchError": "試合状態の不正な操作（不正な遷移・不正な入力）を表す" },
  "補足": ["不正な操作は状態を変えずに Err を返す"]
}
*/
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MatchError {
    /// 現在の段階から目的の段階へは遷移できない。
    InvalidTransition { from: MatchPhase, to: MatchPhase },
    /// 探索中でないのに脱落を処理しようとした。
    NotExploring { phase: MatchPhase },
    /// 結果段階でないのに再戦しようとした。
    NotResult { phase: MatchPhase },
    /// 参加者が1人もいない。
    NoPlayers,
    /// 同じプレイヤー ID が複数ある。
    DuplicatePlayer(u32),
    /// 生存者でないプレイヤーが脱落として渡された。
    UnknownPlayer(u32),
}

/*
{
  "責務": { "MatchState": "試合の段階・生存者・確定した順位・優勝者を保持し、遷移と脱落を管理する" },
  "フィールド": {
    "phase": "現在の試合段階",
    "alive": "生存者の ID（昇順）",
    "placements": "確定した順位（脱落順に並ぶ）",
    "winner": "優勝者の ID。未確定なら None"
  },
  "処理": [
    "new で参加者を生存者にし、待機段階にする",
    "transition で待機→降下→探索の遷移を行う",
    "eliminate で脱落者の順位を確定し、生存者が1人なら優勝を決めて結果段階にする",
    "restart で結果段階から降下段階へ新しい試合を始める"
  ]
}
*/
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MatchState {
    /// 現在の試合段階。
    phase: MatchPhase,
    /// 生存者の ID（昇順）。
    alive: Vec<u32>,
    /// 確定した順位（脱落順）。
    placements: Vec<Placement>,
    /// 優勝者の ID。未確定なら None。
    winner: Option<u32>,
}

impl MatchState {
    /*
    {
      "責務": { "new": "参加者の ID から待機段階の試合を作る" },
      "処理": [
        "参加者が0人なら NoPlayers を返す",
        "ID の重複があれば DuplicatePlayer を返す",
        "ID を昇順にして生存者とし、段階を Waiting にする"
      ],
      "引数": { "player_ids": "参加者の ID の列" },
      "戻り値": { "state": "待機段階の試合状態" },
      "エラー": {
        "NoPlayers": "参加者が1人もいない",
        "DuplicatePlayer": "同じ ID が複数ある"
      }
    }
    */
    /// 参加者の ID から待機段階の試合を作る。
    pub fn new(player_ids: &[u32]) -> Result<Self, MatchError> {
        // 参加者が0人なら試合は成立しない
        if player_ids.is_empty() {
            return Err(MatchError::NoPlayers);
        }
        // 順序を決めるため昇順に並べ、隣り合う重複を検出する
        let mut alive = player_ids.to_vec();
        alive.sort_unstable();
        for pair in alive.windows(2) {
            if pair[0] == pair[1] {
                return Err(MatchError::DuplicatePlayer(pair[0]));
            }
        }
        Ok(Self {
            phase: MatchPhase::Waiting,
            alive,
            placements: Vec::new(),
            winner: None,
        })
    }

    /*
    {
      "責務": { "phase": "現在の試合段階を返す" },
      "戻り値": { "phase": "現在の段階" }
    }
    */
    /// 現在の試合段階を返す。
    pub fn phase(&self) -> MatchPhase {
        self.phase
    }

    /*
    {
      "責務": { "alive_count": "現在の生存者数を返す" },
      "戻り値": { "count": "生存者数" }
    }
    */
    /// 現在の生存者数を返す。
    pub fn alive_count(&self) -> usize {
        self.alive.len()
    }

    /*
    {
      "責務": { "is_alive": "プレイヤーが生存しているかを返す" },
      "引数": { "player": "判定するプレイヤーの ID" },
      "戻り値": { "alive": "生存していれば true" }
    }
    */
    /// プレイヤーが生存しているかを返す。
    pub fn is_alive(&self, player: u32) -> bool {
        self.alive.binary_search(&player).is_ok()
    }

    /*
    {
      "責務": { "placements": "確定した順位の一覧を返す" },
      "戻り値": { "placements": "脱落順に並んだ確定順位" }
    }
    */
    /// 確定した順位の一覧を返す。
    pub fn placements(&self) -> &[Placement] {
        &self.placements
    }

    /*
    {
      "責務": { "rank_of": "プレイヤーの確定順位を返す" },
      "引数": { "player": "順位を知りたいプレイヤーの ID" },
      "戻り値": { "rank": "確定している順位。未確定なら None" }
    }
    */
    /// プレイヤーの確定順位を返す。未確定なら None。
    pub fn rank_of(&self, player: u32) -> Option<u32> {
        self.placements
            .iter()
            .find(|p| p.player == player)
            .map(|p| p.rank)
    }

    /*
    {
      "責務": { "winner": "優勝者の ID を返す" },
      "戻り値": { "winner": "優勝者の ID。未確定なら None" }
    }
    */
    /// 優勝者の ID を返す。未確定なら None。
    pub fn winner(&self) -> Option<u32> {
        self.winner
    }

    /*
    {
      "責務": { "transition": "待機→降下、降下→探索の遷移を行う" },
      "処理": ["現在の段階と目的の段階の組が許される遷移か確かめる", "許されれば段階を変える"],
      "引数": { "to": "遷移先の段階" },
      "副作用": { "phase": "許された遷移なら段階を変える" },
      "エラー": { "InvalidTransition": "許されない遷移（結果からの遷移は restart を使う）" },
      "補足": ["探索→結果は eliminate で行う", "失敗時は状態を変えない"]
    }
    */
    /// 待機→降下、降下→探索の遷移を行う。許されない遷移は Err。
    pub fn transition(&mut self, to: MatchPhase) -> Result<(), MatchError> {
        // 許される遷移の組だけを通す
        match (self.phase, to) {
            (MatchPhase::Waiting, MatchPhase::Descent) | (MatchPhase::Descent, MatchPhase::Exploring) => {
                self.phase = to;
                Ok(())
            }
            _ => Err(MatchError::InvalidTransition { from: self.phase, to }),
        }
    }

    /*
    {
      "責務": { "eliminate": "探索中に脱落した人の順位を確定し、最後の1人なら優勝と結果段階を決める" },
      "処理": [
        "段階が探索中か確かめる",
        "空の入力は何もしない",
        "各脱落者が生存者か、同じ人が二重にないかを確かめる",
        "脱落者を与ダメージの多い順（同じなら ID の小さい順）に並べる",
        "脱落前の生存者数 A と脱落者数 G から、先頭の人の順位を A-G+1 とし、以降は1つずつ下げる",
        "生存者が1人なら、その人を1位にして優勝者とし、結果段階にする",
        "生存者が0人なら、先頭（与ダメージの最も多い人）を1位にして優勝者とし、結果段階にする"
      ],
      "引数": { "eliminations": "今回脱落したプレイヤーと与ダメージの列" },
      "副作用": {
        "alive": "脱落者を生存者から外す",
        "placements": "脱落者と（最後の1人なら）優勝者の順位を追加する",
        "winner": "試合が終わったら優勝者を入れる",
        "phase": "試合が終わったら Result にする"
      },
      "エラー": {
        "NotExploring": "探索段階でない",
        "UnknownPlayer": "生存者でないプレイヤーが含まれる",
        "DuplicatePlayer": "同じプレイヤーが複数含まれる"
      },
      "補足": ["同時脱落の順位は、与ダメージが多い人が上位になる", "検査で失敗したら状態は変えない"]
    }
    */
    /// 探索中に脱落した人の順位を確定し、最後の1人なら優勝と結果段階を決める。
    pub fn eliminate(&mut self, eliminations: &[Elimination]) -> Result<(), MatchError> {
        // 探索中以外では脱落を処理しない
        if self.phase != MatchPhase::Exploring {
            return Err(MatchError::NotExploring { phase: self.phase });
        }
        // 空なら何もしない
        if eliminations.is_empty() {
            return Ok(());
        }
        // 状態を変える前に、全員が生存者で重複がないことを確かめる
        for (i, e) in eliminations.iter().enumerate() {
            if !self.is_alive(e.player) {
                return Err(MatchError::UnknownPlayer(e.player));
            }
            if eliminations[..i].iter().any(|prev| prev.player == e.player) {
                return Err(MatchError::DuplicatePlayer(e.player));
            }
        }
        // 与ダメージの多い順、同じなら ID の小さい順に並べる
        let mut sorted = eliminations.to_vec();
        sorted.sort_by(|a, b| {
            b.damage_dealt
                .cmp(&a.damage_dealt)
                .then(a.player.cmp(&b.player))
        });
        // 脱落前の生存者数と脱落者数から、同時脱落者の順位の範囲を決める
        let before = self.alive.len() as u32;
        let group = sorted.len() as u32;
        for (i, e) in sorted.iter().enumerate() {
            // 先頭が最も良い順位（before - group + 1）になる
            let rank = before - group + 1 + i as u32;
            self.placements.push(Placement {
                player: e.player,
                rank,
            });
            self.alive.retain(|&p| p != e.player);
        }
        // 生存者が1人なら、その人が優勝
        if self.alive.len() == 1 {
            let survivor = self.alive[0];
            self.placements.push(Placement {
                player: survivor,
                rank: 1,
            });
            self.winner = Some(survivor);
            self.phase = MatchPhase::Result;
        } else if self.alive.is_empty() {
            // 全員が同時に脱落した場合は、与ダメージの最も多い人が1位
            self.winner = Some(sorted[0].player);
            self.phase = MatchPhase::Result;
        }
        Ok(())
    }

    /*
    {
      "責務": { "restart": "結果段階の試合を捨て、同じ参加者で降下段階から新しい試合を始める" },
      "処理": [
        "段階が結果かを確かめる",
        "参加者の ID から試合状態を作り直す",
        "段階を Descent にする"
      ],
      "引数": { "player_ids": "再戦の参加者の ID の列" },
      "副作用": { "全体": "順位・優勝者・生存者を作り直す" },
      "エラー": {
        "NotResult": "結果段階でない",
        "NoPlayers": "参加者が1人もいない",
        "DuplicatePlayer": "同じ ID が複数ある"
      },
      "補足": ["再戦は待機を経ずに降下から始める（設計どおり）", "失敗時は状態を変えない"]
    }
    */
    /// 結果段階の試合を捨て、同じ参加者で降下段階から新しい試合を始める。
    pub fn restart(&mut self, player_ids: &[u32]) -> Result<(), MatchError> {
        // 結果段階でなければ再戦できない
        if self.phase != MatchPhase::Result {
            return Err(MatchError::NotResult { phase: self.phase });
        }
        // 新しい試合を作れるかを先に確かめる（失敗時は状態を変えない）
        let mut next = MatchState::new(player_ids)?;
        // 待機を経ず、降下から始める
        next.phase = MatchPhase::Descent;
        *self = next;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // 脱落の指定を短く作る補助
    fn e(player: u32, damage: u32) -> Elimination {
        Elimination {
            player,
            damage_dealt: damage,
        }
    }

    // 待機→降下→探索の正しい遷移を確認する
    #[test]
    fn match_state_valid_transitions() {
        let mut m = MatchState::new(&[1, 2, 3]).unwrap();
        assert_eq!(m.phase(), MatchPhase::Waiting);
        m.transition(MatchPhase::Descent).unwrap();
        assert_eq!(m.phase(), MatchPhase::Descent);
        m.transition(MatchPhase::Exploring).unwrap();
        assert_eq!(m.phase(), MatchPhase::Exploring);
    }

    // 不正な遷移が Err になり、状態が変わらないことを確認する
    #[test]
    fn match_state_rejects_invalid_transitions() {
        let mut m = MatchState::new(&[1, 2]).unwrap();
        assert_eq!(
            m.transition(MatchPhase::Exploring),
            Err(MatchError::InvalidTransition {
                from: MatchPhase::Waiting,
                to: MatchPhase::Exploring
            })
        );
        assert_eq!(m.phase(), MatchPhase::Waiting);
        m.transition(MatchPhase::Descent).unwrap();
        assert!(m.transition(MatchPhase::Waiting).is_err());
        assert!(m.transition(MatchPhase::Result).is_err());
        assert_eq!(m.phase(), MatchPhase::Descent);
    }

    // 探索中でない時の脱落が Err になることを確認する
    #[test]
    fn match_state_eliminate_requires_exploring() {
        let mut m = MatchState::new(&[1, 2]).unwrap();
        assert_eq!(
            m.eliminate(&[e(1, 0)]),
            Err(MatchError::NotExploring {
                phase: MatchPhase::Waiting
            })
        );
        assert_eq!(m.alive_count(), 2);
    }

    // 1人ずつ脱落した時に、生存者数に応じた順位と最後の1人の優勝が決まることを確認する
    #[test]
    fn match_state_ranks_by_alive_count_and_winner() {
        // 4人の試合で、脱落順に 4位・3位・2位、最後の1人が1位
        let mut m = MatchState::new(&[1, 2, 3, 4]).unwrap();
        m.transition(MatchPhase::Descent).unwrap();
        m.transition(MatchPhase::Exploring).unwrap();
        m.eliminate(&[e(4, 10)]).unwrap();
        assert_eq!(m.rank_of(4), Some(4));
        assert_eq!(m.phase(), MatchPhase::Exploring);
        m.eliminate(&[e(3, 10)]).unwrap();
        assert_eq!(m.rank_of(3), Some(3));
        m.eliminate(&[e(2, 10)]).unwrap();
        assert_eq!(m.rank_of(2), Some(2));
        // 最後の1人（1）が優勝し、結果段階になる
        assert_eq!(m.phase(), MatchPhase::Result);
        assert_eq!(m.winner(), Some(1));
        assert_eq!(m.rank_of(1), Some(1));
        assert_eq!(m.alive_count(), 1);
    }

    // 同時脱落は与ダメージの多い方が上位になり、同じなら ID の小さい方が上位になることを確認する
    #[test]
    fn match_state_simultaneous_elimination_by_damage() {
        // 5人。2人が同時に脱落（脱落前の生存者は5人）
        let mut m = MatchState::new(&[1, 2, 3, 4, 5]).unwrap();
        m.transition(MatchPhase::Descent).unwrap();
        m.transition(MatchPhase::Exploring).unwrap();
        m.eliminate(&[e(2, 30), e(3, 50)]).unwrap();
        // 与ダメージが多い 3 が 4位、少ない 2 が 5位
        assert_eq!(m.rank_of(3), Some(4));
        assert_eq!(m.rank_of(2), Some(5));
        assert_eq!(m.alive_count(), 3);
        assert_eq!(m.phase(), MatchPhase::Exploring);

        // 与ダメージが同じなら ID の小さい方が上位
        let mut t = MatchState::new(&[1, 2, 3]).unwrap();
        t.transition(MatchPhase::Descent).unwrap();
        t.transition(MatchPhase::Exploring).unwrap();
        t.eliminate(&[e(3, 20), e(2, 20)]).unwrap();
        assert_eq!(t.rank_of(2), Some(2));
        assert_eq!(t.rank_of(3), Some(3));
        assert_eq!(t.winner(), Some(1));
    }

    // 全員が同時に脱落した時は、与ダメージの最も多い人が優勝になることを確認する
    #[test]
    fn match_state_all_eliminated_at_once() {
        let mut m = MatchState::new(&[1, 2]).unwrap();
        m.transition(MatchPhase::Descent).unwrap();
        m.transition(MatchPhase::Exploring).unwrap();
        m.eliminate(&[e(1, 5), e(2, 40)]).unwrap();
        assert_eq!(m.phase(), MatchPhase::Result);
        assert_eq!(m.winner(), Some(2));
        assert_eq!(m.rank_of(2), Some(1));
        assert_eq!(m.rank_of(1), Some(2));
        assert_eq!(m.alive_count(), 0);
    }

    // 生存者でない人や同じ人の二重の脱落が Err になり、状態が変わらないことを確認する
    #[test]
    fn match_state_rejects_unknown_and_duplicate() {
        let mut m = MatchState::new(&[1, 2, 3]).unwrap();
        m.transition(MatchPhase::Descent).unwrap();
        m.transition(MatchPhase::Exploring).unwrap();
        assert_eq!(m.eliminate(&[e(9, 0)]), Err(MatchError::UnknownPlayer(9)));
        assert_eq!(
            m.eliminate(&[e(2, 0), e(2, 0)]),
            Err(MatchError::DuplicatePlayer(2))
        );
        assert_eq!(m.alive_count(), 3);
        assert!(m.placements().is_empty());
    }

    // 参加者の不正な入力（空・重複）が Err になることを確認する
    #[test]
    fn match_state_new_validates_players() {
        assert_eq!(MatchState::new(&[]), Err(MatchError::NoPlayers));
        assert_eq!(
            MatchState::new(&[1, 2, 1]),
            Err(MatchError::DuplicatePlayer(1))
        );
    }

    // 結果段階からの再戦は降下から始まり、結果段階以外では Err になることを確認する
    #[test]
    fn match_state_restart_from_result_only() {
        let mut m = MatchState::new(&[1, 2]).unwrap();
        assert_eq!(
            m.restart(&[1, 2]),
            Err(MatchError::NotResult {
                phase: MatchPhase::Waiting
            })
        );
        m.transition(MatchPhase::Descent).unwrap();
        m.transition(MatchPhase::Exploring).unwrap();
        m.eliminate(&[e(2, 0)]).unwrap();
        assert_eq!(m.phase(), MatchPhase::Result);
        m.restart(&[1, 2]).unwrap();
        assert_eq!(m.phase(), MatchPhase::Descent);
        assert_eq!(m.alive_count(), 2);
        assert_eq!(m.winner(), None);
        assert!(m.placements().is_empty());
    }
}
