<p align="center">
  <img src="crates/ardia-ui/assets/app-icon.png" width="96" height="96" alt="">
</p>

<h1 align="center">Aurelia Browser</h1>

<p align="center">
  A small, quiet browser for Windows by <a href="https://limat3.github.io/aurelia-business-solutions/">Aurelia Business Solutions</a>.<br>
  A fork of Chromium and Helium with visual and performance improvements. No tracking. Made with Claude.
</p>

## What it has

- Tabs in a slim strip on any side of the window, in one top bar, or in a sidebar
- uBlock Origin and SpeedCraft built in, and extensions from the Chrome Web Store
- No usage data, crash reports or other tracking sent to anyone

[Download the latest release](https://github.com/limat3/aurelia-browser/releases/latest): x64 for Intel and AMD PCs, ARM64 for Windows on ARM. Aurelia doesn't update itself yet, so come back for newer versions.

## Security updates

The engine is Chromium with Helium's patches. Its versions are in
[helium-pins.ini](scripts/windows/engine/helium-pins.ini) and shown in Settings › General.
The [Helium updates](.github/workflows/helium-updates.yml) workflow compares them with Helium's newest release and
builds a test version when a newer engine is ready. A person checks it before it is installed anywhere.

## Credits

Aurelia is built from [Ardia](https://github.com/ardia-browser/ardia) by Mantra Patel, and uses the engine Ardia
builds from [Chromium](https://www.chromium.org/) and [Helium](https://github.com/imputnet/helium-chromium).
Thank you to everyone who makes them. Aurelia isn't made or supported by any of these projects.
The folders for Ardia's phone apps and website are still here so its fixes are easy to bring over.

Aurelia is free software under [GPL 3](LICENSE); most source files are also under [Apache 2.0](LICENSE.Apache-2.0).
Every credit is in [NOTICE](NOTICE).
