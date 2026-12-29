//! Rule #1, enforced at runtime: game-derived data never lands in the repo
//! or inside the original console game installation directory.

use std::path::{Component, Path, PathBuf};

/// Marker file at the root of the source tree.
pub const ROOT_MARKER: &str = ".larp-root";

fn compiled_workspace_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("..").join("..")
}

#[derive(Debug, thiserror::Error)]
pub enum PolicyError {
    #[error(
        "refusing to use {path} for game-derived data: it is inside the Hyperport source tree \
         ({root}). Keep game files, caches and outputs outside the repository"
    )]
    InsideRepo { path: PathBuf, root: PathBuf },
    #[error(
        "refusing to write {path}: it is inside the read-only game directory ({game_dir}). \
         Original console files must remain untouched"
    )]
    InsideGameDir { path: PathBuf, game_dir: PathBuf },
    #[error("cannot resolve {path}: {source}")]
    Io {
        path: PathBuf,
        source: std::io::Error,
    },
}

/// Returns `Ok` only if `path` is outside every Hyperport/larp source tree.
pub fn ensure_outside_repo(path: &Path) -> Result<(), PolicyError> {
    let resolved = resolve(path)?;

    if let Ok(root) = std::fs::canonicalize(compiled_workspace_root())
        && root.join(ROOT_MARKER).is_file()
        && resolved.starts_with(&root)
    {
        return Err(PolicyError::InsideRepo {
            path: path.to_path_buf(),
            root,
        });
    }

    for ancestor in resolved.ancestors() {
        if ancestor.join(ROOT_MARKER).is_file() {
            return Err(PolicyError::InsideRepo {
                path: path.to_path_buf(),
                root: ancestor.to_path_buf(),
            });
        }
    }
    Ok(())
}

/// Returns `Ok` only if `path` is outside the configured read-only game directory.
pub fn ensure_outside_game_dir(path: &Path, game_dir: Option<&Path>) -> Result<(), PolicyError> {
    let Some(game_dir) = game_dir else {
        return Ok(());
    };
    let resolved_path = resolve(path)?;
    let resolved_game = resolve(game_dir)?;
    if resolved_path.starts_with(&resolved_game) {
        return Err(PolicyError::InsideGameDir {
            path: path.to_path_buf(),
            game_dir: game_dir.to_path_buf(),
        });
    }
    Ok(())
}

/// Canonicalizes the longest existing prefix of `path` and re-appends the rest.
fn resolve(path: &Path) -> Result<PathBuf, PolicyError> {
    let absolute = if path.is_absolute() {
        path.to_path_buf()
    } else {
        std::env::current_dir()
            .map_err(|source| PolicyError::Io {
                path: path.to_path_buf(),
                source,
            })?
            .join(path)
    };

    let mut existing = absolute.as_path();
    let mut rest = Vec::new();
    loop {
        match std::fs::canonicalize(existing) {
            Ok(canon) => {
                let mut out = canon;
                for component in rest.iter().rev() {
                    out.push(component);
                }
                return Ok(normalize(&out));
            }
            Err(source) => match (existing.parent(), existing.file_name()) {
                (Some(parent), Some(name)) => {
                    rest.push(name.to_os_string());
                    existing = parent;
                }
                _ => {
                    return Err(PolicyError::Io {
                        path: path.to_path_buf(),
                        source,
                    });
                }
            },
        }
    }
}

fn normalize(path: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for component in path.components() {
        match component {
            Component::CurDir => {}
            Component::ParentDir => {
                out.pop();
            }
            c => out.push(c),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_writing_inside_game_directory() {
        let temp = std::env::temp_dir();
        let game = temp.join("hyperport-test-readonly-game");
        let inside = game.join("cache").join("shaders");
        let err = ensure_outside_game_dir(&inside, Some(&game)).unwrap_err();
        assert!(matches!(err, PolicyError::InsideGameDir { .. }));

        let outside = temp.join("hyperport-test-zetra-cache");
        assert!(ensure_outside_game_dir(&outside, Some(&game)).is_ok());
    }
}
