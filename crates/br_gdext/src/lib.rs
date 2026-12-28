//! br_gdext: Godot 4.4 から呼び出す GDExtension の入口。
//!
//! 各モジュールは後続の作業で埋める。ここではモジュール宣言と拡張の登録だけを行う。

// gdext が要求する宣言（ExtensionLibrary の登録）以外の unsafe を禁止する。
#![deny(unsafe_code)]

pub mod map_bridge;
pub mod map_data_bridge;
pub mod net_client;
pub mod world_bridge;

/// gdext の拡張登録だけを置くモジュール。`unsafe` の許可をここに限定する。
///
/// 処理: `ExtensionLibrary` の `unsafe impl` を宣言し、Godot の拡張入口を公開する。
/// 補足: `unsafe` が許されるのはこのモジュールの中だけで、他の場所では deny のまま。
#[allow(unsafe_code)]
mod entry {
    use godot::prelude::*;

    /// 拡張ライブラリを表す空の型。
    ///
    /// 処理: 拡張の識別子として使うだけで、状態を持たない。
    /// フィールド: なし。
    /// 補足: gdext の `ExtensionLibrary` 実装の対象型として必要。
    pub struct BrGdExtension;

    /// Godot 4.4 から読み込まれる拡張の登録。
    ///
    /// 処理: gdext の既定の初期化と終了処理を使う。
    /// 引数: なし。
    /// 戻り値: なし（トレイトの既定実装を使う）。
    /// 副作用: Godot の拡張初期化シーケンスに参加する。
    /// エラー: 初期化の失敗は gdext が Godot へ報告する。
    /// 補足: `unsafe impl` は gdext が要求する宣言であり、これ以外に unsafe は書かない。
    #[gdextension]
    unsafe impl ExtensionLibrary for BrGdExtension {}
}
