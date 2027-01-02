# Roadmap

What exists, what has been checked, and what is missing, one row for each format. Formats are added
one at a time, each after the ones it needs. A name is a link to its crate once the code is on `main`;
before that it is only the name of a format.

**Statuses.** *implemented*: the crate is on `main`, so it was compared with an independent tool and
damaged files give errors. *in progress*: someone is building it. *not started*: there is no code.
What is missing from an implemented crate, and why a format has not been started, is in the last
column.

**Columns.** *Consoles*: where the format is used. *Tested*: damaged and cut files (every byte and
every length, large files sampled), fixtures written by `tools/fixtures`, and real game files (always
read only and never kept in the repository; a real file is named only when its pull request says so).
*Evidence*: the independent tools and versions the results were compared with. Versions are as the
pull request or the crate documentation gives them; if none is given, none is recorded here.

**Real files.** Only some Nintendo DS, GBA, Game Boy and 3DS Pokemon games were at hand. Nothing from
the Wii U, Switch, GameCube, Wii, N64, NES or SNES, and no save file, patch or installed title, was
real: those formats were only tried on files written by other tools.

## Summary

| Category | implemented | in progress | not started | Total |
|---|---|---|---|---|
| [base](#base) | 2 | 0 | 0 | 2 |
| [compression](#compression) | 9 | 0 | 3 | 12 |
| [image](#image) | 12 | 0 | 7 | 19 |
| [model](#model) | 10 | 0 | 5 | 15 |
| [audio](#audio) | 10 | 0 | 7 | 17 |
| [archive](#archive) | 9 | 0 | 5 | 14 |
| [rom](#rom) | 8 | 0 | 10 | 18 |
| [ui](#ui) | 4 | 0 | 4 | 8 |
| [text](#text) | 2 | 0 | 1 | 3 |
| [data](#data) | 3 | 0 | 1 | 4 |
| [meta](#meta) | 3 | 0 | 4 | 7 |
| **All** | **72** | **0** | **47** | **119** |

Rows that are not crates: `cartnip` collects others behind features (see its row), and `core`,
`cx-common`, `nitro`, `nitro3d` and `nitrofs` are shared layers that other crates build on. Some
*not started* rows are groups of small formats.

### What is not started, and why

- **No file to test on** (GameCube, Wii, Wii U, Switch, N64, NES, SNES): the tools that could write
  synthetic files are known, but nothing real can be tried. Most of the Wii U and Switch layout,
  texture and sound formats have no independent reader that runs without a GUI either.
- **Only a specification or a GUI tool as reference**: NMCR and NMAR, CTPK, BCSAR, CRR0 and CRS, 3DSX,
  iNES. A result that only agrees with our own reading of the specification is not evidence.
- **Large**: the model formats (BMD, BRRES, BFRES), Sappy/M4A and DISA/DIFF.
- **Not planned soon**: system files, save states, tracker and homebrew formats with few or no
  files.


## base

The byte layer and the crate that collects the others.

| Format | Status | Consoles | Tested | Evidence | Known gaps |
|---|---|---|---|---|---|
| [cartnip](crates/base/cartnip) | implemented | GBA, DS, 3DS | damage yes; fixtures yes; real files yes: `tests/roms` reads eleven Pokemon ROMs of the GB, GBC, GBA, DS and 3DS, skipped where they are not there | pyctr 0.7.6, ndspy 4.2.0 and oead 1.3.0 through the fixtures | Has a feature for every other crate (`tests/features.rs` checks that none is missing); only 34 of them are read together in its tests |
| [core](crates/base/cartnip-core) | implemented | all | damage yes; fixtures no; real files no | Compared with slice indexing, `from_le_bytes` and `std::io::Cursor`, which are the standard library, not another format reader | Windows and other non-Unix file paths not run; a file changed by another program while open is not measured again |

## compression

Compression schemes, alone and told apart by their first byte.

| Format | Status | Consoles | Tested | Evidence | Known gaps |
|---|---|---|---|---|---|
| [blz](crates/compression/cartnip-blz) | implemented | DS, 3DS | damage yes; fixtures yes; real files yes: every compressed overlay of two DS Pokemon ROMs and the code of a 3DS one, in `tests/roms` | ndspy 4.2.0, pyctr 0.7.6 (also thousands of random files outside the repository) | Encoders other than ndspy's; more lenient than ndspy and pyctr about the footer padding and unused input |
| [cx](crates/compression/cartnip-cx) | implemented | GBA, DS | damage yes; fixtures yes; real files no | The four scheme crates below (what each compared with is there) | The BIOS Diff filters and bit unpacking are not read |
| [cx-common](crates/compression/cartnip-cx-common) | implemented | GBA, DS | damage yes; fixtures yes (vectors copied by hand); real files no | ndspy 4.2.0 and nlzss11 1.10 for headers; a byte-by-byte loop for the sinks | The extended size of LZ10, Huffman and RLE is a choice: no independent writer for it |
| [huffman](crates/compression/cartnip-huffman) | implemented | GBA, DS | damage yes; fixtures yes (own encoder); real files no | mGBA `bios.c`, run outside the repository (no Python package reads or writes this scheme) | Trees written by real tools (the test encoder writes breadth first); a declared size of 0 is read with an extended size, which the BIOS does not have |
| [lz10](crates/compression/cartnip-lz10) | implemented | GBA, DS, 3DS | damage yes; fixtures yes; real files yes: 7,561 files of three DS Pokemon ROMs and 5,023 blocks of three GBA ones, in `tests/roms` | ndspy 4.2.0 | Outputs of 16 MiB and more (no independent LZ10 writer); which encoders wrote the real files is not known |
| [lz11](crates/compression/cartnip-lz11) | implemented | DS, 3DS | damage yes; fixtures yes; real files no | nlzss11 1.10 | Encoders other than nlzss11's; the 4-byte match form and the extended size come from our fixture script, kept only when nlzss11 reads them back |
| [rle](crates/compression/cartnip-rle) | implemented | GBA, DS | damage yes; fixtures yes (own writer); real files no | mGBA `bios.c`, run outside the repository | Writers other than ours; a declared size of 0 is read with an extended size, which the BIOS does not have |
| [yay0](crates/compression/cartnip-yay0) | implemented | N64, GC | damage yes; fixtures yes; real files no (none found in the Pokemon dumps searched) | szs crate 0.3.7 (six encoders), gclib dff7278 | Encoders other than those; differences between encoders only partly exercised; no N64 or GameCube file at hand |
| [yaz0](crates/compression/cartnip-yaz0) | implemented | GC, Wii, Wii U, Switch | damage yes; fixtures yes; real files no (none found in the Pokemon dumps searched) | szs crate 0.3.7 (six encoders), yaz0 crate 0.3.0, oead 1.3.0, gclib dff7278 | Encoders other than those; header bytes 8 to 15 are reserved in most descriptions but hold an alignment in oead, and the sources differ |
| BIOS filters (Diff 8/16, bit unpack) | not started | GBA, DS | none yet | none yet | No reference that runs: only GBATEK and emulator source to read |
| Game Boy graphics compression (Pokemon generation 1 and 2) | not started | GB, GBC | none yet | none yet | Game-family specific, so it would not go in a general crate; the references are the pokered and pokecrystal tools, built from source |
| mio0 | not started | N64 | none yet | none yet | No N64 file; the reference tool was not confirmed to exist, so only synthetic files are possible |

## image

Colours, tiles, textures, cells and their animations.

| Format | Status | Consoles | Tested | Evidence | Known gaps |
|---|---|---|---|---|---|
| [bclim](crates/image/cartnip-bclim) | implemented | 3DS | damage yes; fixtures yes; real files yes: 2656 BCLIM of one 3DS Pokemon ROM decode, read only | 3DSkit (`graphx.py`), pk3DS (`BCLIM.cs`) | The footer is documented only by a Wii U page (Kinnay's BFLIM); pk3DS cannot read 51 of the palette images |
| [bgr555](crates/image/cartnip-bgr555) | implemented | GBA, DS | damage yes; fixtures yes; real files no | ndspy 4.2.0 | The alpha of 3D textures is not handled; bit 15 is ignored |
| [etc1](crates/image/cartnip-etc1) | implemented | 3DS | damage yes (bit flips); fixtures yes (1024 random blocks); real files no | texture2ddecoder 1.0.6 | Blocks from real textures; any encoder's output |
| [nanr](crates/image/cartnip-nanr) | implemented | DS | damage yes; fixtures yes; real files yes: every NANR of three DS Pokemon ROMs, read only | Nds4j (`CellAnimation`) | Play modes 3 and 4, the second half of the type word, two words of `KNBA` and the marker after each duration are not compared with anything; Nds4j reads some results differently from the real files, and this crate follows the files; names of 4096 bytes or more are refused |
| [ncer](crates/image/cartnip-ncer) | implemented | DS | damage yes; fixtures yes; real files yes: every NCER of three DS Pokemon ROMs, read only | Nds4j 1.0.0 (`CellBank`) | `tile_step`, the bounds flag and the drawing of cells not compared; the name, extension, transfer and attribute tables are not read |
| [ncgr](crates/image/cartnip-ncgr) | implemented | DS | damage yes; fixtures yes; real files yes: read only, about 15,000 NCGR of DS Pokemon ROMs | ndspy 4.2.0, for the pixels only | The header fields are compared with nothing independent; the NCBR bitmap mode is not recorded as checked |
| [nclr](crates/image/cartnip-nclr) | implemented | DS | damage yes; fixtures yes; real files yes: some NCLR of DS Pokemon ROMs, read only | ndspy 4.2.0, for the colours only | The rule for the palette size field follows NitroPaint's code, not a second reader; header fields compared with nothing independent |
| [nsbtx](crates/image/cartnip-nsbtx) | implemented | DS | damage yes; fixtures yes; real files no | ndspy 4.2.0 | `guess_palette` is a heuristic of ours; texture lists are not joined to models |
| [nscr](crates/image/cartnip-nscr) | implemented | DS | damage yes; fixtures yes; real files yes: all 3,260 NSCR of three DS Pokemon ROMs parse, read only | ndspy 4.2.0, for the entries only | Header fields and one-byte entries compared with nothing independent; what the screens show was not compared with a second reader |
| [pica200](crates/image/cartnip-pica200) | implemented | 3DS | damage yes; fixtures yes; real files yes: through the 2656 BCLIM images of one 3DS Pokemon ROM | 3DSkit, pk3DS, Citra source (read) | The ETC1 block order in a tile is checked only through 3DSkit |
| [planar](crates/image/cartnip-planar) | implemented | GB, GBC, NES, SNES | damage yes; fixtures yes; real files yes: four Game Boy and Game Boy Color ROMs read as 2-bit tiles, read only; no NES or SNES file | RGBDS 1.0.5 `rgbgfx`, SuperFamiconv 0.12.0-beta4, `pilbmp2nes.py` | Nothing from NES or SNES hardware or real files; only the layouts those tools write |
| [tiles](crates/image/cartnip-tiles) | implemented | GBA, DS | damage yes; fixtures yes; real files no | ndspy 4.2.0 | Affine maps beyond one byte per tile; palette numbers when applying a palette |
| BFLIM | not started | Wii U, Switch | none yet | none yet | No Wii U or Switch file; the only readers are GUI tools |
| BNTX | not started | Switch | none yet | none yet | No Switch file; the readers are C# tools and Rust texture libraries |
| BTI (J3D texture) | not started | GC, Wii | none yet | none yet | No GameCube or Wii file; GCFT and cube_rs could write synthetic ones |
| CTPK | not started | 3DS | none yet | none yet | Only a spec and Windows tools as references; no real file in the 3DS ROM at hand |
| GTX (GX2 texture) | not started | Wii U | none yet | none yet | No Wii U file; the reference is a GPL script and Switch-Toolbox |
| NMCR and NMAR (multi-cell bank and animation) | not started | DS | none yet | none yet | References are GUI tools (Tinke, NitroPaint, Kuriimu2) or a spec; real files exist in one of the DS Pokemon ROMs |
| TPL | not started | GC, Wii | none yet | none yet | No GameCube or Wii file; the references (wimgt, gctex) could write synthetic ones |

## model

3D models, model textures and their animations.

| Format | Status | Consoles | Tested | Evidence | Known gaps |
|---|---|---|---|---|---|
| [bch](crates/model/cartnip-bch) | implemented | 3DS | damage yes; fixtures yes; real files yes: 61,124 BCH of one 3DS Pokemon ROM, all version 7 | SPICA (commit 82acbd6) | Versions 8 to 0x21 are known only from SPICA, whose writer and reader share code; object names themselves not given |
| [cbmd](crates/model/cartnip-cbmd) | implemented | 3DS | damage yes; fixtures yes; real files yes: the banner of one 3DS Pokemon ROM, the only one seen | 3dstool (commit 3771ae9) | Banners of other games; which slot is which language is not decided |
| [cgfx](crates/model/cartnip-cgfx) | implemented | 3DS | damage yes; fixtures yes; real files yes: 3,127 CGFX of one 3DS Pokemon ROM, all revision 5.0.0.0 | SPICA (commit 82acbd6) | Cube maps and texture references have neither a file nor a fixture; other revisions |
| [nitro3d](crates/model/cartnip-nitro3d) | implemented | DS | damage yes; fixtures yes; real files yes: headers and blocks of 2,995 NSBMD read without error, compared with nothing | ndspy 4.2.0 (through an NSBTX) | Entry sizes of dictionaries other than textures and palettes |
| [nsbca](crates/model/cartnip-nsbca) | implemented | DS | damage yes; fixtures yes; real files yes: 728 NSBCA of three DS Pokemon ROMs | Nds4j (d6d1148), apicula (3d4e91e) | 11 files with more than 4,095 frames or a step above 1, where apicula disagrees with Nds4j and this crate; frames after the last multiple of the step |
| [nsbma](crates/model/cartnip-nsbma) | implemented | DS | damage yes; fixtures yes; real files yes: 151 NSBMA of three DS Pokemon ROMs, 112 match Nds4j | Nds4j (d6d1148), the only reader found | 39 files with more than 255 frames: only the first values can be compared, the rest of the layout was worked out from the files |
| [nsbmd](crates/model/cartnip-nsbmd) | implemented | DS | damage yes; fixtures yes; real files yes: 2,995 NSBMD of three DS Pokemon ROMs give a mesh, compared with nothing | romkit's renderer (triangles bit for bit) | Skeleton and materials alone; billboard and reflection commands are skipped; a model is stopped at 2 million vertices |
| [nsbta](crates/model/cartnip-nsbta) | implemented | DS | damage yes; fixtures yes; real files yes: 470 NSBTA of three DS Pokemon ROMs | Nds4j (d6d1148), apicula (3d4e91e, translations only) | Frames after the last multiple of the step; blending of two rotations |
| [nsbtp](crates/model/cartnip-nsbtp) | implemented | DS | damage yes; fixtures yes; real files yes: 373 NSBTP of three DS Pokemon ROMs | Nds4j (d6d1148), apicula (3d4e91e) | Keyframes naming no texture or palette, several keyframes at one frame, keyframes out of order |
| [nsbva](crates/model/cartnip-nsbva) | implemented | DS | damage yes; fixtures yes; real files yes: 38 NSBVA of three DS Pokemon ROMs | Nds4j (d6d1148), the only reader found | No second reader; the bit order was worked out from the real files |
| BCK and BTK (J3D animations) | not started | GC, Wii | none yet | none yet | No file and no tool that makes one |
| BFRES | not started | Wii U, Switch | none yet | none yet | Large, and two formats under one name; no Wii U or Switch file |
| BMD (J3D model) | not started | GC, Wii | none yet | none yet | Large; no GameCube or Wii file, but SuperBMD could write a synthetic one |
| BRRES | not started | Wii | none yet | none yet | Large; no Wii file; the only reader is WIP |
| CMB, CSAB, CMAB, ZAR/GAR, CTXB (Zelda 3D set) | not started | 3DS | none yet | none yet | No file of those games at hand |

## audio

Sound samples, streams, sequences and the codecs under them.

| Format | Status | Consoles | Tested | Evidence | Known gaps |
|---|---|---|---|---|---|
| [bcstm](crates/audio/cartnip-bcstm) | implemented | 3DS | damage yes; fixtures yes; real files no | vgmstream; ffmpeg for DSP-ADPCM without fractions | A starting history other than zero and the loop context; track information, region and prefetch blocks are not read; IMA ADPCM is not decoded; big-endian files are refused |
| [bcwav](crates/audio/cartnip-bcwav) | implemented | 3DS | damage yes; fixtures yes; real files yes: 797 BCWAV of one 3DS Pokemon ROM (all one-channel DSP-ADPCM, no loop) and one stereo sound | vgmstream | PCM and loops only on test files; a starting history other than zero; IMA ADPCM; big-endian (Wii U) files are refused |
| [dsp-adpcm](crates/audio/cartnip-dsp-adpcm) | implemented | GC, Wii, 3DS, Wii U, Switch | damage yes; fixtures yes; real files no | vgmstream; ffmpeg where its missing rounding makes no difference | The `.dsp` file header is not read; there is no encoder |
| [sbnk](crates/audio/cartnip-sbnk) | implemented | DS | damage yes; fixtures yes; real files yes: every instrument in the banks of three DS games | ndspy 4.2.0 | Instrument types 4 and 5 (no file uses them); unused bytes of a record |
| [sdat](crates/audio/cartnip-sdat) | implemented | DS | damage yes; fixtures yes; real files yes: the SDATs of three DS Pokemon ROMs, in `tests/roms` (sequences, banks and wave archives only) | ndspy 4.2.0 | Real sequence archives and streams; players, groups and stream players are not read; the sizes in the header are not used; names of 4096 bytes or more are refused |
| [ssar](crates/audio/cartnip-ssar) | implemented | DS | damage yes; fixtures yes; real files no (the three DS games tried have none) | ndspy 4.2.0 | Real archives; two unused bytes of each record |
| [sseq](crates/audio/cartnip-sseq) | implemented | DS | damage yes; fixtures yes; real files yes: the sequences in the SDATs of three DS games | ndspy 4.2.0; the command table also from NitroStudio2's specification and SSEQPlayer | Whether a sequence plays as the game plays it; player variables; some prefixed commands are refused |
| [strm](crates/audio/cartnip-strm) | implemented | DS | damage yes; fixtures yes; real files no (the three DS games tried have none) | vgmstream r2168, ndspy 4.2.0 | Real streams; blocks whose size is not a multiple of four; more than two channels |
| [swar](crates/audio/cartnip-swar) | implemented | DS | damage yes; fixtures yes; real files no | ndspy 4.2.0 | Real archives; the sizes in the header are not used |
| [swav](crates/audio/cartnip-swav) | implemented | DS | damage yes; fixtures yes; real files no | ndspy 4.2.0, Python `audioop` | A looped ADPCM sample; the clamp at -0x7FFF comes from GBATEK, not from a decoder |
| BCSAR (with CSEQ, CBNK, CGRP) | not started | 3DS | none yet | none yet | Only a spec and GUI tools; vgmstream checks embedded CWAV only; one CSAR in the 3DS ROM at hand |
| BFSAR and BARS | not started | Wii U, Switch | none yet | none yet | No reference found except a wiki; no file |
| BFSTM and BFWAV | not started | Wii U, Switch | none yet | none yet | No Wii U or Switch file; vgmstream and VGAudio could check synthetic ones |
| BRSAR | not started | Wii | none yet | none yet | No reference found |
| BRSTM and BRWAV | not started | Wii | none yet | none yet | No Wii file; vgmstream and VGAudio could check synthetic ones |
| SADL, GBS, maxmod soundbank, tracker modules (UGE and others) | not started | DS, 3DS, GB, GBC, GBA | none yet | none yet | Few or no files in the ROMs at hand; not planned soon |
| Sappy / M4A (GBA music engine) | not started | GBA | none yet | none yet | Large; tables are found through code patterns, not a magic number; the references (agbplay, m4a2s) need building |

## archive

Containers and file systems that hold other files.

| Format | Status | Consoles | Tested | Evidence | Known gaps |
|---|---|---|---|---|---|
| [ctr-romfs](crates/archive/cartnip-ctr-romfs) | implemented | 3DS | damage yes; fixtures yes; real files yes: the three RomFS of one 3DS Pokemon ROM, in `tests/roms` | pyctr 0.7.6 (read back our files; pyctr does not write RomFS) | No file written by another tool; the 512-unit name limit is a choice |
| [darc](crates/archive/cartnip-darc) | implemented | 3DS | damage yes; fixtures yes; real files yes: DARC of one 3DS Pokemon ROM | pk3DS | No real DARC with more than one directory level or a name offset out of order; the big-endian variant is refused |
| [exefs](crates/archive/cartnip-exefs) | implemented | 3DS | damage yes; fixtures yes; real files yes: the ExeFS of one 3DS Pokemon ROM, in `tests/roms` | pyctr 0.7.6 | Hashes are handed out, not checked |
| [garc](crates/archive/cartnip-garc) | implemented | 3DS | damage yes; fixtures yes; real files yes: all 272 GARC of one 3DS Pokemon ROM (version 4 only) | pk3DS (6daaca9) | Version 6 on real files; the size fields of the header are not read |
| [narc](crates/archive/cartnip-narc) | implemented | DS | damage yes; fixtures yes; real files yes: every NARC of three DS Pokemon ROMs, in `tests/roms` | ndspy 4.2.0, the only reference | Real archives with names (only one name in the three games) |
| [ncch](crates/archive/cartnip-ncch) | implemented | 3DS | damage yes; fixtures yes; real files yes: a decrypted 3DS Pokemon ROM (extended header, ExeFS, a RomFS of 653 files), read only | pyctr 0.7.6 | Encrypted files; signatures and hashes; a second reader on the real file |
| [nitro](crates/archive/cartnip-nitro) | implemented | DS | damage yes; fixtures yes; real files yes: the sections of the DS Pokemon ROMs, read only | ndspy 4.2.0 (a NARC only) | Only a NARC was compared; the files of one game with oversize section sizes have no second reader |
| [nitrofs](crates/archive/cartnip-nitrofs) | implemented | DS | damage yes; fixtures yes; real files yes: the tables of three DS Pokemon ROMs, in `tests/roms` | ndspy 4.2.0 | The 64 MiB limit on a listing is a choice |
| [sarc](crates/archive/cartnip-sarc) | implemented | 3DS, Wii U, Switch | damage yes; fixtures yes; real files no | oead 1.3.0 | Archives without names, names that are not UTF-8, archives not written by oead |
| DISA and DIFF (3DS saves) | not started | 3DS | none yet | none yet | Large; real files need the console's keys |
| GBFS, THP and Moflex/MODS (video) | not started | GBA, GC, Wii, DS, 3DS | none yet | none yet | Few or no files in the ROMs at hand; not planned soon |
| GF mini containers | not started | 3DS | none yet | none yet | Specific to Game Freak's GARC contents; the format has to be checked first, and the reference needs dotnet |
| PFS0, HFS0 and NX RomFS | not started | Switch | none yet | none yet | No Switch file; nstool and linkle could write synthetic unencrypted ones |
| RARC and U8 | not started | GC, Wii | none yet | none yet | No GameCube or Wii file; GCFT/gclib, Wiithon and wszst could write synthetic ones |

## rom

Cartridge and disc images, executables, save files and the headers of ROMs.

| Format | Status | Consoles | Tested | Evidence | Known gaps |
|---|---|---|---|---|---|
| [cia](crates/rom/cartnip-cia) | implemented | 3DS | damage yes; fixtures yes; real files no (no CIA at hand) | pyctr 0.7.6 | Signatures; encrypted contents |
| [cro](crates/rom/cartnip-cro) | implemented | 3DS | damage yes; fixtures yes; real files yes: all 134 modules of one 3DS Pokemon ROM | `IDA_plugin_CRO` (wwylele) | The export tree and static tables, named and indexed imports, patch kinds other than 2 and 3, and the hashes are not compared with anything; CRR0 and CRS are not read; names of 4096 bytes or more are refused |
| [ds-save](crates/rom/cartnip-ds-save) | implemented | DS | damage yes; fixtures yes; real files no | DeSmuME b549f71 (its no$gba reader compiled on its own) | Saves from real consoles and from no$gba itself |
| [gb](crates/rom/cartnip-gb) | implemented | GB, GBC | damage yes; fixtures yes; real files yes: four Pokemon Game Boy and Game Boy Color ROMs, read only | RGBDS 1.0.5 `rgbfix`, `file` 5.46 | Where sources differ on the title length and licensee, choices are listed in the crate documentation |
| [gba](crates/rom/cartnip-gba) | implemented | GBA | damage yes; fixtures yes; real files yes: three GBA Pokemon ROMs parse, read only; `find_compressed` finds thousands of blocks, compared with nothing | gbafix, mGBA | The logo is neither read nor checked; the scan time is not bounded for a ROM made to be slow; save files, multiboot and BIOS are not handled |
| [gba-save](crates/rom/cartnip-gba-save) | implemented | GBA | damage yes; fixtures yes; real files yes: three GBA Pokemon ROMs, read only | VBA-M libretro detection (756d042) | Other games' strings and positions; the lookalikes this crate refuses and the looser search accepts |
| [ncsd](crates/rom/cartnip-ncsd) | implemented | 3DS | damage yes; fixtures yes; real files yes: a decrypted 3DS Pokemon ROM, read only | pyctr 0.7.6 | Card info and signature; a second reader on the real file |
| [nds](crates/rom/cartnip-nds) | implemented | DS | damage yes; fixtures yes; real files yes: three DS Pokemon ROMs, in `tests/roms` | ndspy 4.2.0 (the banner against our fixture script) | The DSi part of the header (one of the ROMs has it); banner version 0x103 beyond its first 0xA40 bytes |
| 3DSX | not started | 3DS | none yet | none yet | No file in the ROM at hand; only devkitPro's tool writes it |
| CRR0 and CRS | not started | 3DS | none yet | none yet | Only a loader's source and a wiki as references; no runnable reader |
| DOL | not started | GC, Wii | none yet | none yet | No file; `elf2dol` could make one |
| FDS | not started | NES | none yet | none yet | No file and no reader found |
| GB save files (SRAM and clock footer) | not started | GB, GBC | none yet | none yet | Small; could live in the `gb` crate; no save files |
| GCM | not started | GC | none yet | none yet | No file; pyisotools and Dolphin could check a synthetic one |
| iNES and NES 2.0 | not started | NES | none yet | none yet | Nothing to compare with: the tools that exist only write headers; no file |
| N64 header | not started | N64 | none yet | none yet | No N64 ROM and no reference tool |
| NRO and NSO | not started | Switch | none yet | none yet | No Switch file; nstool and linkle could write synthetic ones |
| SFC header | not started | SNES | none yet | none yet | No file; detection is heuristic and no headless reader was found |

## ui

Layouts, layout animations and fonts.

| Format | Status | Consoles | Tested | Evidence | Known gaps |
|---|---|---|---|---|---|
| [bcfnt](crates/ui/cartnip-bcfnt) | implemented | 3DS | damage yes; fixtures yes; real files yes: the 7 fonts of one 3DS Pokemon ROM | `bcfnt2charset` and `ResourceFormat.h` of 3dsfont, libctru | Glyph-type fonts (`CGLP`), the `CFNA` signature; the encoding is reported, not applied; compressed sheets are refused |
| [bclan](crates/ui/cartnip-bclan) | implemented | 3DS | damage yes; fixtures yes; real files yes: every animation of one 3DS Pokemon ROM | Switch-Toolbox (commit cadd6f7) | User-data entries are refused; some sections are not read; big-endian files are refused; names of 4096 bytes or more are refused |
| [bclyt](crates/ui/cartnip-bclyt) | implemented | 3DS | damage yes; fixtures yes; real files yes: every layout of one 3DS Pokemon ROM | EveryFileExplorer (2015) | The window pane beyond common fields, later parts of materials, and the `prt1` pane of later games; big-endian files are refused, and texture and font names of 4096 bytes or more |
| [nftr](crates/ui/cartnip-nftr) | implemented | DS | damage yes; fixtures yes; real files yes: the 5 fonts of DS Pokemon Black | Nds4j (`NitroFont`), NintyFont | The `TGLP` font type, rotated or vertical glyphs; version 0x0102 fonts only on our own files |
| BFFNT | not started | Wii U, Switch | none yet | none yet | No Wii U or Switch file; no reference found |
| BFLYT and BFLAN | not started | Wii U, Switch | none yet | none yet | No Wii U or Switch file; the only reader is a GUI tool |
| BRFNT | not started | Wii | none yet | none yet | No Wii file; NintyFont is the reference |
| BRLYT | not started | Wii | none yet | none yet | No Wii file; the only reader is a GUI tool |

## text

Message files.

| Format | Status | Consoles | Tested | Evidence | Known gaps |
|---|---|---|---|---|---|
| [msbp](crates/text/cartnip-msbp) | implemented | 3DS, Wii U, Switch | damage yes; fixtures yes; real files no (no file from a game) | Jungle 0.0.14, PylibMS 6.1.8 | UTF-16 and UTF-32 files read by PylibMS only; files not written by those tools |
| [msbt](crates/text/cartnip-msbt) | implemented | 3DS, Wii U, Switch | damage yes; fixtures yes; real files no (no file from a game) | PylibMS 6.1.8, pymsbt 1.0.2 (partly) | Files not written by PylibMS |
| BMG | not started | GC, Wii | none yet | none yet | No file; the GameCube and Wii variants differ between tools |

## data

Structured data, and patches.

| Format | Status | Consoles | Tested | Evidence | Known gaps |
|---|---|---|---|---|---|
| [aamp](crates/data/cartnip-aamp) | implemented | Wii U, Switch | damage yes; fixtures yes; real files no (no Wii U or Switch game at hand) | oead 1.3.0, `aamp` 1.4.1 | Files not written by oead; version 1; Switch files |
| [byaml](crates/data/cartnip-byaml) | implemented | Wii U, Switch | damage yes; fixtures yes; real files no (no Wii U or Switch game at hand) | oead 1.3.0, `byml` 2.4.5 | Files not written by oead |
| [patch](crates/data/cartnip-patch) | implemented | all | damage yes; fixtures yes; real files no | Flips ff216a7 (IPS and BPS; UPS files written by our script, as Flips cannot create them) | Creating patches is out of scope |
| Emulator save states | not started | all | none yet | none yet | Not game files; not planned |

## meta

Titles, tickets and other small records about a program.

| Format | Status | Consoles | Tested | Evidence | Known gaps |
|---|---|---|---|---|---|
| [smdh](crates/meta/cartnip-smdh) | implemented | 3DS | damage yes; fixtures yes; real files yes: the titles of one 3DS Pokemon ROM, in `tests/roms` | pyctr 0.7.6 (not the version, ratings, EULA version or StreetPass id) | The fields pyctr does not read are checked against our script only |
| [ticket](crates/meta/cartnip-ticket) | implemented | 3DS | damage yes; fixtures yes; real files no (no ticket at hand) | pyctr 0.7.6, ctrtool 1.3.0 | Fields neither tool reads rest on 3dbrew only |
| [tmd](crates/meta/cartnip-tmd) | implemented | 3DS | damage yes; fixtures yes; real files no (no TMD at hand) | pyctr 0.7.6, ctrtool 1.3.0 | The reserved fields and the signature are not read |
| CDN title layout (cetk, tmd, contents) | not started | 3DS | none yet | none yet | Thin; waits for ticket and tmd, which are done; pyctr `CDNReader` could check it |
| FIRM | not started | 3DS | none yet | none yet | System image, not game files; not planned |
| Mii data | not started | 3DS, Wii | none yet | none yet | Spec only; no files |
| Title and seed tables (`title.db`, `seeddb.bin`, `movable.sed`) | not started | 3DS | none yet | none yet | System files, not game files; not planned |

Some formats span generations; each is listed where it is most used. If two consoles use one name
for different formats, the console's codename comes first: `ctr-romfs` for 3DS, `nx-romfs` for
Switch.
