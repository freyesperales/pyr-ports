#!/usr/bin/env bash
# Sincroniza el fuente desde el Desktop (Windows) a ~/code y compila en el
# devShell de Nix de PyrOS (que provee cargo/rustc).
set -euo pipefail

export PATH="/nix/var/nix/profiles/default/bin:$PATH"

SRC="/mnt/c/Users/freye/Desktop/Hackathon/pyr-ports"
DST="$HOME/code/pyr-ports"

echo ">> sync $SRC -> $DST"
mkdir -p "$DST/src"
cp "$SRC/Cargo.toml" "$DST/Cargo.toml"
cp "$SRC"/src/*.rs "$DST/src/"

cd "$DST"
echo ">> cargo build --release (vía nix develop ~/code/pyros)"
nix develop "$HOME/code/pyros" --command cargo build --release

echo ">> binario:"
ls -lh "$DST/target/release/pyr-ports"
