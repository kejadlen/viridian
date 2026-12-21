{
  description = "viridian dev shell";

  inputs = {
    nixpkgs.url = "github:NixOS/nixpkgs/nixos-unstable";
    rust-overlay = {
      url = "github:oxalica/rust-overlay";
      inputs.nixpkgs.follows = "nixpkgs";
    };
  };

  outputs =
    { nixpkgs, rust-overlay, ... }:
    let
      forAllSystems = nixpkgs.lib.genAttrs [
        "aarch64-darwin"
        "x86_64-darwin"
        "aarch64-linux"
        "x86_64-linux"
      ];
    in
    {
      devShells = forAllSystems (
        system:
        let
          pkgs = import nixpkgs {
            inherit system;
            overlays = [ rust-overlay.overlays.default ];
          };
          # grcov looks for llvm-profdata in the toolchain's sysroot, so
          # llvm-tools has to ship with rustc rather than come from nixpkgs.
          rust = pkgs.rust-bin.stable.latest.default.override {
            extensions = [ "llvm-tools-preview" ];
          };
        in
        {
          default = pkgs.mkShell {
            packages = [
              rust
              pkgs.bc
              pkgs.cargo-mutants
              pkgs.grcov
              pkgs.jq
              pkgs.just
              pkgs.nodejs
            ];
          };
        }
      );

      formatter = forAllSystems (system: nixpkgs.legacyPackages.${system}.nixfmt);
    };
}
