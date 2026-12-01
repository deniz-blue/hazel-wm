#!/bin/sh
set -eu

out="$1"
name="hazel-$(uname -m)-linux"
stage="$out/$name"

mkdir -p "$stage"
cp target/release/hazel packaging/hazel-session packaging/hazel.desktop packaging/hazel-portals.conf LICENSE-MIT LICENSE-APACHE README.md "$stage/"
strip "$stage/hazel"
mkdir "$stage/data"
cp data/* "$stage/data/"
tar -C "$out" -czf "$out/$name.tar.gz" "$name"
rm -r "$stage"
(cd "$out" && sha256sum "$name.tar.gz" > SHA256SUMS)
