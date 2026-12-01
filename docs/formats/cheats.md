# Cheat codes

The options screen `CM_Cheat_Codes` (FUN_0034A7A0) shows the on-screen keyboard (`KeyboardShown`, `txtR2Prompt`) and
passes the entered text to **FUN_0034A4B0**. That function encodes the text with FUN_0034A438 and compares the
result (FUN_00432EC8, `strcmp`) with sixteen encoded strings at 0x653ADC..0x653B63. A match returns −1 (accepted),
no match 0.

## Encoding (FUN_0034A438)

For character i (0-based) of the entered text: v = c + 0x45 + i; out = 'A' + (v − 0x41) mod 58 (or '{' + … when
v < 0x41, which no printable input reaches). So the stored form is 'A' + (c + 4 + i) mod 58, and decoding picks
the input character in that residue class (all codes decode to lower-case letters except the first letter of one).

## Codes and their effects

| Stored | Code | Effect in FUN_0034A4B0 |
|---|---|---|
| `CAnrIHzH` | `roadtrip` | DAT_00619B1C = DAT_00619B1D = 1 |
| `nDBGHsFMGNMU` | `crosscountry` | same as `roadtrip` |
| `FDooCIGJtQG` | `urbansprawl` | same as `roadtrip` |
| `sKCsGqxJH` | `hyperagro` | DAT_0061B1B8 = 1 |
| `orrBH` | `dfens` | DAT_00619ACC = 1 |
| `lxywC` | `allin` | DAT_00619ACC = 0 |
| `]vAF` | `Rjnr` (first letter upper-case: 'R' is the only printable input for ']') | DAT_00619ACC = 2 |
| `zzGvtHFsw` | `ontheroad` | DAT_0061624D = 1 |
| `CuzpJA` | `rimbuk` | (DAT_00619E00 +0x0C) +0xAC0 −= 1 while > 0 |
| `vGoAxH` | `kubmir` | (DAT_00619E00 +0x0C) +0xAC0 += 1 while ≤ 99999 |
| `EDLHwyJsMBJIB` | `trythisathome` | toggles DAT_00619D64: the two-wheeler fire/smoke effect and its sound (audio.md "Cheat-only bike loop") |
| `rqGvtquB` | `getheadj` | DAT_00619D68 = 0 |
| `rqGvtquC` | `getheadk` | DAT_00619D68 = 1 |
| `rqGvtquD` | `getheadl` | DAT_00619D68 = 2 |
| `rqGvtquE` | `getheadm` | DAT_00619D68 = 3 |
| `xpxHyH` | `mdktjr` | DAT_0061489E = 1 |

The meanings of DAT_00619B1C/1D, DAT_0061B1B8, DAT_00619ACC, DAT_0061624D, the +0xAC0 counter, DAT_00619D68 and
DAT_0061489E are not traced yet (checklist G-12).
