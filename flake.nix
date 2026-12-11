{
  description = "Desktop web browser";

  inputs.nixpkgs.url = "github:NixOS/nixpkgs/nixos-unstable";

  outputs =
    { nixpkgs, ... }:
    let
      system = "x86_64-linux";
      pkgs = nixpkgs.legacyPackages.${system};
      wpewebkit = pkgs.callPackage ./nix/wpewebkit.nix { };
      # gpui 0.3 uses std's DropGuard, stable since Rust 1.100; nixpkgs' default is still 1.99.
      rustPackages = pkgs.rustPackages_1_100;
      browser = pkgs.callPackage ./nix/browser.nix {
        inherit wpewebkit;
        inherit (rustPackages) rustPlatform;
      };
    in
    {
      packages.${system} = {
        inherit wpewebkit browser;
        default = browser;
      };

      devShells.${system}.default = pkgs.mkShell {
        packages = [
          rustPackages.cargo
          rustPackages.rustc
          rustPackages.clippy
          rustPackages.rustfmt
        ];
      };
    };
}
