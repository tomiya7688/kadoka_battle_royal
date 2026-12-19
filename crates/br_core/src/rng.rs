//! 決定的な乱数（PCG）。同じシードから同じ列を返し、用途ごとにシードを分けられる。

use rand_pcg::rand_core::{Rng, SeedableRng};
use rand_pcg::Pcg64Mcg;

/*
{
  "責務": { "DetRng": "シードから決まる乱数列を返す決定的な乱数生成器" },
  "フィールド": {
    "seed": "この生成器を作ったときのシード（split で子の生成器を派生させるために保持する）",
    "inner": "実際の乱数を出す PCG 生成器"
  },
  "処理": ["from_seed で PCG を初期化する", "next_u32 で 32bit の値を出す", "range_f32 で [lo, hi) の f32 を出す", "split で label から子の生成器を派生させる"],
  "補足": ["時刻・OS の乱数・HashMap の反復順を使わない", "同じシードと同じ呼び出し順から同じ列が得られる"]
}
*/
#[derive(Debug, Clone)]
pub struct DetRng {
    seed: u64,
    inner: Pcg64Mcg,
}

impl DetRng {
    /*
    {
      "責務": { "from_seed": "64bit のシードから決定的な乱数生成器を作る" },
      "処理": ["シードを保持する", "PCG を同じシードで初期化する"],
      "引数": { "seed": "乱数列を決めるシード値" },
      "戻り値": { "rng": "同じシードなら同じ列を返す乱数生成器" }
    }
    */
    /// シードから乱数生成器を作る。
    pub fn from_seed(seed: u64) -> Self {
        // 元のシードを保持し、split で子を派生させる材料にする
        Self {
            seed,
            inner: Pcg64Mcg::seed_from_u64(seed),
        }
    }

    /*
    {
      "責務": { "next_u32": "次の 32bit の乱数を返し、内部状態を1つ進める" },
      "処理": ["内部の PCG から次の値を取り出す"],
      "戻り値": { "value": "0 以上 2^32 未満の乱数" },
      "副作用": { "inner": "PCG の内部状態が1つ進む" }
    }
    */
    /// 次の 32bit の乱数を返す。
    pub fn next_u32(&mut self) -> u32 {
        // PCG から次の値を取り出す（Rng トレイトの next_u32）
        Rng::next_u32(&mut self.inner)
    }

    /*
    {
      "責務": { "range_f32": "[lo, hi) の範囲の f32 の乱数を返す" },
      "処理": ["next_u32 の上位 24bit を [0, 1) の f32 に変換する", "lo + (hi - lo) * t で範囲に写す"],
      "引数": { "lo": "範囲の下限（含む）", "hi": "範囲の上限（含まない）" },
      "戻り値": { "value": "lo 以上 hi 未満の f32 の乱数" },
      "副作用": { "inner": "PCG の内部状態が1つ進む" },
      "補足": ["f32 の仮数部に収まる 24bit を使うため、結果は [0, 1) に確実に収まる"]
    }
    */
    /// [lo, hi) の範囲の f32 の乱数を返す。
    pub fn range_f32(&mut self, lo: f32, hi: f32) -> f32 {
        // 上位 24bit を 2^-24 倍して [0, 1) の値にする（f32 で正確に表せる）
        let t = (self.next_u32() >> 8) as f32 * (1.0 / 16_777_216.0);
        lo + (hi - lo) * t
    }

    /*
    {
      "責務": { "split": "label ごとに異なり、同じ label なら同じ結果になる子の乱数生成器を作る" },
      "処理": ["label を FNV-1a の 64bit ハッシュにする", "親のシードとハッシュを混ぜる", "splitmix64 で撹拌して子のシードにする", "子のシードで生成器を作る"],
      "引数": { "label": "用途を表す名前（例: \"map\"、\"loot\"、\"bot\"）" },
      "戻り値": { "child": "親のシードと label から決まる子の乱数生成器" },
      "補足": ["親の内部状態は変えない（呼び出し順に依存しない）", "HashMap を使わないので反復順に依存しない"]
    }
    */
    /// label から子の乱数生成器を派生させる。親の状態は変えない。
    pub fn split(&self, label: &str) -> DetRng {
        // label を FNV-1a 64bit でハッシュする（順序に依存しない固定の計算）
        let mut h: u64 = 0xcbf2_9ce4_8422_2325;
        for b in label.as_bytes() {
            h ^= *b as u64;
            h = h.wrapping_mul(0x0000_0100_0000_01b3);
        }
        // 親のシードと label のハッシュを混ぜ、撹拌して子のシードにする
        DetRng::from_seed(splitmix64(self.seed ^ h))
    }
}

/*
{
  "責務": { "splitmix64": "64bit の値を撹拌し、近い入力でも散らばった出力を返す" },
  "引数": { "x": "撹拌する 64bit の値" },
  "戻り値": { "value": "撹拌された 64bit の値" },
  "補足": ["定数は splitmix64 の標準値を使う"]
}
*/
/// 64bit の値を撹拌する（splitmix64 の定数）。
fn splitmix64(x: u64) -> u64 {
    // 加算と乗算・シフトで上位と下位のビットを混ぜる
    let mut z = x.wrapping_add(0x9e37_79b9_7f4a_7c15);
    z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    z ^ (z >> 31)
}

#[cfg(test)]
mod tests {
    use super::DetRng;

    // 同じシードから同じ列が出ることを確認する
    #[test]
    fn rng_same_seed_same_sequence() {
        let mut a = DetRng::from_seed(42);
        let mut b = DetRng::from_seed(42);
        for _ in 0..1000 {
            assert_eq!(a.next_u32(), b.next_u32());
        }
    }

    // 違うシードでは列が異なることを確認する
    #[test]
    fn rng_different_seed_different_sequence() {
        let mut a = DetRng::from_seed(1);
        let mut b = DetRng::from_seed(2);
        let same = (0..16).filter(|_| a.next_u32() == b.next_u32()).count();
        assert!(same < 16);
    }

    // range_f32 が [lo, hi) に収まり、同じシードで同じ値になることを確認する
    #[test]
    fn rng_range_f32_bounds_and_determinism() {
        let mut a = DetRng::from_seed(7);
        let mut b = DetRng::from_seed(7);
        for _ in 0..1000 {
            let x = a.range_f32(-2.0, 3.0);
            assert!((-2.0..3.0).contains(&x));
            assert_eq!(x.to_bits(), b.range_f32(-2.0, 3.0).to_bits());
        }
    }

    // split は label ごとに異なる列を返し、同じ label なら同じ列を返すことを確認する
    #[test]
    fn rng_split_per_label() {
        let parent = DetRng::from_seed(99);
        let mut map_a = parent.split("map");
        let mut map_b = parent.split("map");
        let mut loot = parent.split("loot");
        let mut same_label_equal = true;
        let mut different_label_equal = true;
        for _ in 0..32 {
            let m1 = map_a.next_u32();
            let m2 = map_b.next_u32();
            let l = loot.next_u32();
            if m1 != m2 {
                same_label_equal = false;
            }
            if m1 != l {
                different_label_equal = false;
            }
        }
        assert!(same_label_equal, "同じ label の split は同じ列になる必要がある");
        assert!(!different_label_equal, "違う label の split は違う列になる必要がある");
    }

    // split は親の内部状態を変えないことを確認する
    #[test]
    fn rng_split_does_not_advance_parent() {
        let mut parent = DetRng::from_seed(5);
        let before = parent.clone();
        let _child = parent.split("bot");
        let mut p1 = before;
        assert_eq!(parent.next_u32(), p1.next_u32());
    }
}
