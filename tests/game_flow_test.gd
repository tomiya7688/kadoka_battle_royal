# {
#   "責務": { "GameFlowTest": "GameFlow が試合イベントを HUD と LootView へ振り分ける配線を検査する" },
#   "処理": [
#     "build_views で HUD と LootView が作られることを検査する",
#     "eliminated のイベントが HUD の撃破表示を1件増やすことを検査する"
#   ],
#   "補足": ["シーンツリーに入れずに生成して検査する（_ready を通さず build_views を直接呼ぶ）"]
# }
extends "res://tests/test_case.gd"

# 検査で使う GameFlow のスクリプト
const FLOW_SCRIPT := preload("res://scripts/game/game_flow.gd")

# {
#   "責務": { "test_eliminated_reaches_hud": "eliminated のイベントが HUD の撃破表示に届くことを検査する" },
#   "処理": [
#     "GameFlow を生成し build_views で表示を作る",
#     "eliminated のイベントを dispatch_event に渡す",
#     "HUD の撃破表示が1件増え、文字列が一致することを検査する"
#   ],
#   "引数": {},
#   "戻り値": [],
#   "副作用": { "failures": "検査が失敗すると記録される" }
# }
func test_eliminated_reaches_hud() -> void:
	var flow = FLOW_SCRIPT.new()
	flow.build_views()
	check(flow._hud != null and flow._loot_view != null, "build_views で HUD と LootView が作られる")
	flow.dispatch_event({"type": "eliminated", "victim": 3, "killer": 1})
	check(flow._hud._feed.size() == 1, "eliminated で撃破表示が1件増える")
	check(flow._hud._feed[0]["text"] == "P1 → P3 撃破", "撃破表示の文字列が HUD に渡る")
	flow.free()
