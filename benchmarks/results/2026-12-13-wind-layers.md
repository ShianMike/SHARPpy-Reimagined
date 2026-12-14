# Shared wind samples for surface layers

Windows x64, Intel Core i5-1235U, rustc 1.99.1, locked dependencies,
optimized bench profile. Baseline `ae4c1ab32771b85dd21382717b7c865e3dbb014f`
(3.11.2). Build each revision once and use fresh processes in base, patch,
patch, base order. The median pools 30 samples per revision after dividing
each sample time by its iteration count.

The five-layer kinematics benchmark requests 500, 1000, 3000, 4000 and
6000 m above ground. Every layer used to create and interpolate its own
1 hPa grid starting at the same surface. The patch shares the steps to the
deepest layer and evaluates each exact top separately. The Bunkers 6 km
layer is always included. Both wind components retain independent masks.
The integration order within each layer is unchanged.

```powershell
cargo bench --locked --manifest-path rust/sharpmod-rs/Cargo.toml --bench kernels -- `
  'profile_kinematics' --warm-up-time 0.4 --sample-size 15 --measurement-time 1 --noplot
```

| Workload | Base µs | Patch µs | Time change |
| --- | ---: | ---: | ---: |
| profile_kinematics_128 | 50.09 | 24.88 | -50.3% |
| profile_kinematics_32 | 41.91 | 20.34 | -51.5% |

The regression independently reconstructs weighted and unweighted means
with fractional, repeated and unavailable tops. A local differential check
also compared 128,500 output values from 1,000 generated profiles with the
original implementation. All non-NaN values matched bit for bit, with the
same NaN positions. The benchmark covers the full kinematics call only.
Savings depend on the number and depth of overlapping layers.

## Samples in ns per call, rounded to one decimal

```text
profile_kinematics_128
base 56144.5 57587.0 70005.7 62518.2 65451.1 58230.5 71720.5 51240.9 51929.2 50102.9 50075.4 48977.9 49550.5 61928.8 54274.7
patch 23288.5 22373.3 23829.3 22790.6 25325.0 23027.2 25003.0 23006.8 23740.0 24434.6 23703.1 23581.7 24822.6 25957.2 24946.4
patch2 24928.1 25003.1 24119.6 23592.5 24457.2 24705.0 25775.1 31479.8 25818.4 29135.5 29487.6 27215.3 27041.7 25452.6 25679.3
base2 53829.0 48632.0 48363.3 44509.5 44585.5 46641.2 43873.2 46316.7 55095.5 47387.2 51119.0 47314.2 44222.2 42622.2 45453.2

profile_kinematics_32
base 43683.1 42092.9 42919.0 41414.0 41206.0 43895.2 42819.6 47040.5 48004.0 43721.6 43893.3 48441.2 47640.0 49733.7 47595.8
patch 20929.0 20493.8 20305.8 22238.6 27704.2 21884.0 19769.5 19493.3 21383.2 20981.6 20280.8 19900.1 20302.0 20258.8 19682.7
patch2 18710.6 20370.0 22095.9 22670.6 20723.1 21252.4 21726.7 20744.3 19198.3 20524.8 20260.1 19462.0 19148.9 18651.3 17748.8
base2 41718.1 40444.2 41279.5 41299.2 40977.3 40845.5 40235.1 40451.2 40681.5 39582.3 43770.4 39976.8 40645.9 40894.0 42239.3
```
