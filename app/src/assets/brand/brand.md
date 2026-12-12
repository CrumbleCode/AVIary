# aVIary house style (2026-12-12)

The owner asked for a full redesign: modern, gaming, no dated gradients. The owner then drew the
logo on this style.

## Logo files

| File | What | Where it is used |
| --- | --- | --- |
| `logo.png` | Master artwork from the owner (wordmark on dark, 2172×724) | source only; do not edit |
| `wordmark.png` | Wordmark cut out on transparent, trimmed | title bar, welcome screen, About |
| `mark.png` | Square mark: the second "a" with the bird, transparent | title bar icon, small brand spots |
| `icon-source.png` | 1024 px app icon: the mark on a `#0A0C11` rounded tile | `npx tauri icon` → `src-tauri/icons`, favicon |

The sunset gradient lives only inside the logo; the UI itself stays one coral accent.
The second "a" of the master has a sliver of its counter showing on the bird's back; in
`mark.png` that spot is filled so the bird reads cleanly at small sizes.

## Colours

| Role | Hex | Use |
| --- | --- | --- |
| Accent (house colour) | `#FF6A4D` (coral) | primary buttons, Play, active states, focus, progress. Text on it: `#0A0C11` |
| Accent hover | `#FF8A72` | hover of accent buttons |
| Background | `#0A0C11` | window, title bar, sidebar (blue-tinted near-black, never pure black) |
| Content background | `#0F1219` | scrolling content area |
| Surface 1 / 2 / 3 | `#141821` / `#1B2030` / `#252B3D` | cards, inputs, hover/raised |
| Text / secondary / tertiary | `#EEF1F7` / `#A3ABBD` / `#6F7891` | |
| Success / warning / danger | `#3DDC97` / `#FFB547` / `#F2457F` (rose, kept apart from coral) | "works", "untested", "not checked" |

Rules: one accent only; status colours only for status; glow (accent at ~28 %) only behind hero
areas and the Play button, never as a rainbow gradient.

## Type

- Headings: Space Grotesk Variable (700, tight letter spacing).
- Text: Inter Variable, 14.5 px body.

## Shape and motion

Radius 10 / 14 / 20 px; 1 px borders at 7–13 % white; cards lift 3 px on hover; 150–200 ms
ease-out transitions; everything respects "reduce motion".

## Using the logo

Keep it on the dark background (`#0A0C11` or darker); give it room of at least the height of the
"a" on every side; never recolour, outline or stretch it. Below 24 px use the mark, not the
wordmark.
