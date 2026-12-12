# AVIary house style (2026-12-12)

The owner asked for a full redesign: modern, gaming, no dated gradients. The old sunset logo
(`logo.png`, `logo-1200.png`) is no longer used in the UI; the owner will draw a new logo on this
style. Until then the UI uses a text wordmark (Space Grotesk, bold) and a small coral mark.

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

## For the logo

Works best as a simple mark that reads at 16 px in the title bar, in coral `#FF6A4D` on `#0A0C11`,
plus a white version. The app icon should come from the same mark.
