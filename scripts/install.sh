#!/bin/bash
# Mind Note installer: copies the app into /Applications and opens it.
set -e
DIR="$(cd "$(dirname "$0")" && pwd)"
APP="Mind Note.app"
if [ ! -d "$DIR/$APP" ]; then
  echo "「$APP」が見つかりません。zip を展開したフォルダの中で実行してください。" >&2
  exit 1
fi
osascript -e 'quit app "Mind Note"' >/dev/null 2>&1 || true
pkill -x mind-note >/dev/null 2>&1 || true
rm -rf "/Applications/$APP"
ditto "$DIR/$APP" "/Applications/$APP"
# downloaded from the internet and not notarized: clear the quarantine flag so macOS will open it
xattr -dr com.apple.quarantine "/Applications/$APP" 2>/dev/null || true
# refresh the Finder / Dock icon cache for the new icon
touch "/Applications/$APP"
killall Dock >/dev/null 2>&1 || true
touch "/Applications/$APP"
open "/Applications/$APP"
echo "Mind Note を入れました。メニューバーに常駐し、⌃⇧A（Control+Shift+A）で呼び出せます。"
