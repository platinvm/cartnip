# Roadmap

Formats are added one at a time, each after the ones it needs.

## First: GBA, DS and 3DS

| | Crates (`cartnip-...`) | What for |
|---|---|---|
| 1 | `core` | Reading bytes from anywhere. Everything else builds on it |
| 2 | `lz10`, `lz11`, `huffman`, `rle`, `blz` | Compression. Most files need it |
| 3 | `cx` | Any of the first four, told apart by the first byte |
| 4 | `bgr555`, `tiles` | Graphics of both the GBA and the DS |
| 5 | `gba` | GBA ROMs |
| 6 | `nclr`, `ncgr`, `nscr`, `ncer` | DS graphics |
| 7 | `swav`, `swar`, `sdat` | DS sound |
| 8 | `narc`, `nds` | DS archives and ROMs |
| 9 | `nsbtx`, `nsbmd` | DS textures and models |
| 10 | `etc1`, `pica200`, `bclim` | 3DS textures |
| 11 | `garc`, `darc`, `sarc` | 3DS archives |
| 12 | `ctr-romfs`, `smdh`, `exefs`, `ncch`, `ncsd`, `cia` | 3DS cartridges and titles |
| 13 | `dsp-adpcm`, `bcstm` | 3DS audio |

`cartnip` itself collects the finished crates, each behind a feature.

## Later, in no fixed order

| Console | Crates (`cartnip-...`) |
|---|---|
| **NES, Game Boy and SNES** | `ines`, `fds`, `gb`, `sfc`, `planar` |
| **N64** | `n64`, `mio0`, `yay0`, `yaz0` |
| **GameCube and Wii** | `gcm`, `dol`, `rarc`, `u8`, `tpl`, `bti`, `bmd`, `bck`, `btk`, `bmg`, `thp`, `brres`, `brlyt`, `brfnt`, `brsar`, `brstm`, `brwav` |
| **DS** | `nsbca`, `nsbta`, `nsbtp`, `nsbma`, `nsbva`, `nanr`, `nftr`, `sseq`, `ssar`, `sbnk`, `strm` |
| **3DS** | `cgfx`, `bch`, `cbmd`, `bclyt`, `bclan`, `bcfnt`, `bcsar`, `bcwav`, `cro`, `3dsx` |
| **Wii U and Switch** | `bfres`, `byaml`, `aamp`, `msbt`, `msbp`, `bflim`, `bflyt`, `bflan`, `bffnt`, `bfsar`, `bfstm`, `bfwav`, `bars`, `gtx`, `bntx`, `pfs0`, `hfs0`, `nso`, `nro`, `nx-romfs` |

Some formats span generations; each is listed where it is most used. If two consoles use one name
for different formats, the console's codename comes first: `ctr-romfs` for 3DS, `nx-romfs` for
Switch.
