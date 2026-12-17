{ pkgs ? import <nixpkgs> {} }:

pkgs.mkShellNoCC {
  packages = with pkgs; [
    gcc_multi
    binutils
    nasm
    gnumake
    python3
    qemu
    rustup
    gdb
  ];
}