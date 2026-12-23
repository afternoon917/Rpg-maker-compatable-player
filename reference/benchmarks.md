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
