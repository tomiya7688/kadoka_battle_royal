//! br_core: バトルロワイヤルの純粋なゲームロジック（描画・Godot・ネットワークに依存しない）。

#![forbid(unsafe_code)]

pub mod ballistics;
pub mod bot;
pub mod collision;
pub mod config;
pub mod damage;
pub mod loot;
pub mod map;
pub mod map_data;
pub mod match_state;
pub mod movement;
pub mod position;
pub mod protocol;
pub mod ring_map;
pub mod rng;
pub mod storm;
pub mod underwater;
pub mod units;
pub mod world;
pub mod weapons;
