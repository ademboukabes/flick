//! Checks the real Recycle Bin with throwaway files, which it puts back or purges.
#![cfg(windows)]

use std::ffi::OsString;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::thread;
use std::time::{Duration, Instant};

use flick::disposal::{Destination, Disposal, Failure, Rejected, dispose};
use flick::stamp::Stamp;
use tempfile::TempDir;
use trash::TrashItem;
use trash::os_limited::{list, purge_all, restore_all};

const CHILD_FOLDER: &str = "FLICK_TEST_FOLDER";

fn content(index: usize) -> String {
    format!("content of photo {index}").repeat(100)
}

fn create_photos(folder: &Path, count: usize) -> Vec<Rejected> {
    (0..count)
        .map(|index| {
            let path = folder.join(format!("photo é {index}.jpg"));
            fs::write(&path, content(index)).unwrap();
            let stamp = Stamp::of(&path);
            Rejected { path, stamp }
        })
        .collect()
}

/// Lists what the Recycle Bin holds from a test folder, whose name is unique.
fn recycled_from(folder: &Path) -> Vec<TrashItem> {
    let name = folder.file_name();
    let mut items = list().unwrap();
    items.retain(|item| item.original_parent.file_name() == name);
    items
}

fn assert_all_intact(photos: &[Rejected]) {
    for (index, photo) in photos.iter().enumerate() {
        let found = fs::read_to_string(&photo.path).unwrap();
        assert!(found == content(index), "{:?} differs", photo.path);
        assert_eq!(Stamp::of(&photo.path), photo.stamp);
    }
}

#[test]
fn a_thousand_photos_are_recycled_then_restored_intact() {
    let folder = tempfile::tempdir().unwrap();
    let photos = create_photos(folder.path(), 1000);
    let start = Instant::now();
    let mut disposal = Disposal::start(photos.clone(), Destination::RecycleBin, || {});
    let outcomes = loop {
        if let Some(outcomes) = disposal.poll() {
            break outcomes;
        }
        thread::sleep(Duration::from_millis(1));
    };
    println!("recycled in {:?}", start.elapsed());
    for (photo, result) in outcomes {
        assert_eq!(result, Ok(()), "{:?}", photo.path);
    }
    assert_eq!(fs::read_dir(folder.path()).unwrap().count(), 0);

    let items = recycled_from(folder.path());
    assert_eq!(items.len(), photos.len());
    restore_all(items).unwrap();
    assert_all_intact(&photos);
}

#[test]
fn killing_flick_while_it_recycles_loses_nothing() {
    let folder = tempfile::tempdir().unwrap();
    let photos = create_photos(folder.path(), 500);
    let mut child = Command::new(std::env::current_exe().unwrap())
        .args(["--exact", "recycle_until_killed", "--ignored"])
        .env(CHILD_FOLDER, folder.path())
        .spawn()
        .unwrap();
    let remaining = || fs::read_dir(folder.path()).unwrap().count();
    let start = Instant::now();
    while remaining() > 450 {
        assert!(
            start.elapsed() < Duration::from_secs(60),
            "nothing recycled"
        );
        thread::sleep(Duration::from_millis(1));
    }
    child.kill().unwrap();
    child.wait().unwrap();

    let left = remaining();
    println!("{left} photos left when killed");
    assert!(left > 0, "killed too late to prove anything");
    restore_all(recycled_from(folder.path())).unwrap();
    assert_all_intact(&photos);
}

#[test]
#[ignore = "only a helper, run in a process of its own"]
fn recycle_until_killed() {
    let folder = PathBuf::from(std::env::var_os(CHILD_FOLDER).unwrap());
    for entry in fs::read_dir(folder).unwrap() {
        let path = entry.unwrap().path();
        dispose(&path, Stamp::of(&path), Destination::RecycleBin).unwrap();
    }
}

#[test]
#[ignore = "needs an administrator, for the network share of the system drive"]
fn photos_on_a_network_share_are_never_deleted() {
    let folder = tempfile::tempdir().unwrap();
    let photos = create_photos(folder.path(), 1);
    let on_share = share_path(&folder);
    let result = dispose(&on_share, photos[0].stamp, Destination::RecycleBin);
    assert_eq!(result, Err(Failure::NoRecycleBin));
    assert_all_intact(&photos);

    assert_eq!(
        dispose(&on_share, photos[0].stamp, Destination::Folder),
        Ok(())
    );
}

fn share_path(folder: &TempDir) -> PathBuf {
    let path = folder.path().join("photo é 0.jpg");
    let mut share = OsString::from(r"\\localhost\");
    share.push(path.to_str().unwrap().replacen(':', "$", 1));
    share.into()
}

#[test]
#[ignore = "changes the settings of the Recycle Bin"]
fn a_disabled_recycle_bin_never_deletes() {
    let folder = tempfile::tempdir().unwrap();
    let photos = create_photos(folder.path(), 1);
    let drive = folder.path().to_str().unwrap()[..2].to_owned();
    let volume = Command::new("mountvol")
        .args([&drive, "/L"])
        .output()
        .unwrap();
    let volume = String::from_utf8(volume.stdout).unwrap();
    let id = &volume[volume.find('{').unwrap()..=volume.find('}').unwrap()];
    let key =
        format!(r"HKCU\Software\Microsoft\Windows\CurrentVersion\Explorer\BitBucket\Volume\{id}");
    let set = |value| {
        let args = [
            "add",
            &key,
            "/v",
            "NukeOnDelete",
            "/t",
            "REG_DWORD",
            "/d",
            value,
            "/f",
        ];
        assert!(Command::new("reg").args(args).status().unwrap().success());
    };
    set("1");
    let result = dispose(&photos[0].path, photos[0].stamp, Destination::RecycleBin);
    set("0");
    println!("with the Recycle Bin disabled: {result:?}");
    if result.is_ok() {
        let items = recycled_from(folder.path());
        assert_eq!(items.len(), 1, "the photo was permanently deleted");
        purge_all(items).unwrap();
    } else {
        assert_all_intact(&photos);
    }
}
