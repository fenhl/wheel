#!/usr/bin/env pwsh

function ThrowOnNativeFailure {
    if (-not $?)
    {
        throw 'Native Failure'
    }
}

cargo check
ThrowOnNativeFailure

cargo msrv --manifest-path=crate/wheel/Cargo.toml verify
ThrowOnNativeFailure

cargo check --manifest-path=crate/wheel/Cargo.toml --no-default-features
ThrowOnNativeFailure

cargo check --manifest-path=crate/wheel/Cargo.toml --no-default-features --features=github
ThrowOnNativeFailure

cargo check --manifest-path=crate/wheel/Cargo.toml --no-default-features --features=racetime
ThrowOnNativeFailure

cargo check --manifest-path=crate/wheel/Cargo.toml --all-features
ThrowOnNativeFailure

cargo doc
ThrowOnNativeFailure

cargo doc --all-features
ThrowOnNativeFailure

wsl nix build --no-link
ThrowOnNativeFailure
