# Design summary

Full detail is in `docs/SPEC.md` §14. This is the short version for people editing the UI.

- **Mode:** product UI (Operate). Familiar patterns, dense tables, one primary action per view.
- **Colour:** white, black and gray with a green tint (hue 152). Green (`--brand`) is the only accent. It is used for Create/Publish/Connect buttons, active toggles, selection and success. Tokens live in `apps/web/src/styles/globals.css`.
- **Buttons:** `default` is near-black. `brand` (green) is only for the one main action on a page.
- **Type:** Geist Sans for the UI, Geist Mono for IDs, Noto Sans Devanagari for Hindi. Sizes 12 / 13 / 14 / 16 / 20 / 24.
- **Corners and depth:** 8 px corners, borders instead of shadows. Shadows only on popovers and dialogs.
- **States:** every control has default, hover, focus-visible, active, disabled, loading and error.
- **Copy:** plain words, sentence case, rupee amounts with Indian grouping, times in IST.
- **Contrast:** run `npm run contrast` in `apps/web`. It checks the text and boundary pairs in light and dark and must have no FAIL lines.
