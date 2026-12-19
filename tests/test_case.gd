# {
#   "責務": { "TestCase": "テストの基底クラスとして、失敗内容を蓄積して報告できるようにする" },
#   "フィールド": { "failures": "失敗したテストの説明メッセージの配列" },
#   "処理": ["check で条件を評価する", "条件が偽なら failures に記録する"],
#   "補足": ["class_name は付けない（--script 実行時に res:// パスで読み込むため）"]
# }
extends RefCounted

# 失敗した検査のメッセージを保持する配列
var failures: Array[String] = []

# {
#   "責務": { "check": "条件が真であることを検査し、偽なら失敗として記録する" },
#   "処理": ["条件を評価する", "偽なら message を failures に追加する"],
#   "引数": {
#     "cond": "検査する条件",
#     "message": "失敗時に表示する説明"
#   },
#   "戻り値": [],
#   "副作用": { "failures": "条件が偽のとき message を追加する" }
# }
func check(cond: bool, message: String) -> void:
	# 条件が偽なら失敗を記録する
	if not cond:
		failures.append(message)
