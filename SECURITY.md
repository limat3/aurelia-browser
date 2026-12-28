# Security policy

Only the newest Aurelia build gets fixes.

## Where fixes come from

Aurelia's engine is Chromium with Helium's patches. The [Helium updates](.github/workflows/helium-updates.yml) workflow
watches Helium's releases, and [helium-pins.ini](scripts/windows/engine/helium-pins.ini) says which versions this copy uses.

## Reporting a problem

Don't put the details of a security problem in a public issue. Open an
[issue](https://github.com/limat3/aurelia-browser/issues/new) that only says you have a security report, and we'll agree on
a private way to send it.

If the problem is also in [Helium](https://github.com/imputnet/helium-chromium),
[Chromium](https://www.chromium.org/Home/chromium-security/reporting-security-bugs/) or
[Ardia](https://github.com/ardia-browser/ardia/security), report it there too, so everyone gets the fix.
