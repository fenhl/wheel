#[global_allocator]
static GLOBAL: mimalloc::MiMalloc = mimalloc::MiMalloc;

use {
    std::{
        borrow::Cow,
        path::{
            Path,
            PathBuf,
        },
    },
    itertools::Itertools as _,
    tokio::{
        io,
        process::Command,
    },
    toml::toml,
    wheel::{
        process::AsyncCommandOutputExt as _,
        fs,
    },
};

include!(concat!(env!("OUT_DIR"), "/build_output.rs"));

#[derive(Clone, Copy, clap::ValueEnum)]
enum CrateKind {
    Bin,
    Lib,
}

#[derive(clap::Parser)]
#[clap(version)]
enum Args {
    //TODO `Add` subcommand to add dependencies with the expected version formatting
    New {
        kind: CrateKind,
        path: PathBuf,
        #[clap(long)]
        name: Option<String>,
    },
    //TODO `PreCommit` subcommand with common checks
}

#[derive(Debug, thiserror::Error)]
enum Error {
    #[error(transparent)] Git(#[from] gix::Error),
    #[error(transparent)] Io(#[from] wheel::io::Error),
    #[error(transparent)] Process(#[from] wheel::process::Error),
    #[error(transparent)] TomlDe(#[from] toml::de::Error),
    #[error(transparent)] TomlSer(#[from] toml::ser::Error),
    #[error("could not determine crate name from path, try specifying `--name`")]
    Name,
    #[error("failed to convert path to UTF-8")]
    NonUtf8Path(PathBuf),
    #[error("package name in manifest is not a string")]
    PackageNameType,
}

#[wheel::main]
async fn main(args: Args) -> Result<(), Error> {
    match args {
        Args::New { kind, mut path, name } => {
            if name.is_none()
                && let Ok(std::path::Component::Normal(name)) = path.components().exactly_one()
                && let Some(name) = name.to_str()
                && let Some(manifest) = match fs::read_to_string("Cargo.toml").await {
                    Ok(manifest) => Some(manifest),
                    Err(wheel::io::Error { inner, .. }) if inner.kind() == io::ErrorKind::NotFound => None,
                    Err(e) => return Err(e.into()),
                }
            {
                let manifest = manifest.parse::<toml::Table>()?;
                if !manifest.contains_key("workspace") {
                    let existing_crate_name = manifest["package"]["name"].as_str().ok_or(Error::PackageNameType)?;
                    let path = Path::new("crate").join(existing_crate_name);
                    fs::create_dir_all(&path).await?;
                    fs::rename("Cargo.toml", path.join("Cargo.toml")).await?;
                    fs::rename("src", path.join("src")).await?;
                    //TODO edit the existing crate's manifest to turn version, edition, rust-version, and (if applicable) lints into references to the workspace manifest
                    fs::write("Cargo.toml", &toml::to_string_pretty(&toml! {
                        [workspace]
                        members = ["crate/*"]
                        default-members = [(path.into_string().map_err(Error::NonUtf8Path)?)]
                        resolver = "3" //TODO always use newest

                        [workspace.package]
                        version = (manifest["package"]["version"].clone())
                        edition = (manifest["package"]["edition"].clone())
                        rust-version = (manifest["package"]["rust-version"].clone())

                        [workspace.lints.rust]
                        rust_2018_idioms = "deny"
                        unsafe_code = "forbid"
                        unused = "deny"
                        unused_crate_dependencies = "deny"
                        unused_import_braces = "deny"
                        unused_lifetimes = "deny"
                        unused_qualifications = "deny"
                        warnings = "deny"

                        [profile.release]
                        codegen-units = 1
                        lto = true
                        strip = true
                    })?).await?; //TODO preserve formatting and sorting
                }
                let mut path = Path::new("crate").join(name);
                fs::create_dir_all(&path).await?;
                fs::write(path.join("Cargo.toml"), &toml::to_string_pretty(&match kind {
                    CrateKind::Bin => toml! {
                        [package]
                        name = name
                        version.workspace = true
                        edition.workspace = true
                        rust-version.workspace = true

                        [lints]
                        workspace = true

                        [dependencies]
                        mimalloc = "0.1" //TODO use latest version
                        wheel = { git = "https://github.com/fenhl/wheel" }
                    },
                    CrateKind::Lib => toml! {
                        [package]
                        name = name
                        version.workspace = true
                        edition.workspace = true
                        rust-version.workspace = true

                        [lints]
                        workspace = true
                    },
                })?).await?; //TODO preserve formatting and sorting
                path.push("src");
                fs::create_dir(&path).await?;
                match kind {
                    CrateKind::Bin => {
                        path.push("main.rs");
                        fs::write(path, "#[global_allocator]\nstatic GLOBAL: mimalloc::MiMalloc = mimalloc::MiMalloc;\n\n#[wheel::main]\nfn main() {}\n").await?;
                    }
                    CrateKind::Lib => {
                        path.push("lib.rs");
                        fs::write(path, "").await?;
                    }
                }
            } else {
                let name = if let Some(name) = name {
                    Cow::Owned(name)
                } else {
                    Cow::Borrowed(path.file_name().ok_or(Error::Name)?.to_str().ok_or(Error::Name)?)
                };
                fs::create_dir_all(&path).await?;
                gix::init(&path)?;
                //TODO configure pre-commit hook
                fs::write(path.join(".gitignore"), "/.direnv\n/target\n").await?;
                fs::write(path.join(".envrc"), "use flake\n").await?;
                fs::write(path.join("flake.nix"), match kind {
                    CrateKind::Bin => include_str!("../assets/flake-bin.nix"),
                    CrateKind::Lib => include_str!("../assets/flake-lib.nix"),
                }).await?;
                Command::new("git").arg("add").arg("--intent-to-add").arg("flake.nix").current_dir(&path).check("git add --intent-to-add flake.nix").await?; //TODO gix
                Command::new("direnv").arg("allow").current_dir(&path).check("direnv allow").await?;
                fs::write(path.join("Cargo.toml"), &toml::to_string_pretty(&match kind {
                    CrateKind::Bin => toml! {
                        [package]
                        name = name
                        version = "0.1.0"
                        edition = EDITION
                        //TODO rust-version

                        [lints.rust]
                        rust_2018_idioms = "deny"
                        unsafe_code = "forbid"
                        unused = "deny"
                        unused_crate_dependencies = "deny"
                        unused_import_braces = "deny"
                        unused_lifetimes = "deny"
                        unused_qualifications = "deny"
                        warnings = "deny"

                        [profile.release]
                        codegen-units = 1
                        lto = true
                        strip = true

                        [dependencies]
                        mimalloc = "0.1" //TODO use latest version
                        wheel = { git = "https://github.com/fenhl/wheel" }
                    },
                    CrateKind::Lib => toml! {
                        [package]
                        name = name
                        version = "0.1.0"
                        edition = EDITION
                        //TODO rust-version

                        [lints.rust]
                        rust_2018_idioms = "deny"
                        unsafe_code = "forbid"
                        unused = "deny"
                        unused_crate_dependencies = "deny"
                        unused_import_braces = "deny"
                        unused_lifetimes = "deny"
                        unused_qualifications = "deny"
                        warnings = "deny"
                    },
                })?).await?; //TODO preserve formatting and sorting
                path.push("src");
                fs::create_dir(&path).await?;
                match kind {
                    CrateKind::Bin => {
                        path.push("main.rs");
                        fs::write(path, "#[global_allocator]\nstatic GLOBAL: mimalloc::MiMalloc = mimalloc::MiMalloc;\n\n#[wheel::main]\nfn main() {}\n").await?;
                    }
                    CrateKind::Lib => {
                        path.push("lib.rs");
                        fs::write(path, "").await?;
                    }
                }
            }
        }
    }
    Ok(())
}
