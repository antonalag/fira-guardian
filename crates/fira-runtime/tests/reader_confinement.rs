//! finding-synthesis-slice, Task 5 (O-7): confinement of `FsRepositoryReader`
//! against symlinks and a sibling directory with a similar name.
//!
//! Tests only; the reader is unchanged. Whenever canonicalization succeeds and
//! the real target lies outside the canonical root, the reader must answer
//! exactly `CapabilityError::NotPermitted` (not `NotFound`). Symlink cases are
//! Unix-only, like the existing `output_rejects_symlink_into_tree`. TOCTOU
//! between canonicalization and the read (L-2) is out of scope.

use std::fs;
use std::path::PathBuf;

use fira_core::interfaces::{CapabilityError, RepositoryReader};
use fira_runtime::FsRepositoryReader;
use tempfile::{tempdir, TempDir};

/// `<tmp>/project` (the audited root) and `<tmp>/outside/secret.txt`.
struct Layout {
    _tmp: TempDir,
    project: PathBuf,
    outside: PathBuf,
}

fn layout() -> Layout {
    let tmp = tempdir().unwrap();
    let project = tmp.path().join("project");
    let outside = tmp.path().join("outside");
    fs::create_dir(&project).unwrap();
    fs::create_dir(&outside).unwrap();
    fs::write(outside.join("secret.txt"), "secret\n").unwrap();
    Layout {
        _tmp: tmp,
        project,
        outside,
    }
}

fn assert_not_permitted(result: Result<String, CapabilityError>, what: &str) {
    match result {
        Err(CapabilityError::NotPermitted) => {}
        other => panic!("{what}: expected NotPermitted, got {other:?}"),
    }
}

/// Scenario 1: a symlink inside the project pointing at a file outside it.
#[cfg(unix)]
#[test]
fn symlink_to_a_file_outside_the_root_is_not_permitted() {
    use std::os::unix::fs::symlink;
    let l = layout();
    symlink(l.outside.join("secret.txt"), l.project.join("link.txt")).unwrap();
    // The target exists and is readable: only confinement refuses it.
    assert_eq!(
        fs::read_to_string(l.project.join("link.txt")).unwrap(),
        "secret\n"
    );
    let reader = FsRepositoryReader::new(&l.project).unwrap();

    assert_not_permitted(reader.read_file("link.txt", None), "link.txt");
}

/// Scenario 2: a symlink inside the project pointing at a directory outside
/// it, used to reach a file through the link.
#[cfg(unix)]
#[test]
fn symlink_to_a_directory_outside_the_root_is_not_permitted() {
    use std::os::unix::fs::symlink;
    let l = layout();
    symlink(&l.outside, l.project.join("ext")).unwrap();
    fs::create_dir(l.project.join("sub")).unwrap();
    symlink(&l.outside, l.project.join("sub/ext")).unwrap();
    let reader = FsRepositoryReader::new(&l.project).unwrap();

    assert_not_permitted(reader.read_file("ext/secret.txt", None), "ext/secret.txt");
    assert_not_permitted(
        reader.read_file("sub/ext/secret.txt", None),
        "sub/ext/secret.txt",
    );
}

/// Scenario 3: symlinks that stay inside the root read normally.
#[cfg(unix)]
#[test]
fn symlink_inside_the_root_reads_its_target() {
    use std::os::unix::fs::symlink;
    let l = layout();
    fs::create_dir(l.project.join("src")).unwrap();
    fs::write(l.project.join("src/real.txt"), "a\nb\n").unwrap();
    symlink("real.txt", l.project.join("src/alias.txt")).unwrap();
    symlink("src", l.project.join("srcdir")).unwrap();
    symlink(
        l.project.join("src/real.txt"),
        l.project.join("abs-alias.txt"),
    )
    .unwrap();
    let reader = FsRepositoryReader::new(&l.project).unwrap();

    for path in [
        "src/alias.txt",
        "srcdir/real.txt",
        "srcdir/alias.txt",
        "abs-alias.txt",
    ] {
        assert_eq!(reader.read_file(path, None).unwrap(), "a\nb\n", "{path}");
    }
}

/// Scenario 4: a sibling directory whose name extends the root's name
/// (`repo` vs `repo-2`) is outside the root (component-wise containment, not a
/// string prefix), whether reached by a relative path or an absolute one.
#[test]
fn sibling_with_a_similar_prefix_is_not_permitted() {
    let tmp = tempdir().unwrap();
    let repo = tmp.path().join("repo");
    let repo2 = tmp.path().join("repo-2");
    fs::create_dir(&repo).unwrap();
    fs::create_dir(&repo2).unwrap();
    fs::write(repo.join("own.txt"), "own\n").unwrap();
    fs::write(repo2.join("x.txt"), "sibling\n").unwrap();
    let reader = FsRepositoryReader::new(&repo).unwrap();

    // The root itself still reads.
    assert_eq!(reader.read_file("own.txt", None).unwrap(), "own\n");

    assert_not_permitted(reader.read_file("../repo-2/x.txt", None), "relative");
    let absolute = repo2.join("x.txt");
    assert_not_permitted(
        reader.read_file(absolute.to_str().unwrap(), None),
        "absolute",
    );
    let canonical_absolute = fs::canonicalize(&absolute).unwrap();
    assert_not_permitted(
        reader.read_file(canonical_absolute.to_str().unwrap(), None),
        "canonical absolute",
    );
}

/// Scenario 4, through a symlink inside the root pointing at the sibling.
#[cfg(unix)]
#[test]
fn symlink_to_a_sibling_with_a_similar_prefix_is_not_permitted() {
    use std::os::unix::fs::symlink;
    let tmp = tempdir().unwrap();
    let repo = tmp.path().join("repo");
    let repo2 = tmp.path().join("repo-2");
    fs::create_dir(&repo).unwrap();
    fs::create_dir(&repo2).unwrap();
    fs::write(repo2.join("x.txt"), "sibling\n").unwrap();
    symlink(&repo2, repo.join("to-sibling")).unwrap();
    symlink(repo2.join("x.txt"), repo.join("x-link.txt")).unwrap();
    let reader = FsRepositoryReader::new(&repo).unwrap();

    assert_not_permitted(reader.read_file("to-sibling/x.txt", None), "dir link");
    assert_not_permitted(reader.read_file("x-link.txt", None), "file link");
}
