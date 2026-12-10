# Save Garage 1.54.0 (bundled, unchanged)

**Save Garage** by **NotHGM** — <https://github.com/NotHGM/save-garage>
Free software under the GNU GPL v3 with the additional terms in its `app/NOTICE`
(see `app/LICENSE` and `app/CREDITS.md` inside the zip). All credit for it goes to
its author and the people its CREDITS name.

`SaveGarage-1.54.0-windows-x64.zip` is the official release asset of
<https://github.com/NotHGM/save-garage/releases/tag/v1.54.0>, byte for byte:

    SHA-256 4e175d15063f6f4b37e2b60f77d34f449b53186031c70b025a0931677d9d7449

It is kept here so the launcher never downloads Save Garage from anywhere: `build.rs`
refuses to build when the zip's SHA-256 differs from the one above, the zip is built
into the launcher, and the launcher checks the SHA-256 again before it unpacks it into
`<package>\tools\SaveGarage` the first time Save Garage is used. Save Garage's own
automatic updates are switched off there (`app\data\config.json`).

Its complete source is the zip itself (Python, under `app/engine` and `app/ui`), and
its repository above. The launcher only starts it and talks to its local API.
