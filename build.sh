#!/usr/bin/env bash
# Compila portwarden en su propio entorno Nix (rustc/cargo vía shell.nix).
# Si ya tienes cargo en el PATH, lo usa directo.
set -euo pipefail

cd "$(dirname "$0")"

if command -v cargo >/dev/null 2>&1; then
  echo ">> cargo build --release (toolchain del sistema)"
  cargo build --release
else
  echo ">> cargo build --release (nix-shell)"
  export PATH="/nix/var/nix/profiles/default/bin:$PATH"
  nix-shell --run "cargo build --release"
fi

echo ">> binario:"
ls -lh target/release/portwarden
