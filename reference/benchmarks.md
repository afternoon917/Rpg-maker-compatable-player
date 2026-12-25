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
| VariableGet | 1.5 | 2.1 | 0.73x |
| VariableSet | 2.1 | 2.3 | 0.92x |
| VariableSetRange | 41.7 | 43.7 | 0.96x |
| VariableAdd | 3.4 | 2.5 | 1.38x |
| VariableAddRange | 554.2 | 372.4 | 1.49x |
| VariableSub | 3.3 | 2.5 | 1.33x |
| VariableSubRange | 370.8 | 371.8 | 1.00x |
| VariableMult | 3.9 | 2.7 | 1.45x |
| VariableMultRange | 935.2 | 687.7 | 1.36x |
| VariableDiv | 3.4 | 2.6 | 1.29x |
| VariableDivRange | 1673.1 | 1678.0 | 1.00x |
| VariableMod | 3.4 | 2.6 | 1.30x |
| VariableModRange | 1619.2 | 1608.9 | 1.01x |
| VariableSetRangeVariable | 61.9 | 63.6 | 0.97x |
| VariableSetRangeVariableIndirect | 1751.4 | 1275.8 | 1.37x |
| VariableSetRangeRandom | 3985.9 | 3481.4 | 1.14x |
| SwitchGetUsed | 1.7 | 2.2 | 0.75x |
| SwitchSet | 2.9 | 3.8 | 0.78x |
| SwitchFlip | 3.2 | 3.4 | 0.94x |
| SwitchSetRange | 1340.0 | 7.3 | 182.31x |
| SwitchFlipRange | 1493.6 | 19.8 | 75.36x |
| ComputeImageOpacity | 12087.1 | 12731.4 | 0.95x |
| ComputeImageOpacityChipset | 86704.6 | 36410.5 | 2.38x |
| Create | 5054.5 | 5017.1 | 1.01x |
| Blit | 11754.0 | 7237.6 | 1.62x |
| BlitFast | 6404.7 | 6067.0 | 1.06x |
| TiledBlit | 135.7 | 349.9 | 0.39x |
| TiledBlitOffset | 2050.9 | 2124.0 | 0.97x |
| StretchBlitRect | 41668.6 | 55301.7 | 0.75x |
| FlipBlit | 40740.2 | 19520.3 | 2.09x |
| WaverBlit | 77943.0 | 47307.6 | 1.65x |
| HueChangeBlit | 418063.2 | 40128.7 | 10.42x |
| ToneBlit | 53411.7 | 21177.6 | 2.52x |
| BlendBlit | 168360.0 | 108774.6 | 1.55x |
| Flip | 38810.6 | 10122.9 | 3.83x |
| MaskedBlit | 207021.4 | 12018.5 | 17.23x |
| MaskedColorBlit | 158049.1 | 13679.5 | 11.55x |
| Blit2x | 26982.5 | 25956.6 | 1.04x |
| Fill | 5023.3 | 4990.1 | 1.01x |
| FillRectOpaque | 21644.4 | 5706.2 | 3.79x |
| Clear | 4995.5 | 4980.9 | 1.00x |
| ClearRect | 5021.9 | 5115.4 | 0.98x |
| BlitMixed | 41799.0 | 46269.7 | 0.90x |
| BlitMixedHalf | 59132.5 | 69210.5 | 0.85x |
| BlitMixedSplit | 164298.8 | 50191.7 | 3.27x |
| BlitSprite | 15127.6 | 8720.2 | 1.73x |
| BlitSpriteHalf | 32371.2 | 27336.7 | 1.18x |
| TiledBlitMixed | 59317.4 | 57839.5 | 1.03x |
| BlitTiles | 27644.7 | 18873.5 | 1.46x |
| BlitFastTiles | 20008.8 | 12705.6 | 1.57x |
| ZoomMixed | 59560.1 | 73979.9 | 0.81x |
| ZoomMixedHalf | 71638.0 | 100040.7 | 0.72x |
| ZoomSprite | 35460.6 | 46496.9 | 0.76x |
| RotateMixed | 122671.3 | 98219.4 | 1.25x |
| RotateSpriteHalf | 164124.8 | 114690.3 | 1.43x |
| WaverMixed | 51403.5 | 69062.4 | 0.74x |
| FlipMixed | 60748.5 | 57794.9 | 1.05x |
| ToneMixed | 264951.7 | 175508.7 | 1.51x |
| ToneMixedGray | 643325.4 | 397026.6 | 1.62x |
| ToneSprite | 231252.0 | 55886.6 | 4.14x |
| ToneSpriteOnlyGray | 327145.8 | 246984.5 | 1.32x |
| ToneScreen | 602427.0 | 350237.9 | 1.72x |
| BlendMixed | 111369.3 | 146944.0 | 0.76x |
| HueChangeMixed | 690078.0 | 802511.1 | 0.86x |
| MaskedGlyphs | 91852.9 | 258393.9 | 0.36x |
| FillRectHalf | 21567.6 | 25393.1 | 0.85x |

- Ranges of switches: the original stores each switch in one bit and changes them one by
  one, the port in one byte. Games rarely change many switches at once.
- The rows from `ComputeImageOpacity` on are from a later run than those above, when all of
  drawing was ported.
- The port is slower mainly with single glyphs (`MaskedGlyphs`), one small tile (`TiledBlit`, some
  hundred nanoseconds) and enlarged pictures (`Zoom...`). Whole texts, maps and frames
  are faster, see below.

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
walks in turn, three times; of each frame the fastest of the three counts. Only frames of the map.

| Walks | frames | original | port | faster | median of the walks |
|---|---:|---:|---:|---:|---:|
| 46 of the set `maps` | 38145 | 267.1 | 90.3 | 2.96x | 1.31x |
| 25 of the random games | 30059 | 784.3 | 474.8 | 1.65x | 1.49x |
| 82 of the random games for drawing | 68547 | 214.0 | 132.9 | 1.61x | 1.45x |

- The port was faster on average in every walk, by 1.12x at least. The first row is high because of
  one map whose events never wait: 25.3 milliseconds against 5.0. Look at the median.
- Single frames can be a little slower: while a map without pictures fades in, 53 against 60.
- A frame that loads a map takes 1 to 3 milliseconds, about half the time of the original.
- Most of the time goes to blending rows of pixels: half transparent pictures, the tint of the whole
  screen, and flashes. An ordinary map takes 35 to 60 microseconds.
- All of this is from a shared cloud machine (x86-64). The phone was not measured.

The same for the frames of battles. "Troops" are battle tests of the test games with their own
pictures, the others games of `battle_games.py`. The last columns are single frames: the one in the
middle, and the one that only 1 of 100 is slower than (original / port).

| Battles | frames | original | port | faster | median frame | 99 of 100 |
|---|---:|---:|---:|---:|---:|---:|
| 16 games of 2003 | 29134 | 168.4 | 114.5 | 1.47x | 111 / 68 | 987 / 806 |
| 16 games of 2003, English | 25436 | 427.4 | 304.8 | 1.40x | 90 / 65 | 4323 / 3730 |
| 16 games of 2000 | 28732 | 144.0 | 83.0 | 1.74x | 91 / 54 | 790 / 419 |
| 13 troops of 2003 | 10023 | 137.5 | 80.9 | 1.70x | 109 / 90 | 518 / 327 |
| 13 troops of 2000 | 15003 | 145.2 | 72.6 | 2.00x | 131 / 61 | 342 / 480 |

- The last number is slower than the original: a battle animation that flashes the whole background.
  Each such frame draws the color through the alpha channel of the picture, about 0.14 milliseconds
  more than in the original (`Bitmap::blend_blit`). An opaque picture would not need that.
