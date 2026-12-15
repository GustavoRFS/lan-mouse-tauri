# Nix Flake Usage

## Run

```bash
nix run github:feschber/lan-mouse

# With params
nix run github:feschber/lan-mouse -- --help

```

The desktop package uses Tauri and builds its React frontend from `ui/`. NixOS
packaging is currently deprioritized during the Linux and Windows migration
pass; the package still references the retired GTK4/libadwaita frontend, and
its npm dependencies are not vendored for an offline build. See
[`docs/tauri-migration-status.md`](../docs/tauri-migration-status.md) for the
steps to resume it.

The package currently runs `npm ci` during its build. Its npm dependency cache
has not yet been vendored, so builds in Nix sandboxes without network access
need that packaging follow-up before they can complete.

## Home-manager module

Add input:

```nix
inputs = {
    lan-mouse.url = "github:feschber/lan-mouse";
}
```

Optional: add [our binary cache](https://app.cachix.org/cache/lan-mouse) to allow a faster package install.

```nix
nixConfig = {
    extra-substituters = [
        "https://lan-mouse.cachix.org/"
    ];
    extra-trusted-public-keys = [
      "lan-mouse.cachix.org-1:KlE2AEZUgkzNKM7BIzMQo8w9yJYqUpor1CAUNRY6OyM="
    ];
};
```

Enable lan-mouse:

``` nix
{
  inputs,
  ...
}: {
  # Add the Home Manager module
  imports = [inputs.lan-mouse.homeManagerModules.default];

  programs.lan-mouse = {
    enable = true;
    # systemd = false;
    # package = inputs.lan-mouse.packages.${pkgs.stdenv.hostPlatform.system}.default
    # Optional configuration in nix syntax, see config.toml for available options
    # settings = { };
    };
  };
}

```
