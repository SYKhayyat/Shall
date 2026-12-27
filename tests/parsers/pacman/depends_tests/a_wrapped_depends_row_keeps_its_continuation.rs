use super::*;

/// `pacman -Si` wraps a long `Depends On` row onto indented continuation lines that carry no
/// key. They were dropped, so every dependency past the wrap went missing.
#[test]
fn a_wrapped_depends_row_keeps_its_continuation() {
    let out = "\
Repository      : extra
Name            : gcc
Version         : 14.2.1-1
Depends On      : binutils  libmpc  zlib  libisl.so=23-64  gcc-libs  glibc
                  libxcrypt  libzstd  perl  elfutils
Optional Deps   : dvi2tty: documentation
Conflicts With  : None
Description     : The GNU Compiler Collection - C and C++ frontends
";
    assert_eq!(
        parse_depends_on(out),
        vec![
            "binutils",
            "libmpc",
            "zlib",
            "libisl.so",
            "gcc-libs",
            "glibc",
            "libxcrypt",
            "libzstd",
            "perl",
            "elfutils",
        ]
    );
}
