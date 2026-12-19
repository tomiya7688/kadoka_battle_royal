//! 鍵の生成と接続トークンの発行（design.md 8.2・8.4、W4-3）。
//!
//! 鍵は 32 バイトの生のバイト列で、トークンは `renet_netcode` の `ConnectToken` を
//! `write` で書いたバイト列を base64（標準・パディングあり）にしたものです。
//! 鍵とトークンの本体はログに出しません。

use std::fs::{self, OpenOptions};
use std::io::Write;
use std::net::SocketAddr;
use std::path::Path;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use base64::Engine as _;
#[cfg(unix)]
use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};

use renet_netcode::{generate_random_bytes, ConnectToken, NETCODE_KEY_BYTES};

/// 秘密鍵のバイト数（netcode の鍵長に合わせる）。
pub const KEY_LEN: usize = NETCODE_KEY_BYTES;

/// 接続トークンが指すタイムアウト秒数（server.toml の net.timeout_s の既定値と同じ）。
const DEFAULT_TIMEOUT_S: i32 = 10;

/// 鍵ファイルの権限（Linux。所有者だけが読み書きできる）。
#[cfg(unix)]
const KEY_FILE_MODE: u32 = 0o600;

/// 接続トークンの有効期限の上限（秒）。30 日。
const MAX_TTL_SECS: u64 = 30 * 24 * 3600;

/*
{
  "責務": { "keygen": "32 バイトの乱数の秘密鍵を新しいファイルへ書く" },
  "処理": [
    "OS の乱数で 32 バイトの鍵を作る",
    "既存のファイルを上書きしないよう create_new で開く（Linux は作成時に 0600 を指定）",
    "鍵を書き、Linux では権限を 0600 に設定する",
    "書き込みに失敗したら作りかけのファイルを消す"
  ],
  "引数": { "out": "出力先のファイルパス" },
  "戻り値": { "result": "成功なら Ok(())" },
  "エラー": {
    "既存のファイル": "同じパスにファイルがあるとエラー（上書きしない）",
    "書き込み失敗": "ファイルを作れない、または書けないとエラー"
  },
  "副作用": { "ファイル": "out に 32 バイトの鍵を書く（Linux は権限 0600）" },
  "補足": ["Windows では権限を設定しない（ユーザーのフォルダ内に作られる前提）"]
}
*/
/// 秘密鍵を新しいファイルとして作る。
///
/// 引数: `out` 出力先のファイルパス。
/// 戻り値: 成功なら `Ok(())`。
/// エラー: 既存のファイルがある、または作成・書き込みに失敗した場合。
pub fn keygen(out: &Path) -> Result<(), String> {
    // 鍵は OS の乱数で作る（renet_netcode の OsRng）
    let key: [u8; KEY_LEN] = generate_random_bytes();

    let mut opts = OpenOptions::new();
    opts.write(true).create_new(true);
    // Linux は作成の時点から 0600 にして、広い権限の期間を作らない
    #[cfg(unix)]
    opts.mode(KEY_FILE_MODE);

    let mut file = opts.open(out).map_err(|e| {
        if e.kind() == std::io::ErrorKind::AlreadyExists {
            format!("既存のファイルがあるため上書きしません: {}", out.display())
        } else {
            format!("鍵ファイルを作れません ({}): {e}", out.display())
        }
    })?;

    // 書けなかった場合は作りかけのファイルを残さない
    if let Err(e) = file.write_all(&key) {
        drop(file);
        let _ = fs::remove_file(out);
        return Err(format!("鍵ファイルを書けません ({}): {e}", out.display()));
    }
    drop(file);

    // umask の影響を消して、Linux では確実に 0600 にする
    #[cfg(unix)]
    fs::set_permissions(out, fs::Permissions::from_mode(KEY_FILE_MODE)).map_err(|e| {
        format!("鍵ファイルの権限を設定できません ({}): {e}", out.display())
    })?;

    Ok(())
}

/*
{
  "責務": { "read_private_key": "鍵ファイルを読み、32 バイトの秘密鍵として返す" },
  "処理": [
    "ファイルを全部読む",
    "長さがちょうど 32 バイトか確かめる",
    "配列に変換して返す"
  ],
  "引数": { "path": "鍵ファイルのパス" },
  "戻り値": { "key": "32 バイトの秘密鍵" },
  "エラー": {
    "読めない": "ファイルがない、または読めない",
    "長さ違い": "32 バイトでない（エラーの文に鍵の中身は含めない）"
  },
  "補足": ["W4-5 の UDP サーバーも、起動時にこの関数で鍵を読む"]
}
*/
/// 鍵ファイルを読んで 32 バイトの秘密鍵を返す。
///
/// 引数: `path` 鍵ファイルのパス。
/// 戻り値: 32 バイトの秘密鍵。
/// エラー: 読めない場合、または長さが 32 バイトでない場合。
pub fn read_private_key(path: &Path) -> Result<[u8; KEY_LEN], String> {
    let bytes = fs::read(path)
        .map_err(|e| format!("鍵ファイルを読めません ({}): {e}", path.display()))?;
    // 長さは固定。違えば鍵として使えない
    <[u8; KEY_LEN]>::try_from(bytes.as_slice()).map_err(|_| {
        format!(
            "鍵ファイルの長さが {KEY_LEN} バイトではありません ({})",
            path.display()
        )
    })
}

/*
{
  "責務": { "parse_ttl_secs": "有効期限の文字列（例: 24h、30m、90s、3600）を秒数に直す" },
  "処理": [
    "末尾の単位（s・m・h・d）を見る。単位がなければ秒とみなす",
    "数字部分を整数として読む",
    "0 秒や上限超えを拒否する"
  ],
  "引数": { "text": "有効期限の文字列" },
  "戻り値": { "secs": "有効期限の秒数（1 以上、上限以下）" },
  "エラー": {
    "形式違い": "数字でない、単位が不明、空文字列",
    "範囲外": "0 以下、または 30 日を超える"
  }
}
*/
/// 有効期限の文字列を秒数に直す。
///
/// 引数: `text` 例 "24h"、"30m"、"90s"、"3600"。
/// 戻り値: 秒数。
/// エラー: 形式が不正、または 1 秒から 30 日の範囲外。
pub fn parse_ttl_secs(text: &str) -> Result<u64, String> {
    let text = text.trim();
    // 末尾が数字なら単位なし（秒）
    let (digits, unit_secs) = match text.chars().last() {
        Some('s') => (&text[..text.len() - 1], 1),
        Some('m') => (&text[..text.len() - 1], 60),
        Some('h') => (&text[..text.len() - 1], 3600),
        Some('d') => (&text[..text.len() - 1], 24 * 3600),
        Some(c) if c.is_ascii_digit() => (text, 1),
        _ => return Err(format!("有効期限の形式が不正です: {text}（例: 24h、30m）")),
    };
    let n: u64 = digits
        .parse()
        .map_err(|_| format!("有効期限の数字が不正です: {text}"))?;
    let secs = n
        .checked_mul(unit_secs)
        .ok_or_else(|| format!("有効期限が大きすぎます: {text}"))?;
    if secs == 0 || secs > MAX_TTL_SECS {
        return Err(format!(
            "有効期限は 1 秒以上 30 日以下で指定してください: {text}"
        ));
    }
    Ok(secs)
}

/*
{
  "責務": { "random_client_id": "接続トークンに入れるクライアント ID を乱数で作る" },
  "処理": ["OS の乱数で 8 バイトを作る", "0 なら 1 に直す（0 は使わない）"],
  "戻り値": { "id": "クライアント ID（0 以外）" }
}
*/
/// 接続トークン用のクライアント ID を作る。
///
/// 戻り値: 0 以外の乱数の ID。
pub fn random_client_id() -> u64 {
    let id = u64::from_le_bytes(generate_random_bytes::<8>());
    // 0 は使わない（識別できなくなるため）
    if id == 0 {
        1
    } else {
        id
    }
}

/*
{
  "責務": { "issue_token": "鍵ファイルを使って有効期限つきの接続トークンを発行し、base64 文字列で返す" },
  "処理": [
    "鍵ファイルを読む",
    "現在時刻を取る",
    "build_token で ConnectToken を作る",
    "encode_token でバイト列にし、base64 にする"
  ],
  "引数": {
    "key_path": "秘密鍵ファイルのパス",
    "server_addr": "クライアントが接続するサーバーのアドレス（public_addr または bind）",
    "protocol_id": "クライアント互換番号",
    "expire_secs": "トークンの有効秒数",
    "client_id": "クライアント ID"
  },
  "戻り値": { "token": "base64 の接続トークン（標準出力に出す）" },
  "エラー": {
    "鍵の読込": "read_private_key と同じ",
    "時刻": "システム時刻が UNIX エポック以前",
    "トークン作成": "renet_netcode がトークンを作れない"
  },
  "補足": ["トークン本体は返すだけで、ログには出さない"]
}
*/
/// 接続トークンを発行して base64 の文字列で返す。
///
/// 引数: `key_path` 秘密鍵ファイル。`server_addr` サーバーのアドレス。`protocol_id` 互換番号。
///       `expire_secs` 有効秒数。`client_id` クライアント ID。
/// 戻り値: base64 の接続トークン。
/// エラー: 鍵の読込、時刻の取得、トークン生成の失敗。
pub fn issue_token(
    key_path: &Path,
    server_addr: SocketAddr,
    protocol_id: u64,
    expire_secs: u64,
    client_id: u64,
) -> Result<String, String> {
    let key = read_private_key(key_path)?;
    // 現在時刻は UNIX エポックからの経過で持つ（renet_netcode の基準）
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_err(|e| format!("システム時刻が不正です: {e}"))?;
    let token = build_token(now, &key, server_addr, protocol_id, expire_secs, client_id)?;
    let bytes = encode_token(&token)?;
    Ok(base64::engine::general_purpose::STANDARD.encode(bytes))
}

/*
{
  "責務": { "build_token": "指定した時刻と鍵で renet_netcode の ConnectToken を作る" },
  "処理": ["ConnectToken::generate を、タイムアウト既定値とユーザーデータなしで呼ぶ"],
  "引数": {
    "now": "発行時刻（UNIX エポックからの経過）",
    "key": "秘密鍵",
    "server_addr": "サーバーのアドレス",
    "protocol_id": "互換番号",
    "expire_secs": "有効秒数",
    "client_id": "クライアント ID"
  },
  "戻り値": { "token": "作った接続トークン" },
  "エラー": { "生成失敗": "renet_netcode がトークンを作れない" },
  "補足": ["テストで時刻を指定するために分けている"]
}
*/
/// 指定時刻と鍵で接続トークンを作る。
///
/// 引数: `now` 発行時刻。`key` 秘密鍵。`server_addr` サーバーのアドレス。
///       `protocol_id` 互換番号。`expire_secs` 有効秒数。`client_id` クライアント ID。
/// 戻り値: 接続トークン。
/// エラー: トークン生成の失敗。
fn build_token(
    now: Duration,
    key: &[u8; KEY_LEN],
    server_addr: SocketAddr,
    protocol_id: u64,
    expire_secs: u64,
    client_id: u64,
) -> Result<ConnectToken, String> {
    ConnectToken::generate(
        now,
        protocol_id,
        expire_secs,
        client_id,
        DEFAULT_TIMEOUT_S,
        vec![server_addr],
        None,
        key,
    )
    .map_err(|e| format!("接続トークンを作れません: {e}"))
}

/*
{
  "責務": { "encode_token": "接続トークンを renet_netcode の書式のバイト列にする" },
  "処理": ["メモリ上のバッファへ ConnectToken::write で書く"],
  "引数": { "token": "符号化する接続トークン" },
  "戻り値": { "bytes": "トークンのバイト列" },
  "エラー": { "書込失敗": "バッファへの書き込みが失敗する" }
}
*/
/// 接続トークンをバイト列にする。
///
/// 引数: `token` 符号化する接続トークン。
/// 戻り値: トークンのバイト列。
/// エラー: 書き込みの失敗。
fn encode_token(token: &ConnectToken) -> Result<Vec<u8>, String> {
    let mut buf = Vec::new();
    token
        .write(&mut buf)
        .map_err(|e| format!("接続トークンを書き出せません: {e}"))?;
    Ok(buf)
}

#[cfg(test)]
mod tests {
    //! 鍵生成・鍵読込・トークン発行・サーバーによる受理と拒否のテスト。

    use super::*;
    use std::net::UdpSocket;
    use std::path::PathBuf;

    use renet::{ConnectionConfig, RenetClient, RenetServer};
    use renet_netcode::{
        ClientAuthentication, NetcodeClientTransport, NetcodeServerTransport, ServerAuthentication,
        ServerConfig as NetcodeServerConfig,
    };

    /// テスト用の一時ディレクトリを作る（テストごとに別名）。
    ///
    /// 引数: `name` テストの名前。
    /// 戻り値: 空のディレクトリのパス。
    fn temp_dir(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "br_server_auth_{}_{}",
            name,
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).expect("一時ディレクトリを作る");
        dir
    }

    /// 現在時刻を UNIX エポックからの経過で返す。
    ///
    /// 戻り値: 現在時刻。
    fn now() -> Duration {
        SystemTime::now().duration_since(UNIX_EPOCH).expect("時刻")
    }

    #[test]
    #[cfg(unix)]
    fn keygen_writes_32_bytes_with_mode_0600() {
        // 作った鍵は 32 バイトで、権限は所有者だけ（0600）
        let dir = temp_dir("keygen_mode");
        let path = dir.join("server.key");
        keygen(&path).expect("鍵を作れる");
        let bytes = fs::read(&path).expect("読める");
        assert_eq!(bytes.len(), KEY_LEN);
        let mode = fs::metadata(&path).expect("メタデータ").permissions().mode();
        assert_eq!(mode & 0o777, 0o600);
    }

    #[test]
    fn keygen_refuses_to_overwrite_existing_file() {
        // 既存のファイルは上書きせず、中身を変えない
        let dir = temp_dir("keygen_exists");
        let path = dir.join("server.key");
        fs::write(&path, b"keep").expect("書ける");
        let err = keygen(&path).expect_err("既存ファイルは失敗");
        assert!(err.contains("上書きしません"));
        assert_eq!(fs::read(&path).expect("読める"), b"keep");
    }

    #[test]
    fn read_private_key_rejects_wrong_length() {
        // 32 バイト以外の鍵ファイルは拒否する
        let dir = temp_dir("key_len");
        let path = dir.join("short.key");
        fs::write(&path, [1u8; 31]).expect("書ける");
        assert!(read_private_key(&path).is_err());
        let missing = dir.join("missing.key");
        assert!(read_private_key(&missing).is_err());
    }

    #[test]
    fn parse_ttl_accepts_units_and_rejects_bad_input() {
        // 単位つきの値を秒に直し、不正な値は拒否する
        assert_eq!(parse_ttl_secs("24h"), Ok(86_400));
        assert_eq!(parse_ttl_secs("30m"), Ok(1_800));
        assert_eq!(parse_ttl_secs("90s"), Ok(90));
        assert_eq!(parse_ttl_secs("3600"), Ok(3_600));
        assert!(parse_ttl_secs("").is_err());
        assert!(parse_ttl_secs("0h").is_err());
        assert!(parse_ttl_secs("abc").is_err());
        assert!(parse_ttl_secs("1w").is_err());
        assert!(parse_ttl_secs("31d").is_err());
    }

    #[test]
    fn token_is_base64_of_connect_token_bytes() {
        // 発行したトークンは base64 で、復号すると ConnectToken として読める
        let dir = temp_dir("token_b64");
        let key_path = dir.join("server.key");
        keygen(&key_path).expect("鍵を作れる");
        let addr: SocketAddr = "127.0.0.1:7777".parse().expect("アドレス");
        let text = issue_token(&key_path, addr, 42, 600, 7).expect("発行できる");
        let bytes = base64::engine::general_purpose::STANDARD
            .decode(&text)
            .expect("base64 として復号できる");
        let parsed = ConnectToken::read(&mut bytes.as_slice()).expect("ConnectToken として読める");
        assert_eq!(parsed.client_id, 7);
        assert_eq!(parsed.protocol_id, 42);
        assert_eq!(parsed.server_addresses[0], Some(addr));
    }

    /// サーバー（UDP 127.0.0.1 の空きポート）を作り、待受アドレスを返す。
    ///
    /// 引数: `key` 秘密鍵。`protocol_id` 互換番号。
    /// 戻り値: (トランスポート, renet サーバー, 待受アドレス)。
    fn start_server(
        key: [u8; KEY_LEN],
        protocol_id: u64,
    ) -> (NetcodeServerTransport, RenetServer, SocketAddr) {
        let socket = UdpSocket::bind("127.0.0.1:0").expect("待受できる");
        socket.set_nonblocking(true).expect("非ブロッキング");
        let addr = socket.local_addr().expect("アドレス");
        let config = NetcodeServerConfig {
            current_time: now(),
            max_clients: 4,
            protocol_id,
            public_addresses: vec![addr],
            authentication: ServerAuthentication::Secure { private_key: key },
        };
        let transport = NetcodeServerTransport::new(config, socket).expect("サーバーを作れる");
        let server = RenetServer::new(ConnectionConfig::default());
        (transport, server, addr)
    }

    /// 接続を試み、一定の回数だけ両側を進めて結果を返す。
    ///
    /// 引数: `token` 接続トークン。`server` サーバー側の (トランスポート, renet)。
    /// 戻り値: 接続できたら true。
    fn try_connect(
        token: ConnectToken,
        server: &mut (NetcodeServerTransport, RenetServer),
    ) -> (bool, usize) {
        let client_socket = UdpSocket::bind("127.0.0.1:0").expect("クライアントが待受できる");
        client_socket.set_nonblocking(true).expect("非ブロッキング");
        let mut client_transport = NetcodeClientTransport::new(
            now(),
            ClientAuthentication::Secure {
                connect_token: token,
            },
            client_socket,
        )
        .expect("クライアントを作れる");
        let mut client = RenetClient::new(ConnectionConfig::default());

        let dt = Duration::from_millis(5);
        // 接続完了か上限回数まで進める（上限は約 5 秒分）
        for _ in 0..1000 {
            server.1.update(dt);
            if server.0.update(dt, &mut server.1).is_err() {
                // 拒否されたサーバー側のエラーは期待どおり。ループを抜けて結果を見る
                break;
            }
            server.0.send_packets(&mut server.1);

            client.update(dt);
            if client_transport.update(dt, &mut client).is_err() {
                break;
            }
            let _ = client_transport.send_packets(&mut client);

            if client.is_connected() {
                break;
            }
            std::thread::sleep(Duration::from_millis(1));
        }
        (client.is_connected(), server.0.connected_clients())
    }

    #[test]
    fn server_accepts_issued_token() {
        // 同じ鍵で発行したトークンは、renet_netcode のサーバーで受理される
        let dir = temp_dir("accept");
        let key_path = dir.join("server.key");
        keygen(&key_path).expect("鍵を作れる");
        let key = read_private_key(&key_path).expect("鍵を読める");
        let protocol_id = 99;
        let (transport, server, addr) = start_server(key, protocol_id);
        let mut pair = (transport, server);

        let text = issue_token(&key_path, addr, protocol_id, 60, 5).expect("発行できる");
        let bytes = base64::engine::general_purpose::STANDARD
            .decode(&text)
            .expect("復号できる");
        let token = ConnectToken::read(&mut bytes.as_slice()).expect("読める");

        let (connected, server_count) = try_connect(token, &mut pair);
        assert!(connected, "正しいトークンで接続できること");
        assert_eq!(server_count, 1);
    }

    #[test]
    fn server_rejects_expired_token() {
        // 有効期限が過ぎたトークンは拒否される
        let key = [7u8; KEY_LEN];
        let protocol_id = 99;
        let (transport, server, addr) = start_server(key, protocol_id);
        let mut pair = (transport, server);

        // 発行を 100 秒前にして、有効期間 10 秒なら既に期限切れ
        let issued = now().saturating_sub(Duration::from_secs(100));
        let token = build_token(issued, &key, addr, protocol_id, 10, 5).expect("作れる");

        let (connected, server_count) = try_connect(token, &mut pair);
        assert!(!connected, "期限切れは接続できないこと");
        assert_eq!(server_count, 0);
    }

    #[test]
    fn server_rejects_token_signed_with_other_key() {
        // 別の鍵で作ったトークンは拒否される
        let server_key = [1u8; KEY_LEN];
        let other_key = [2u8; KEY_LEN];
        let protocol_id = 99;
        let (transport, server, addr) = start_server(server_key, protocol_id);
        let mut pair = (transport, server);

        let token = build_token(now(), &other_key, addr, protocol_id, 60, 5).expect("作れる");

        let (connected, server_count) = try_connect(token, &mut pair);
        assert!(!connected, "別の鍵のトークンは接続できないこと");
        assert_eq!(server_count, 0);
    }
}
