# The steps to install, for each download

One text for each system, and `Presets.txt`, which is part of all of them. `scripts/install-text.sh`
makes the `INSTALL.txt` of a download from them: it fills in the names between two `@`, and keeps lines
that begin with a format or a system in brackets, such as `[AU]`, only for that one.
