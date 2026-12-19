# {
#   "責務": { "TestRunner": "res://tests 直下の *_test.gd を実行し、結果を集計して終了コードを決める" },
#   "処理": [
#     "tests 直下の *_test.gd を列挙する",
#     "各ファイルを load して new() する",
#     "test_ で始まるメソッドを1件ずつ実行する",
#     "ok/ng の件数を表示する",
#     "失敗が1件でもあれば終了コード1、無ければ0で終了する"
#   ],
#   "補足": ["外部アドオンは使わない", "実行: godot --headless --script tests/run_tests.gd"]
# }
extends SceneTree

# {
#   "責務": { "_init": "テストの列挙・実行・集計・終了を一括で行う（SceneTree の起動時に呼ばれる）" },
#   "処理": [
#     "tests ディレクトリを開く",
#     "*_test.gd を列挙して各テストファイルを実行する",
#     "ok/ng 件数を表示する",
#     "終了コードを決めて quit する"
#   ],
#   "引数": {},
#   "戻り値": [],
#   "副作用": { "終了": "quit で Godot を終了する" }
# }
func _init() -> void:
	# テストディレクトリを開く
	var dir := DirAccess.open("res://tests")
	if dir == null:
		print("ERROR: res://tests を開けません")
		quit(1)
		return

	# 件数の集計用
	var ok_count := 0
	var ng_count := 0

	# ファイル名を列挙する
	dir.list_dir_begin()
	var file_name := dir.get_next()
	while file_name != "":
		if not dir.current_is_dir() and file_name.ends_with("_test.gd"):
			var path := "res://tests/" + file_name
			var counts := _run_file(path)
			ok_count += counts[0]
			ng_count += counts[1]
		file_name = dir.get_next()
	dir.list_dir_end()

	print("結果: ok=%d ng=%d" % [ok_count, ng_count])
	if ng_count > 0:
		quit(1)
	else:
		quit(0)

# {
#   "責務": { "_run_file": "1つのテストファイル内の test_ メソッドを順に実行し、ok/ng 件数を返す" },
#   "処理": [
#     "スクリプトを load して各テストメソッドごとに new() する",
#     "test_ で始まるメソッドを呼び出す",
#     "failures が空なら ok、空でなければ ng として表示する"
#   ],
#   "引数": { "path": "テストスクリプトの res:// パス" },
#   "戻り値": { "counts": "[ok件数, ng件数] の配列" },
#   "副作用": { "標準出力": "各テストの結果を表示する" },
#   "エラー": { "読み込み失敗": "スクリプトを読めない場合は ng として数える" }
# }
func _run_file(path: String) -> Array:
	# 読み込めないファイルは ng として扱う
	var script: Script = load(path)
	if script == null:
		print("ng %s: 読み込み失敗" % path)
		return [0, 1]

	var ok := 0
	var ng := 0
	# メソッド一覧から test_ で始まるものだけを対象にする
	for method in script.get_script_method_list():
		var name: String = method["name"]
		if not name.begins_with("test_"):
			continue
		# テストごとに新しいインスタンスを使い、失敗を混ぜないようにする
		var instance = script.new()
		instance.call(name)
		if instance.failures.is_empty():
			ok += 1
			print("ok %s::%s" % [path, name])
		else:
			ng += 1
			print("ng %s::%s" % [path, name])
			for message in instance.failures:
				print("  失敗: %s" % message)
	return [ok, ng]
