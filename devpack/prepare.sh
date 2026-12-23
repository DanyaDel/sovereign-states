#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")"
pack=$PWD
mkdir -p ../minecraft-mod/run/mods
cd ../minecraft-mod/run/mods
while read -r url; do
    file=${url##*/}
    if [[ ! -e "$file" ]]; then
        curl -fSL --retry 3 "$url" -o "$file.part"
        grep -F "  $file" "$pack/sha256sums" | sed 's/$/.part/' | sha256sum -c
        mv "$file.part" "$file"
    fi
done < "$pack/urls"
sha256sum -c "$pack/sha256sums"
diff <(cut -c67- "$pack/sha256sums" | LC_ALL=C sort) <(printf '%s\n' *.jar | LC_ALL=C sort)
