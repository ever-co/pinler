#!/bin/sh
set -eu
target=$1
mkdir -p "$target"
if command -v dpkg-query >/dev/null 2>&1; then
  printf 'package\tversion\tcopyright_file\n' > "$target/os-packages.tsv"
  dpkg-query -W -f='${db:Status-Abbrev}\t${Package}\t${Version}\n' | awk -F '\t' '$1 ~ /^ii/ {print $2 "\t" $3}' |
    while IFS="$(printf '\t')" read -r name version; do
      notice="/usr/share/doc/$name/copyright"
      if [ ! -f "$notice" ]; then notice=""; fi
      printf '%s\t%s\t%s\n' "$name" "$version" "$notice"
    done >> "$target/os-packages.tsv"
elif [ -r /lib/apk/db/installed ]; then
  printf 'package\tversion\tdeclared_license\n' > "$target/os-packages.tsv"
  awk '
    BEGIN {RS=""; FS="\n"}
    {
      name=version=license=""
      for (i=1; i<=NF; i++) {
        if ($i ~ /^P:/) name=substr($i,3)
        if ($i ~ /^V:/) version=substr($i,3)
        if ($i ~ /^L:/) license=substr($i,3)
      }
      if (name != "") print name "\t" version "\t" license
    }
  ' /lib/apk/db/installed >> "$target/os-packages.tsv"
else
  echo 'Unsupported image package database.' >&2
  exit 1
fi
test "$(wc -l < "$target/os-packages.tsv")" -gt 1
