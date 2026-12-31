# Soneca workspace

Native interaction proposal for Windows. The rendering backend is pending the
architecture decision. Examples below are design studies. Runtime acceptance
belongs in [the alpha matrix](ALPHA_ACCEPTANCE.md).

## One project list, one input target

```text
 Soneca       [ + ] │ Codit / API    main     │ Codit / Web           │
 Find a session     │                         │                       │
 ▾ Codit            │                         │                       │
 ▌ CX  API    Active│                         │                       │
   CC  Web    Active├─────────────────────────┴───────────────────────┤
   PS  Tests  Exit 1│ Codit / Tests                         Exit 1    │
 ▸ Veyrath          │                                                 │
 Settings           │                                                 │
```

- Put the [sleepy keycap](../assets/README.md) beside the name and Settings
  at the foot. Pin favorites inside each project. Filter by project, session
  or shell. Reorder by drag or keyboard menu.
- Logical pixels · sidebar 248 (drag 192–360), icon rail 48 below 760,
  drawer below 520. Restore the saved width when space returns.
- Mark selection with a 3 px accent bar and keyboard focus with a separate
  2 px outline. Pair tool initials with a name and state. In the rail,
  expose project, name and state on hover, focus and accessible label.
  Show only confirmed Git and path metadata. Flag manual tool labels.
- New session previews detected tool, program, arguments, project and
  directory. Launch only on confirmation. Restored and duplicated layouts
  offer **Start session**. Gate conversation resume on adapter support.
- Split opens the picker to the right or below. Cancel preserves geometry.
  Require 32 columns × 8 rows per pane. When too small, explain the limit
  and show the active pane without discarding siblings. Dividers have a
  1 px line, 8 px hit area and arrow steps of one cell. Resize each PTY
  to measured cells.
- Spacing 4, headers 32, compact/roomy rows 32/40, targets ≥28.
  Prefer [IBM Plex Sans and Mono](https://github.com/IBM/plex)
  (OFL-1.1, not bundled). UI 14/20, terminal 15/21. Fall back to available
  sans and fixed-pitch fonts. Remeasure on font or scale change.

## What the user can trust

Keep the process label visible while a task event adds detail. Session
selection, task activity and keyboard focus are independent.

| Evidence | Label and cue | Mascot frame |
| --- | --- | --- |
| Live child process | Active · solid dot | 1 briefly on start, then 0 |
| Verified input request | Input needed · return arrow | 4 |
| Official pending permission | Approval needed · lock | 4 |
| Confirmed task success | Task complete · check | 2 briefly |
| Observed exit | Exited 0 or Exit N · stop square | 0 or 3 on failure |
| Launch failure or failed task | Failed · warning triangle and reason | 3 |
| Evidence lost or unavailable | Unknown or Disconnected · question mark | 0 |

Silence carries no process meaning. Output
may set an unread mark. Never derive approval, identity or progress from
printed text. Hide unsupported events. An alert opens its session without
approving anything. Keep alerts out of the terminal grid and omit output
from desktop notifications. Announce state changes once, without stealing focus.

## Input and navigation

| Proposed keys | Behavior |
| --- | --- |
| Ctrl+Shift+T / W | New session / confirm closing a live pane |
| Ctrl+Shift+B / P | Toggle rail / search sessions and actions |
| Ctrl+Shift+D / E | Split right / below |
| Ctrl+Shift+Arrow / 1–9 | Focus adjacent pane / visible session by order |
| Ctrl+Shift+C / V / F | Copy selection / paste with multiline review / find output |
| Ctrl+Plus / Minus / 0 | Increase, decrease or reset terminal zoom |

Ctrl+Shift+L moves between the list and active pane. In controls, Tab and
Shift+Tab traverse actions. Arrows navigate groups,
Enter activates, F2 renames and Shift+F10 opens the row menu with keyboard
move, split, duplicate layout and close actions. Escape dismisses the top layer and restores its opener. Inside
the grid, send Tab, Escape, Ctrl+C, Ctrl+Z and all unbound keys to the PTY.
Let users remap or disable conflicting shortcuts. A focused dialog owns
typing exclusively. After close, focus the nearest live sibling or the picker.

## Themes and preferences

Use [sRGB tokens](../assets/themes.toml) for UI and default terminal colors.
Preserve application-selected ANSI colors. Use canvas for output, panel for
navigation and selected for the current row. Pair accent with canvas on
filled actions. Use line only for control boundaries. Ratios below are the
minimum across all three backgrounds, rounded to two decimals.

| Theme | Text | Secondary | Focus / accent | Success | Error | Line |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| Dark | 8.87 | 6.11 | 5.42 | 5.79 | 5.96 | 3.50 |
| Light | 9.99 | 5.03 | 5.56 | 5.66 | 5.77 | 3.29 |

Target [4.5∶1 for labels](https://www.w3.org/WAI/WCAG22/Understanding/contrast-minimum.html)
and [3∶1 for controls](https://www.w3.org/WAI/WCAG22/Understanding/non-text-contrast.html).
Recheck after transparency or palette changes. Prefer opaque surfaces.

Settings → Appearance previews system/dark/light, font, zoom, density,
sidebar/classic tabs, mascot, effects, motion and transparency. Default to
dark, compact, sidebar, mascot on, system motion, effects and transparency
off. Save per user in versioned settings. Cancel restores the previous
values. Store pane geometry separately per workspace.

Fade menu, workspace and notification changes for at most 100 ms. Resize immediately.
Show a one-shot mascot response for 600 ms. Pending attention takes priority.
Reduced motion (OS or user) disables fades, timed poses and cursor blinking.
Pause animation work while inactive or minimized. Keep static text cues
available with the mascot hidden.

**Integration check** — try two projects, two agents and an exited test pane
using only the keyboard. Repeat at 100/150/200% DPI, in both themes and a
narrow window. Verify focus return, PTY resize, no cross-pane input, no
background launches on restore and no motion in reduced mode.
