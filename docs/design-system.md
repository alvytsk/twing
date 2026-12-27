# Design system

Status: Approved 2026-12-27

Compact, quiet and keyboard-first. No gradients, glass, large cards or decorative motion.

## Colour tokens

| Token | Value | Use |
|---|---|---|
| `bg.app` | `#151515` | Window |
| `bg.surface` | `#1B1B1B` | Sidebar, groups |
| `bg.elevated` | `#222222` | Hover, controls |
| `border` | `#303030` | Separators, outlines |
| `text.primary` | `#E6E6E6` | Values, labels |
| `text.secondary` | `#9CA3AF` | Descriptions, units |
| `accent` | `#7AA2F7` | Selection, focus ring |
| `status.ok` | `#8CBF7F` | Confirmed, charging |
| `status.warn` | `#D9A860` | Pending, simulated |
| `status.error` | `#E07A7A` | Failed |

Views use tokens, never literals. Status always has text or an icon as well as colour. Following the DMS palette is a later option.

## Metrics

- Spacing: 4, 8, 12, 16, 24 px
- Row height: 32 px; sidebar: 200 px; radius: 4 px, 6 px maximum
- Text: 13 px body, 12 px secondary, 20 px key metric; system UI font with tabular figures if available
- Below 640 px logical width the sidebar shows icons only; supported minimum is 480 × 480

## Components for v0.1

Button, Switch, SegmentedControl, NavigationItem, Sidebar, Badge, ProgressBar, MetricValue, SettingRow, Section, InlineMessage.

The charge limit uses SegmentedControl because hardware exposes discrete levels.

Each interactive component has default, hover, focus-visible, pressed, disabled and, where relevant, pending states, plus an AccessKit role and name.
