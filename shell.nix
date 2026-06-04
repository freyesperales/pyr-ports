# Entorno de build autocontenido: provee rustc + cargo vía nixpkgs.
# Uso: nix-shell --run "cargo build --release"
{ pkgs ? import <nixpkgs> { } }:
pkgs.mkShell {
  packages = [ pkgs.rustc pkgs.cargo ];
}
