# Fludworks palette reference

Saved design reference for Fludworks products. Palette names describe design directions; the implementation status below is specific to Minimal Clip 0.5.2. Reuse these colors with the product's own accessibility and platform checks.

## Signature colors

| Token | Hex | Intended role |
| --- | --- | --- |
| Paper | `#F0EDE4` | Warm light surface or dark-theme text |
| Ink | `#20211D` | Warm charcoal surface or light-theme text |
| Signal | `#E17642` | Primary action and copper-orange accent |
| Moss | `#6D7350` | Secondary accent; not small text on a dark surface |

## Approved palette collection

| Palette / alternate name | Base | Field / panel | Text | Accent | Status |
| --- | --- | --- | --- | --- | --- |
| Original Paper / Ink / Signal / Moss | `#F0EDE4` | `#E4E0D5` | `#20211D` | `#E17642` | Available |
| Ink / Charcoal Glass | `#20211D` | `#2D2E28` | `#F0EDE4` | `#E17642` | Available |
| Burnished Copper / Warm Smoked Glass | `#251A15` | `#2A1C16` | `#F0E7DB` | `#C98A60` | Available |
| Deep Ink / Near-black Glass | `#10120F` | `#1A1C17` | `#F0EDE4` | `#E17642` | Available |
| Paper After Dark / Warm Olive Charcoal | `#2D2D25` | `#37372E` | `#F0EDE4` | `#E17642` | Available |
| Oxblood / Deep Red Glass | `#260E14` | `#290F16` | `#F3E9E3` | `#CE615B` | Available |
| Fludworks Kiln — light and dark | Not finalized | Not finalized | Not finalized | Copper family | Retained family name; tokens still to choose |

Keep light and dark counterparts in the design collection. A light counterpart is not automatically a shipped app mode, and unfinished tokens should not be treated as final. Oxblood / Deep Red Glass and Burnished Copper / Warm Smoked Glass are paired names, not duplicate presets. “Warm smolt glass” refers to the Warm Smoked Glass direction unless renamed later.

Current favorites: **Ink** and **Burnished Copper**.

## Other retained directions

| Palette | Base | Panel / secondary | Text | Accent | Status |
| --- | --- | --- | --- | --- | --- |
| Violet Glass | `#080B10` | `#111922` | `#F5F5F2` | `#8B7CFF` | Available; muted text `#B8C2CC` |
| Tidal | `#0B171B` | `#7C98A5` | `#E5EEEB` | `#73B9A2` | Optional future concept |
| Dusk | `#1A1420` | `#D49B7B` | `#EFE7F1` | `#B798D2` | Optional future concept |

Secondary text: original Paper uses `#595B50`; Ink and Burnished Copper use `#C4BFAE`. Suggested lighter Moss-like accents for dark concepts are `#ACB18A` or `#ADB18A`; these are not a guarantee of text contrast.

## Glass and shape

- Frosted, tinted glass with rounded window edges and clean pill controls.
- Latest comparison: **29% tint**, reduced from **37%**. Lower tint means more transparency. The app preserves each user's saved tint; new/default settings remain 37%.
- CSS concept: `blur(26px) saturate(150%)`. Earlier exploration used 170% saturation. These are visual references; native Windows acrylic does not reproduce CSS exactly.
- Window corner reference: 22px; native Windows controls and captions may differ.
- Use a continuous surface behind labels; avoid opaque rectangles behind individual text lines.
- Segoe UI Variable Text is the native font direction, with platform fallback. Prefer medium emphasis over heavy headings.

```css
/* Reference tokens; not a complete drop-in application theme. */
:root {
  --fludworks-paper: #F0EDE4;
  --fludworks-ink: #20211D;
  --fludworks-signal: #E17642;
  --fludworks-moss: #6D7350;
  --fludworks-copper-base: #251A15;
  --fludworks-copper-accent: #C98A60;
  --fludworks-glass-tint: 29%;
  --fludworks-window-radius: 22px;
}
```

## Product rules

Keep important text readable over both bright and dark content. Tint alone cannot guarantee contrast over a changing game. Pair live, stopped, waiting and error colors with words or icons. Preserve visible keyboard focus even when mouse interaction stays seamless. Keep background observation lightweight, and never use fake health values to imply the recorder is working.

Minimal Clip offers Follow Windows, Violet Glass, Original Paper, Ink, Burnished Copper, Deep Ink, Paper After Dark and Oxblood. Older explicit Light settings remain readable; applying the current Follow Windows choice migrates that preference to Windows-following appearance. Appearance changes remain drafts until Apply. Fludworks branding should be small and intentional, such as “by Fludworks” in the sidebar.
