# Fonts

Embedded in the plugin and in the page. Both families are under the SIL Open Font License 1.1; the licence
of each is next to it.

| Files | Version | Source |
|---|---|---|
| `DMSans-Regular.ttf`, `DMSans-Medium.ttf`, `DMSans-Bold.ttf` | 4.004 | https://github.com/googlefonts/dm-fonts, commit `4412393b7d2de9fe7a92064c2dce9b5af5d7fd26`, `Sans/fonts/ttf` |
| `MakerName-Bold.ttf` | 4.106 | `FiraSans-Bold.ttf` of https://github.com/mozilla/Fira, tag `4.202`, `ttf` |

Those of DM Sans are unmodified. `MakerName-Bold.ttf` has only the letters of "ASD.303", with the outlines
and widths they have in Fira Sans, which takes 2 KB instead of 438. "Fira" is a reserved font name, which a
changed file may not keep, so this one has another and bears none inside. Made with fonttools 4.60.1:

```sh
pyftsubset FiraSans-Bold.ttf --text=ASD.303 --output-file=MakerName-Bold.ttf --name-IDs=0,13,14 \
    --drop-tables+=GDEF,GPOS,GSUB --no-hinting --notdef-outline
```
