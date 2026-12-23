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
| ComputeImageOpacity | 11791.9 | 11202.4 | 1.05x |
| ComputeImageOpacityChipset | 89204.8 | 36207.5 | 2.46x |
| Create | 5021.4 | 4982.2 | 1.01x |
| Blit | 11400.2 | 7024.0 | 1.62x |
| BlitFast | 6372.2 | 6090.6 | 1.05x |
| TiledBlit | 134.4 | 130.2 | 1.03x |
| TiledBlitOffset | 2075.1 | 1375.8 | 1.51x |
| Fill | 5000.2 | 4963.0 | 1.01x |
| FillRectOpaque | 21510.5 | 5170.1 | 4.16x |
| Clear | 4976.6 | 4963.3 | 1.00x |
| ClearRect | 4992.1 | 5416.3 | 0.92x |
| BlitMixed | 42320.2 | 45444.4 | 0.93x |
| BlitMixedHalf | 58976.2 | 73348.1 | 0.80x |
| BlitMixedSplit | 164598.8 | 46747.8 | 3.52x |
| BlitSprite | 15168.9 | 9186.6 | 1.65x |
| BlitSpriteHalf | 31992.3 | 52536.0 | 0.61x |
| TiledBlitMixed | 57808.9 | 56017.5 | 1.03x |
| FillRectHalf | 21557.2 | 24974.2 | 0.86x |

- Ranges of switches: the original stores each switch in one bit and changes them one by
  one, the port in one byte. Games rarely change many switches at once.
- `BlitSpriteHalf`, `BlitMixedHalf`: the original's library does not calculate the
  invisible parts of a half transparent picture.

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
