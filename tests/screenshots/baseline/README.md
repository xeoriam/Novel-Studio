# Screenshot baselines

Baseline PNGs (`dashboard.png`, `manuscript.png`, …) belong here,
generated with:

```bash
bash scripts/screenshot.sh --update-baseline
```

Generate or confirm them on a machine with a real GPU/Wayland
session. Baselines captured under Xvfb + lavapipe (X11 software
rendering) differ in fonts/theme/scaling from the real desktop and
only prove the UI still renders under Xvfb — see
`docs/REGRESSION.md`. No baseline is committed yet, so
`scripts/screenshot.sh` currently exits 2 (captured, nothing to
compare), which is deliberately not a pass.
