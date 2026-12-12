# AVIary brand

## Logo

- `logo.png`: the wordmark "aVIary" with birds, supplied by the owner on 2026-12-12 (master, 2172×724). Use it as is; do not redraw or recolour it.
- `logo-1200.png`: the same logo scaled to 1200 px wide, the copy the app bundles.
- `icon-source.png`: the app icon, made from the logo's two small birds on the logo's night purple. All Tauri icon sizes in `app/src-tauri/icons/` are generated from it with `npx tauri icon src/assets/brand/icon-source.png`.
- The product name is written **AVIary** in running text.

**Decision note.** The logo's sunset gradient, heavy lettering and stand-out "VI" are close to the look of a well-known game's logo. That was pointed out on 2026-12-12; the owner chose to use the logo as it is and accepted the trade-dress risk. Do not add anything that pushes it closer (no Pricedown-like fonts in the UI, no game artwork, trailer stills or game names in the product).

## Colours (from the logo)

| Token | Hex | Use |
|---|---|---|
| `--brand-night` | `#360251` | dark theme background |
| `--brand-magenta` | `#E804D7` | decoration and large text only (4.2:1 on night) |
| `--brand-pink` | `#FC2FB1` | main accent, primary buttons |
| `--brand-coral` | `#FD715F` | illustrations |
| `--brand-orange` | `#FEA13A` | warnings |
| `--brand-sun` | `#FDDD0F` | "works" badges, focus ring |
| `--brand-ink` | `#2A0040` | text on pink, yellow and light surfaces |

The sunset gradient (`--brand-sunset`) is for the logo, the loading bird and success illustrations, not for text or controls.

## Contrast (WCAG AA, checked)

| Pair | Ratio |
|---|---|
| text `#FFF4FB` on night | 15.3 |
| muted `#D9C2E6` on night | 10.0 |
| pink on night | 4.8 |
| ink on pink button | 5.3 (white on pink is 3.4: **don't**) |
| sun on night | 12.1 |
| ink on light base `#FFF6E8` | 16.7 |
| light-theme accent `#B0127F` on light base | 6.1 |

## Type

Inter Variable, self-hosted through `@fontsource-variable/inter` (no CDN). Body text at least 14 px (15 px default).

## Illustrations (to do, M3)

Birds from the logo: loading = a bird gliding, empty "My mods" = one lonely bird, success = a bird with a check mark, conflict = two birds squabbling, error = a bird with its head in the sand. Error messages themselves stay plain and clear.
