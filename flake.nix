{
  description = "Ginrose and Ginrose Studio: Roblox and Roblox Studio launchers for Linux, built around Rosemary";

  inputs = {
    nixpkgs.url = "github:NixOS/nixpkgs/nixos-unstable";
    # ginrose-rosemary, Ginrose's fork of Rosemary, as the Flatpaks ship.
    # Point it at github:microlift/rosemary for the upstream one.
    rosemary = {
      url = "github:nunreasonable/ginrose-rosemary?ref=refs/tags/ginrose-26.1.1.0";
      inputs.nixpkgs.follows = "nixpkgs";
    };
  };

  outputs =
    { nixpkgs, rosemary, ... }:
    let
      systems = [
        "x86_64-linux"
        "aarch64-linux"
      ];
      build =
        pkgs: flavor:
        pkgs.callPackage ./packaging/nix/package.nix {
          inherit flavor;
          rosemary = rosemary.packages.${pkgs.stdenv.hostPlatform.system}.default;
        };
    in
    {
      packages = nixpkgs.lib.genAttrs systems (
        system:
        let
          pkgs = nixpkgs.legacyPackages.${system};
        in
        rec {
          ginrose = build pkgs "ginrose";
          ginrose-studio = build pkgs "ginrose-studio";
          default = ginrose;
        }
      );

      overlays.default = final: prev: {
        ginrose = build final "ginrose";
        ginrose-studio = build final "ginrose-studio";
      };
    };
}
