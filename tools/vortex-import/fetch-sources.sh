#!/usr/bin/env bash
# Baixa as revisões fixadas em sources.txt para um cache persistente.
# Só vêm os arquivos de texto que o extrator lê: pacotes montados (.zip) e imagens
# das extensões nunca são baixados.
# Uso: tools/vortex-import/fetch-sources.sh [DIR_DO_CACHE]
set -euo pipefail
HERE="$(cd "$(dirname "$0")" && pwd)"
CACHE="${1:-${XDG_CACHE_HOME:-$HOME/.cache}/peligames/vortex-sources}"
export GIT_TERMINAL_PROMPT=0
mkdir -p "$CACHE"
while read -r repo rev; do
  [[ -z "${repo:-}" || "$repo" == \#* ]] && continue
  dest="$CACHE/$repo"
  if [[ -f "$dest/.revision" && "$(cat "$dest/.revision")" == "$rev" ]]; then
    continue
  fi
  echo "baixando $repo@$rev" >&2
  tmp="$(mktemp -d "$CACHE/.baixando-XXXXXX")"
  trap 'rm -rf "${tmp:?}"' EXIT
  # Do Vortex, somente as extensões de jogos.
  root=""
  [[ "$repo" == "Nexus-Mods/Vortex" ]] && root="/extensions/games/**/"
  git -C "$tmp" init --quiet
  git -C "$tmp" remote add origin "https://github.com/$repo"
  git -C "$tmp" config remote.origin.promisor true
  git -C "$tmp" config remote.origin.partialclonefilter blob:none
  git -C "$tmp" sparse-checkout set --no-cone "${root}*.js" "${root}*.ts" "${root}*.tsx" "${root}*.json"
  git -C "$tmp" fetch --quiet --depth 1 --filter=blob:none origin "$rev"
  git -C "$tmp" -c advice.detachedHead=false checkout --quiet FETCH_HEAD
  rm -rf "${tmp:?}/.git" "${dest:?}"
  mkdir -p "$(dirname "$dest")"
  mv "$tmp" "$dest"
  echo "$rev" > "$dest/.revision"
  trap - EXIT
done < "$HERE/sources.txt"
echo "$CACHE"
