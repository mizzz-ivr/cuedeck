# CueDeck

Windows x64 用の Rust 製ゲーム録画ビューアー。録画一覧から動画を選び、イベント直前にジャンプしてクリップを切り出せます。動画のアップロードやアカウント登録は不要です。

## はじめに

1. [Releases](https://github.com/mizzz-ivr/cuedeck/releases/latest) から Setup-x64 版をインストールし、スタートメニューで CueDeck を起動します。署名なしのバイナリです。SHA256SUMS.txt で整合性を確認できます。ZIP 版は展開して cuedeck.exe を実行します。
2. 信頼できる、書き込み可能なローカル録画フォルダーを選択します。変更はスタートメニューの「録画フォルダーを変更」から。直下と1階層下の MP4 / MKV / MOV / M4V / WebM が対象です。H.264 + AAC 推奨。再生可否はブラウザーとコーデックに依存します。
3. Chrome または Edge で開く画面の左が録画一覧、右がイベントです。中央で再生し、M でマークを追加できます。マークはブラウザー内に保存されます。必要に応じて CSV で保管してください。
4. I と O で開始と終了を指定し、区間を確認して書き出します。最長30分。Clips に H.264 / AAC の MKV を新規作成します。全音声トラック、先頭のみ、無音を選択できます。書き出しには [FFmpeg](https://ffmpeg.org/download.html) の libx264 対応版が別途必要です。ffmpeg.exe を PATH または cuedeck.exe と同じ場所に置いて起動し直してください。

## 録画と音声

- Streamlabs Desktop を起動して使用するシーンを選択し、CueDeck 右上の Streamlabs から録画を操作します。内蔵のローカル API を使うため専用プラグインは不要です。バージョンによって接続できない場合があります。OBS Studio は保存済みファイルの読み込みに対応します。
- 音源ごとの割り当ては録画・配信・リプレイ停止中に変更します。先に Streamlabs の詳細出力設定で録画トラック 1〜4 を有効にして、ゲーム音を 1+2、通話を 1+3、マイクを 1+4 にすると、1 は全体ミックスになります。個別のアプリ音声ソースを用意し、デスクトップ音声の二重取りに注意してください。割り当ては Streamlabs の配信にも影響します。
- 配布版は VC 監視、画面キャプチャの追加、ゲームへの自動切替を行いません。録画には選択中のシーンがそのまま使われます。映り込みと参加者の同意を確認してください。
- Stream Deck は任意です。CueDeck.streamDeckPlugin を開いてインストールし、マークや録画一覧のボタンを追加します。

## イベントとプライバシー

ファイル名や親フォルダー名などから VALORANT、原神、鳴潮、学マスを含む25タイトルを分類します。分類とキル検出は別機能です。VALORANT Tracker や Outplayed のローカルログが残っているときにイベント名と時刻を照合します。映像の自動解析はありません。録画名に YYYY-MM-DD HH-MM-SS の開始時刻を含めると照合しやすくなります。ログの形式、時計のずれ、一時停止などで欠落や誤差が生じます。

録画フォルダーの CueDeck.timeline.html にはファイル名・イベント時刻などが含まれます。公開しないでください。設定は %LOCALAPPDATA%\CueDeck に保存され、アンインストールしても録画と設定は残ります。操作用の接続はこの PC 内だけで有効です。再読み込みなどで「再生のみ」になったらアプリを開き直してください。

## ビルド

Windows x64、Rust stable MSVC、Visual Studio C++ Build Tools、Windows SDK、PowerShell 7 を使用します。配布物の生成には日本語言語ファイル付き Inno Setup 6 が必要です。

~~~powershell
cargo test --locked
cargo build --release --locked
.\package.ps1
~~~

## オーディオキー

- Output switch は EDIFIER QR30 と INZONE Buds - Game を切り替え、現在選択中の出力を表示します。個別に選ぶキーもあります。Windows の既定とマルチメディアの出力が対象で、通信用の既定は変更しません。特定の出力を指定したアプリは切り替わりません。デバイスの接続状態と Windows のバージョンに依存します。
- Chat Mic は TC-HELICON GoXLR の Chat Mic 入力をミュートまたは解除します。TALK はミュート解除、MUTED はミュート中です。Discordアプリのミュート表示、Broadcast Stream Mix、他のマイクは連動しません。対象機材のない環境では音声キーを使わず、ビューアー単体で利用できます。

## コマンドライン

| オプション | 動作 |
| --- | --- |
| 引数なし、または --review | 一覧を更新して開く |
| --folder | 録画フォルダーを選択 |
| --index | 一覧を更新するだけ |
| --mark | 録画中の時刻を保存 |
| --qr30 / --buds | Windows の既定の再生デバイスを選択 |
| --mic | GoXLR Chat Mic のミュートを切り替え |
| --diagnose | 既定のデバイス名、マイクの状態、イベント件数を %LOCALAPPDATA%\CueDeck\diagnose.txt に保存 |

## ライセンス

[MIT](LICENSE) で提供しています。このソフトは各社の公式製品ではありません。バイナリを配布する場合は各依存ライブラリのライセンス・著作権表示も同梱してください。
