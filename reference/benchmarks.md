# Benchmarks of the original engine

CPU time per operation in nanoseconds: median of 5 repetitions, each at least 0.05 s.
Engine: EasyRPG Player 63a773f with `patches/0001-reference-hooks.patch`, GCC 13, `-O2`, pixman 0.42.2.
Machine: cloud container, Intel Xeon 2.30 GHz, 4 cores.

The numbers are only good for a comparison on the same machine at the same time.
The column cv is the variation between the repetitions; above 5% the value is rough.
`bench/rtp.cpp` is left out because it needs a frontend's file system.

## bitmap

| Benchmark | ns | cv |
|---|---:|---:|
| FindFormatSingle | 2.4 | 0.8% |
| FindFormat | 10.4 | 3.6% |
| ComputeImageOpacity | 60212.8 | 0.1% |
| ComputeImageOpacityChipset | 101260.4 | 0.6% |
| Create | 5026.1 | 0.2% |
| Blit | 11548.1 | 0.9% |
| BlitFast | 6468.9 | 1.2% |
| TiledBlit | 134.4 | 0.8% |
| TiledBlitOffset | 2040.8 | 1.8% |
| StretchBlit | 41661.9 | 0.6% |
| StretchBlitRect | 41942.8 | 7.8% |
| FlipBlit | 40968.4 | 12.3% |
| ZoomOpacityBlit | 2790.9 | 0.7% |
| RotateZoomOpacityBlit | 2641.5 | 0.3% |
| WaverBlit | 77148.8 | 0.1% |
| Fill | 4964.6 | 0.1% |
| FillRect | 112921.0 | 2.4% |
| Clear | 4947.5 | 0.3% |
| ClearRect | 4996.5 | 7.3% |
| HueChangeBlit | 547109.8 | 17.3% |
| ToneBlit | 53718.0 | 1.3% |
| BlendBlit | 167396.9 | 0.4% |
| Flip | 37943.5 | 0.4% |
| MaskedBlit | 203680.0 | 0.3% |
| MaskedColorBlit | 155845.5 | 0.3% |
| Blit2x | 26528.8 | 0.7% |
| TransformRectangle | 41.2 | 1.3% |
| EffectsBlit | 78433.8 | 0.6% |

## draw

| Benchmark | ns | cv |
|---|---:|---:|
| DrawSort | 47335.2 | 2.4% |
| DrawSortLocality | 47920.2 | 14.8% |

## font

| Benchmark | ns | cv |
|---|---:|---:|
| FontSizeStr | 570.1 | 0.4% |
| FontSizeChar | 13.3 | 0.1% |
| vRender | 61.3 | 0.4% |
| Render | 1845.7 | 0.2% |

## pixel_format

| Benchmark | ns | cv |
|---|---:|---:|
| BlitBGRA_a | 11466.7 | 1.3% |
| BlitRGBA_a | 11354.0 | 0.5% |
| BlitABGR_a | 172100.2 | 0.3% |
| BlitARGB_a | 77261.0 | 6.3% |
| BlitBGRA_n | 5986.7 | 0.3% |
| BlitRGBA_n | 6001.6 | 0.7% |
| BlitABGR_n | 98321.4 | 2.1% |
| BlitARGB_n | 6159.8 | 0.2% |

## switches

| Benchmark | ns | cv |
|---|---:|---:|
| SwitchGet | 1.7 | 0.3% |
| SwitchSet | 3.3 | 2.7% |
| SwitchFlip | 2.6 | 0.0% |
| SwitchSetRange | 1886.1 | 0.5% |
| SwitchFlipRange | 1486.3 | 0.3% |

## text

| Benchmark | ns | cv |
|---|---:|---:|
| TextDrawStrSystem | 76642.9 | 0.2% |
| TextDrawStrColor | 33798.0 | 2.2% |
| TextDrawCharSystem | 1892.7 | 0.5% |
| TextDrawCharSystemEx | 4.5 | 0.5% |
| TextDrawCharColor | 803.0 | 0.7% |
| TextDrawCharColorEx | 3.9 | 0.1% |

## utils

| Benchmark | ns | cv |
|---|---:|---:|
| ReplacePlaceholders | 65.3 | 1.1% |

## variables

| Benchmark | ns | cv |
|---|---:|---:|
| VariableGet | 2.1 | 0.1% |
| VariableSet | 3.3 | 0.3% |
| VariableAdd | 3.6 | 1.1% |
| VariableSub | 3.3 | 0.2% |
| VariableMult | 4.2 | 1.1% |
| VariableDiv | 3.5 | 0.1% |
| VariableMod | 3.6 | 1.0% |
| VariableSetRange | 142.7 | 4.1% |
| VariableAddRange | 557.3 | 2.6% |
| VariableSubRange | 553.8 | 0.9% |
| VariableMultRange | 554.1 | 0.7% |
| VariableDivRange | 1603.6 | 0.1% |
| VariableModRange | 1609.6 | 0.2% |
| VariableSetRangeVariable | 1255.0 | 1.7% |
| VariableSetRangeVariableIndirect | 1758.0 | 0.3% |
| VariableSetRangeRandom | 3850.0 | 1.0% |

# The original and the port

Median of 7 rounds in nanoseconds on the same machine while nothing else ran, made with
`bench_ops.py`. Here the original is built with clang 18 and `-O2`, as `build_bench.sh`
does it, because the Android app is built with clang too. GCC makes some of its loops
slower, up to 20 times (`VariableSetRangeVariable` above). The port is built with Rust 1.97.

The phone was not measured. It has an ARM processor, for which pixman, the original's
drawing library, has other code than for a PC.

| Benchmark | original | port | faster |
|---|---:|---:|---:|
| VariableGet | 1.8 | 2.2 | 0.82x |
| VariableSet | 2.9 | 2.3 | 1.26x |
| VariableSetRange | 45.6 | 44.2 | 1.03x |
| VariableAdd | 4.5 | 2.5 | 1.82x |
| VariableAddRange | 687.3 | 388.3 | 1.77x |
| VariableSub | 3.5 | 2.5 | 1.41x |
| VariableSubRange | 448.0 | 384.6 | 1.16x |
| VariableMult | 4.5 | 2.8 | 1.60x |
| VariableMultRange | 1015.4 | 701.3 | 1.45x |
| VariableDiv | 4.9 | 2.7 | 1.79x |
| VariableDivRange | 1707.1 | 1713.8 | 1.00x |
| VariableMod | 4.8 | 2.8 | 1.74x |
| VariableModRange | 1639.3 | 1668.8 | 0.98x |
| VariableSetRangeVariable | 66.8 | 62.9 | 1.06x |
| VariableSetRangeVariableIndirect | 1939.4 | 1404.7 | 1.38x |
| VariableSetRangeRandom | 4032.0 | 3526.3 | 1.14x |
| SwitchGetUsed | 1.9 | 2.2 | 0.85x |
| SwitchSet | 3.5 | 3.8 | 0.91x |
| SwitchFlip | 4.1 | 3.5 | 1.19x |
| SwitchSetRange | 1360.0 | 10.5 | 129.28x |
| SwitchFlipRange | 1514.6 | 20.7 | 73.10x |
| ComputeImageOpacity | 11786.2 | 12954.1 | 0.91x |
| ComputeImageOpacityChipset | 85751.6 | 40903.8 | 2.10x |
| Create | 5019.5 | 5386.6 | 0.93x |
| Blit | 11535.6 | 7325.7 | 1.57x |
| BlitFast | 6351.1 | 6172.4 | 1.03x |
| TiledBlit | 135.0 | 189.7 | 0.71x |
| TiledBlitOffset | 2101.4 | 1431.1 | 1.47x |
| StretchBlitRect | 41672.4 | 11204.5 | 3.72x |
| ZoomOpacityBlit | 2761.9 | 1739.3 | 1.59x |
| RotateZoomOpacityBlit | 2652.6 | 1792.3 | 1.48x |
| FlipBlit | 40653.9 | 16234.7 | 2.50x |
| WaverBlit | 77115.7 | 43870.8 | 1.76x |
| HueChangeBlit | 424381.8 | 39753.3 | 10.68x |
| EffectsBlit | 78430.8 | 44766.9 | 1.75x |
| ToneBlit | 53990.2 | 21020.1 | 2.57x |
| BlendBlit | 170239.2 | 17914.8 | 9.50x |
| Flip | 38747.0 | 10029.4 | 3.86x |
| MaskedBlit | 206679.5 | 4214.5 | 49.04x |
| MaskedColorBlit | 156930.0 | 7588.2 | 20.68x |
| Blit2x | 26948.4 | 13793.4 | 1.95x |
| Fill | 4984.2 | 5129.7 | 0.97x |
| FillRectOpaque | 24105.3 | 5095.3 | 4.73x |
| Clear | 5099.4 | 4998.2 | 1.02x |
| ClearRect | 5233.1 | 5476.7 | 0.96x |
| BlitMixed | 46500.7 | 46101.4 | 1.01x |
| BlitMixedHalf | 61032.0 | 68658.1 | 0.89x |
| BlitMixedSplit | 184095.0 | 49969.3 | 3.68x |
| BlitSprite | 20037.6 | 9241.2 | 2.17x |
| BlitSpriteHalf | 42593.4 | 27569.7 | 1.54x |
| TiledBlitMixed | 98379.6 | 57338.7 | 1.72x |
| BlitTiles | 47412.4 | 19598.0 | 2.42x |
| BlitFastTiles | 34408.4 | 16146.2 | 2.13x |
| ZoomMixed | 103349.7 | 63979.2 | 1.62x |
| ZoomMixedHalf | 116473.6 | 85316.6 | 1.37x |
| ZoomSprite | 55710.5 | 46206.5 | 1.21x |
| RotateMixed | 203961.2 | 97118.7 | 2.10x |
| RotateSpriteHalf | 174635.9 | 115621.6 | 1.51x |
| WaverMixed | 62161.1 | 63106.7 | 0.99x |
| FlipMixed | 63103.9 | 56204.8 | 1.12x |
| ToneMixed | 355928.5 | 206722.7 | 1.72x |
| ToneMixedGray | 916395.7 | 518430.7 | 1.77x |
| ToneSprite | 286740.3 | 55901.8 | 5.13x |
| ToneSpriteOnlyGray | 329119.0 | 246804.1 | 1.33x |
| ToneScreen | 662833.4 | 344177.9 | 1.93x |
| BlendMixed | 115105.0 | 153800.0 | 0.75x |
| HueChangeMixed | 943649.4 | 848918.6 | 1.11x |
| MaskedGlyphs | 93658.1 | 139450.6 | 0.67x |
| FillRectHalf | 23726.5 | 24829.0 | 0.96x |
| FontSizeStr | 523.3 | 292.5 | 1.79x |
| FontSizeChar | 8.5 | 8.5 | 1.00x |
| Render | 1874.5 | 358.6 | 5.23x |
| TextDrawCharSystem | 1971.7 | 320.7 | 6.15x |
| TextDrawCharColor | 915.5 | 189.2 | 4.84x |
| TextDrawStrSystem | 82699.0 | 11542.7 | 7.16x |
| TextDrawStrColor | 39122.7 | 7046.1 | 5.55x |

- Ranges of switches: the original stores each switch in one bit and changes them one by
  one, the port in one byte. Games rarely change many switches at once.
- The port is slower with single glyphs through a mask (`MaskedGlyphs`), with one small tile (`TiledBlit`,
  50 nanoseconds more), and by up to a quarter with some half transparent pictures (`Zoom...`,
  `WaverMixed`, `BlendMixed`, `HueChangeMixed`). Reading a variable or a switch takes half a
  nanosecond more. Texts are 5 to 7 times faster, and whole maps and frames are faster too, see below.
- Of the benchmarks that are also in the first table above, the original as GCC builds it, these are
  slower: `SwitchGet`, `SwitchSet`, `SwitchFlip` and `TiledBlit` by up to 50 nanoseconds, `ClearRect`,
  `VariableDivRange` and `VariableMultRange` by 5 to 30 percent.

Processor time of the whole `headless` program in milliseconds, median of 9 runs:

| Work | original | port | faster |
|---|---:|---:|---:|
| `lcf digest`, all files of TestGame-2003 (read, make XML, write twice) | 92.1 | 39.7 | 2.32x |
| `lcf digest`, all files of TestGame-2000 | 535.2 | 219.7 | 2.44x |
| `lcf digest`, 32 saves | 512.2 | 306.3 | 1.67x |
| `files find`, folder with 2000 files, 1 search | 3.6 | 1.6 | 2.33x |
| the same, 40000 searches | 562.6 | 38.9 | 14.44x |
| `files find`, ZIP with 2000 files, 1 search | 9.7 | 2.4 | 4.13x |
| the same, 40000 searches | 308.0 | 32.4 | 9.50x |

## Updating a map

Time to update one frame in microseconds, without drawing, because the port did not draw
when this was measured. Both programs ran the same generated games with the same keys and random numbers
(`headless play --timing`) and gave the same states in every frame. The original is built
with clang 18 and `-O2` as above. A copy of it was changed for this: it takes the time
before and after the update, skips the drawing, and leaves out the time in which the
update prepares sprites, texts and images. The unchanged driver counts the drawing too, so
its numbers cannot be compared with those of the port.

Eight runs of each program in changing order, 1781 frames per run after the first 120. The
numbers are the median of the runs, in brackets the fastest and the slowest one.

| Game | original | port | faster | at least |
|---|---:|---:|---:|---:|
| 2003, 6 events | 1.30 (1.27 to 1.33) | 0.44 (0.43 to 1.18) | 2.9x | 2.6x |
| 2003, 156 events, 150 of them moving | 38.5 (38.3 to 55.6) | 13.9 (13.8 to 14.2) | 2.8x | 2.7x |
| 2003, 156 events, new pages in every frame | 8.34 (8.30 to 8.56) | 6.48 (6.43 to 6.53) | 1.3x | 1.2x |
| 2003, 20 parallel events, 17500 commands per frame | 433 (431 to 471) | 292 (289 to 298) | 1.5x | 1.2x |
| 2003, 50 moving pictures | 1.81 (1.78 to 2.65) | 0.92 (0.90 to 0.93) | 2.0x | 1.8x |
| 2003, messages and choices | 1.07 (1.06 to 2.20) | 0.30 (0.29 to 0.31) | 3.6x | 2.7x |
| 2000, 6 events | 1.28 (1.25 to 1.34) | 0.45 (0.44 to 0.47) | 2.9x | 2.6x |
| 2000, 156 events, 150 of them moving | 38.7 (38.3 to 39.4) | 13.9 (13.8 to 15.4) | 2.8x | 2.7x |
| 2000, 156 events, new pages in every frame | 8.44 (8.38 to 8.88) | 6.49 (6.44 to 10.69) | 1.3x | 1.2x |
| 2000, 20 parallel events, 17500 commands per frame | 432 (425 to 443) | 292 (287 to 311) | 1.5x | 1.2x |
| 2000, 50 moving pictures | 1.82 (1.79 to 2.62) | 0.92 (0.91 to 1.28) | 2.0x | 1.8x |
| 2000, messages and choices | 1.08 (1.05 to 1.41) | 0.29 (0.29 to 0.47) | 3.7x | 2.8x |

"At least" is the careful number. It takes the cost of the extra clocks off the original
and compares it with the slower of two builds of the port. Where the compiler happens to
place the code matters a lot for the parallel events: the same source needed 292 or 335
microseconds in the port, and 395 or 433 in the original. Trust that row only roughly.

The recorded walks, one run each, without the first 100 map frames:

| Walks | frames | original | port | faster |
|---|---:|---:|---:|---:|
| 546 walks through the test games | 477872 | 51.7 | 12.6 | 4.1x |
| 576 walks through random games | 523433 | 3.72 | 1.27 | 2.9x |

The first row comes mostly from a few maps of the 2000 game that are very slow in the
original. The port was faster on average in each of these walks. 25 more walks are left
out: the original takes random numbers while it draws fog, so it plays them differently
when it does not draw.

What the numbers do not say:

- They come from a shared cloud machine (x86-64), not from a phone. They are elapsed time,
  so other work on the machine counts: single runs took almost three times as long.
- This is the update alone, measured before the port could draw. Drawing fills the cache of the
  processor, so an update after it is slower. Whole frames are below.
- The games are generated for this test. Real games mix all of these.

## Whole frames

Processor time of a frame in microseconds, update and picture (`headless play --timing`). The
original is unchanged and built with clang 18 and `-O2`. Both programs played the same recorded
walks in turn, three times; of each frame the fastest of the three counts. The last columns are single
frames: the one in the middle, and the one that only 1 of 100 is slower than (original / port).

Frames of the map:

| Walks | frames | original | port | faster | median of the walks | median frame | 99 of 100 |
|---|---:|---:|---:|---:|---:|---:|---:|
| 46 of the set `maps` | 46185 | 88.1 | 58.7 | 1.50x | 1.40x | 51 / 47 | 345 / 172 |
| 25 of the random games | 23547 | 254.6 | 164.1 | 1.55x | 1.50x | 107 / 81 | 3127 / 1768 |
| 60 of the random games for drawing | 47822 | 262.2 | 159.4 | 1.65x | 1.44x | 81 / 66 | 4270 / 2241 |
| 30 games with the Maniac patch | 14633 | 245.0 | 155.0 | 1.58x | 1.45x | 105 / 84 | 1863 / 988 |
| 20 games with DynRPG | 7103 | 307.9 | 217.0 | 1.42x | 1.27x | 164 / 144 | 3757 / 3039 |
| 20 games with commands of EasyRPG | 10207 | 168.9 | 122.9 | 1.37x | 1.36x | 104 / 90 | 975 / 569 |

Frames of battles. "Troops" are battle tests of the test games with their own pictures, the others games of
`battle_games.py`:

| Battles | frames | original | port | faster | median of the walks | median frame | 99 of 100 |
|---|---:|---:|---:|---:|---:|---:|---:|
| 16 games of 2003 | 32554 | 375.7 | 224.0 | 1.68x | 1.42x | 94 / 67 | 5236 / 2798 |
| 16 games of 2003, English | 29051 | 407.5 | 291.7 | 1.40x | 1.32x | 101 / 70 | 3207 / 2652 |
| 16 games of 2000 | 26093 | 111.9 | 61.0 | 1.83x | 1.83x | 106 / 54 | 440 / 302 |
| 13 troops of 2003 | 12176 | 160.0 | 76.7 | 2.09x | 2.04x | 204 / 82 | 458 / 242 |
| 13 troops of 2000 | 15468 | 144.0 | 64.5 | 2.23x | 2.21x | 131 / 57 | 339 / 277 |
| 20 games with the Maniac patch in 2000 and 2003 | 19056 | 313.3 | 186.9 | 1.68x | 1.74x | 138 / 73 | 2953 / 2071 |

The generated games of "Updating a map", now with their pictures (seven turns):

| Game | original | port | faster |
|---|---:|---:|---:|
| 2003, 6 events | 49.3 | 37.0 | 1.33x |
| 2003, 156 events, 150 of them moving | 197.7 | 156.0 | 1.27x |
| 2003, 156 events, new pages in every frame | 204.3 | 129.7 | 1.58x |
| 2003, 20 parallel events, 17500 commands per frame | 474.7 | 382.4 | 1.24x |
| 2003, 50 moving pictures | 1490.6 | 462.8 | 3.22x |
| 2003, messages and choices | 57.9 | 44.4 | 1.30x |

- The port was faster on average in every walk but one: a battle game took 86 microseconds against 84.
  Measured three times again, it was 1.15x to 1.23x faster, so this was the machine. The next slowest
  walk was 1.04x faster.
- Single frames can be slower: while a map without pictures fades in, 53 against 60 microseconds, and
  single frames that need a new picture or font by up to 2 milliseconds. A game has 16.7 milliseconds for
  a frame.
- A frame that loads a map takes 1 to 3 milliseconds, about half the time of the original.
- Most of the time goes to blending rows of pixels: half transparent pictures, the tint of the whole
  screen, and flashes. An ordinary map takes 35 to 60 microseconds.
- All of this is from a shared cloud machine (x86-64). The phone was not measured.
