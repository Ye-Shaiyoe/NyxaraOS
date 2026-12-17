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

#setelah itu jalankan 
#rustup default stable
#rustup target add i686-unknown-linux-gnu