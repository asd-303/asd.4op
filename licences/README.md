# Licences of other people's code

Each download has a file `THIRD-PARTY.txt` with the licences of all the libraries inside asd.4op. The
script `scripts/third-party.sh` writes it, and finds nearly every licence in the library's own package.

A few packages come without their licence. Those are kept here, unchanged:

- `objc2.md` is for the libraries `objc2`, `objc2-*`, `block2` and `dispatch2`, which only the macOS
  version uses. They let a Rust program open a window on a Mac. The text is `LICENSE.md` from
  https://github.com/madsmtm/objc2.
