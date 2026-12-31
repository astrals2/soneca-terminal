# Soneca artwork

![Soneca on a light background](logo-on-light.png)

![Five mascot expressions in reading order](mascot.png)

## Origin and permission

Touka drew the character, glasses, four-point hair clip, prompt key and lettering
for Soneca Terminal on a pixel grid. The colors build on the project brief.
All artwork in this directory is original and available under the project's
[Apache-2.0 license](../LICENSE). No fonts, third-party marks, external image data
or private customization files are included.

## Native assets

| File | Use |
| --- | --- |
| `soneca.ico` | Windows application resource. Eleven RGBA PNG entries with transparent corners. |
| `soneca-256.png` | Native window icon. Decode once, then pass RGBA pixels to the selected window backend. |
| `soneca-{16,20,24,32}.png` | Four hand-pixeled masters. Pick the closest size in **physical** pixels after scaling. |
| `mascot.png` | 160 × 32 transparent strip. Source rectangles (32 × index, 0, 32, 32). |
| `logo-on-dark.png`, `logo-on-light.png` | Hand-lettered 510 × 96 lockups. Display at 170 × 32 or an integer multiple. Accessible label “Soneca”. |
| `themes.toml` | Design tokens for [the workspace](../docs/DESIGN.md). |

The 32 px master doubles as frame 0. The other four frames are start,
success, failure and attention. The clip echoes the four directions of pane
navigation. The prompt is part of the keycap. Keep it clear of live input.

For an icon rebuild, keep 16, 20, 24 and 32 at native size. Enlarge the 20 px
master to 40 and 80, the 24 px master to 48, and the 32 px master to 64, 96,
128 and 256 using nearest-neighbor sampling. Pack in ascending order, 32 bits
per pixel. Use nearest sampling and integer pixel origins for the strip.

## Validation record

On Windows 11 build 22631, Windows Imaging Component decoded all 11 sizes.
Each frame matched its master pixel for pixel at integer scale. The first
sprite matched the 32 px master and both logos. Five poses were distinct.
All 36 foreground/background combinations in the guide met their targets.
Window rendering, executable packaging and runtime input tests belong to
the integrated application.

## Check on Windows

Run these lines in Windows PowerShell from the repository root. Expect eleven
square frames with widths 16, 20, 24, 32, 40, 48, 64, 80, 96, 128 and 256.

```powershell
Add-Type -AssemblyName PresentationCore
$uri = [uri](Resolve-Path assets/soneca.ico).Path
$icon = [Windows.Media.Imaging.IconBitmapDecoder]::new($uri, 'PreservePixelFormat', 'OnLoad')
$icon.Frames | Select-Object PixelWidth, PixelHeight
```
