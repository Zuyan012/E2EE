#!/bin/sh
# Bangun PWA untuk relay di fly.toml, lalu pasang di GitHub Pages lewat cabang gh-pages.
#
#   sh alat/pasang-web.sh ["catatan tambahan untuk commit-nya"]
#
# PWA ada di alamat utama, dan halaman uji Tahap 0 di /tahap0/.
set -eu
cd "$(dirname "$0")/.."

HOST=$(sed -n 's/^ *CLIP_HOST = "\(.*\)"$/\1/p' fly.toml)
[ -n "$HOST" ] || { echo "CLIP_HOST tidak ada di fly.toml" >&2; exit 1; }

rm -rf dist
sh alat/bangun-web.sh "https://$HOST"
rm dist/_headers # GitHub Pages tidak membacanya
touch dist/.nojekyll
mkdir dist/tahap0
cp tahap0/index.html tahap0/manifest.webmanifest tahap0/icon.png dist/tahap0/

# Indeks sementara, supaya cabang dan berkas yang sedang kamu kerjakan tidak tersentuh.
GIT_INDEX_FILE=$(mktemp -u)
export GIT_INDEX_FILE
trap 'rm -f "$GIT_INDEX_FILE"' EXIT
(cd dist && git --git-dir=../.git --work-tree=. add -A .)
TREE=$(git write-tree)

git fetch -q origin gh-pages
if [ "$TREE" = "$(git rev-parse 'FETCH_HEAD^{tree}')" ]; then
  echo "tidak ada yang berubah di GitHub Pages"
  exit 0
fi
COMMIT=$(git commit-tree "$TREE" -p FETCH_HEAD -m "Pasang PWA dari $(git rev-parse --short HEAD) untuk $HOST" ${1:+-m "$1"})
git push origin "$COMMIT:refs/heads/gh-pages"
echo "terunggah; GitHub butuh sekitar satu menit untuk menayangkannya"
