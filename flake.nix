{
  description = "Desktop web browser";

  inputs.nixpkgs.url = "github:NixOS/nixpkgs/nixos-unstable";

  outputs =
    { nixpkgs, ... }:
    let
      system = "x86_64-linux";
      pkgs = nixpkgs.legacyPackages.${system};
      wpewebkit = pkgs.callPackage ./nix/wpewebkit.nix { };
      browser = pkgs.callPackage ./nix/browser.nix { inherit wpewebkit; };
    in
    {
      packages.${system} = {
        inherit wpewebkit browser;
        default = browser;
      };

      devShells.${system}.default = pkgs.mkShell {
        packages = [
          pkgs.cargo
          pkgs.rustc
          pkgs.clippy
          pkgs.rustfmt
        ];
      };
    };
}
