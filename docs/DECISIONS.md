# Decisions and assumptions

- Package manager for the web app is npm, because pnpm is not available under the system mise setup. Can switch to pnpm later.
- `just` is not installed, so a Makefile is used for dev commands.
- Light-mode brand green was darkened to oklch(0.52 0.15 152) so white button text passes 4.5:1 contrast.
- The shadcn CLI installed an unrelated npm package named `cn` and imported from it. Removed it and pointed imports at `@/lib/utils`.
- TypeScript 7 removed `baseUrl`, so the `@/*` alias uses `paths` only.
- Login page and sidebar credits are placeholders until the auth and billing phases.
