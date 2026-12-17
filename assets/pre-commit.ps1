#!/usr/bin/env pwsh

cargo check
if (-not $?)
{
    throw 'Native Failure'
}

cargo msrv --manifest-path=crate/wheel/Cargo.toml verify
if (-not $?)
{
    throw 'Native Failure'
}

cargo check --manifest-path=crate/wheel/Cargo.toml --no-default-features
if (-not $?)
{
    throw 'Native Failure'
}

cargo check --manifest-path=crate/wheel/Cargo.toml --no-default-features --features=github
if (-not $?)
{
    throw 'Native Failure'
}

cargo check --manifest-path=crate/wheel/Cargo.toml --no-default-features --features=racetime
if (-not $?)
{
    throw 'Native Failure'
}

cargo check --manifest-path=crate/wheel/Cargo.toml --all-features
if (-not $?)
{
    throw 'Native Failure'
}

cargo doc
if (-not $?)
{
    throw 'Native Failure'
}

cargo doc --all-features
if (-not $?)
{
    throw 'Native Failure'
}

wsl nix build --no-link
if (-not $?)
{
    throw 'Native Failure'
}
