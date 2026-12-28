# @ever-pinler/shell

The frame of the web app: the session, the routes, and everything around a page (sidebar, top bar, side panel).

The frame is the one of the Ever apps. It is ported from Ever Platform (`ever-co/platform`, `packages/shell/app-shell`
at commit `26429b81`), rewritten for Solid 2 and the kit of this repository:

| Here | Ever Platform |
|---|---|
| `src/workspace/frame.tsx`, `packages/kit/ui/src/styles/frame.css` | `Chrome.tsx` |
| `src/workspace/navigation.tsx`, `src/workspace/menu.ts`, `areaGroups` in `packages/contract/feature/src/positions.ts` | the grouped navigation of `Chrome.tsx` |
| `packages/kit/tokens/src/theme.ts`, `ThemeToggle` in `packages/kit/ui/src/shared/theme.tsx` | `theme.ts`, `ThemeToggle.tsx` |
| `src/workspace/ever-apps.ts`, `src/workspace/app-launcher.tsx`, `LinkMenu` in the kit | `ever-apps.ts`, `BuiltInLauncher.tsx` (with `AppRail`) |
| `src/workspace/launcher-placement.ts` | `launcher-placement.ts` |
| `src/pages/preferences.tsx` | `PreferencesPage.tsx`, `ThemeSwitch.tsx` |
| `src/workspace/palette-search.ts`, `src/workspace/command-palette.tsx` | `command-palette.ts`, `CommandPalette.tsx` |

The side panel keeps its own contract (`sidePanel` in the feature contract, `src/workspace/side-panel.tsx`): the
frame gives it a column on either side of the page, or the place of the page, and the feature draws the panel.

The App Launcher lists the Ever apps the installation links to: `everApps` in the boot document, an `id` to address
map. Without it there is no launcher, so an installation run by anybody else shows nothing of the Ever apps.
