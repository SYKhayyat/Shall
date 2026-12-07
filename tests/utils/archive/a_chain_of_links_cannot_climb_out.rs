use super::*;
use std::io::Write;

/// Each link passes the per-entry check on its own — `x -> .` is the destination, `y -> x/..`
/// is lexically the destination too — and together `y` is the directory above it. A program
/// found through such a chain was made executable and put on PATH.
#[cfg(unix)]
const ESCAPES: &[(&str, &str)] = &[("x", "."), ("y", "x/..")];

/// The same shape with a dangling end: nothing is there yet, and a file created there later
/// is what the link would reach.
#[cfg(unix)]
const ESCAPES_DANGLING: &[(&str, &str)] = &[("x", "."), ("y", "x/../not-there-yet")];

/// A hop through a link into a directory a link names, ending inside: real archives ship
/// `lib -> lib64`-style chains, and those must keep extracting.
#[cfg(unix)]
const STAYS_INSIDE: &[(&str, &str)] = &[("x", "."), ("y", "x/sub"), ("z", "y/../sub/file")];

/// Two links that name each other: refused by the hop bound, not followed forever.
#[cfg(unix)]
const LOOPS: &[(&str, &str)] = &[("l1", "l2"), ("l2", "l1")];

#[cfg(unix)]
fn tarball(dir: &Path, links: &[(&str, &str)]) -> PathBuf {
    let mut tar_bytes = Vec::new();
    {
        let mut builder = tar::Builder::new(&mut tar_bytes);
        let mut dirh = tar::Header::new_gnu();
        dirh.set_entry_type(tar::EntryType::Directory);
        dirh.set_size(0);
        dirh.set_mode(0o755);
        builder
            .append_data(&mut dirh, "sub", std::io::empty())
            .unwrap();
        let mut fileh = tar::Header::new_gnu();
        fileh.set_size(2);
        fileh.set_mode(0o644);
        builder
            .append_data(&mut fileh, "sub/file", &b"ok"[..])
            .unwrap();
        for (name, target) in links {
            let mut header = tar::Header::new_gnu();
            header.set_size(0);
            header.set_entry_type(tar::EntryType::Symlink);
            header.set_mode(0o777);
            builder.append_link(&mut header, name, target).unwrap();
        }
        builder.finish().unwrap();
    }
    let archive = dir.join("asset.tar.gz");
    let mut e = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::fast());
    e.write_all(&tar_bytes).unwrap();
    fs::write(&archive, e.finish().unwrap()).unwrap();
    archive
}

#[cfg(unix)]
fn zipfile(dir: &Path, links: &[(&str, &str)]) -> PathBuf {
    let archive = dir.join("asset.zip");
    let mut zip = zip::ZipWriter::new(fs::File::create(&archive).unwrap());
    let opts = zip::write::SimpleFileOptions::default();
    zip.add_directory("sub/", opts).unwrap();
    zip.start_file("sub/file", opts).unwrap();
    zip.write_all(b"ok").unwrap();
    for (name, target) in links {
        zip.add_symlink(*name, *target, opts).unwrap();
    }
    zip.finish().unwrap();
    archive
}

#[cfg(unix)]
#[test]
fn a_chain_of_links_cannot_climb_out() {
    type Pack = fn(&Path, &[(&str, &str)]) -> PathBuf;
    for (format, pack) in [("tar", tarball as Pack), ("zip", zipfile as Pack)] {
        for (shape, links) in [
            ("escaping", ESCAPES),
            ("escaping and dangling", ESCAPES_DANGLING),
            ("looping", LOOPS),
        ] {
            let dir = tempfile::tempdir().unwrap();
            let archive = pack(dir.path(), links);
            let dest = dir.path().join("out");
            let got = extract_archive(&archive, &dest);
            assert!(
                got.is_err(),
                "{format}: a {shape} chain of links extracted: {links:?}"
            );
        }

        let dir = tempfile::tempdir().unwrap();
        let archive = pack(dir.path(), STAYS_INSIDE);
        let dest = dir.path().join("out");
        extract_archive(&archive, &dest)
            .unwrap_or_else(|e| panic!("{format}: a chain that stays inside was refused: {e}"));
        assert_eq!(fs::read(dest.join("z")).unwrap(), b"ok", "{format}");
    }
}
