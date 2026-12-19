# cosmic
> a caelestia shell recreation for windows

## features
- live wi-fi, bluetooth, and battery status hover cards
- app launcher with search and app icons, and a settings page to customize the start menu icon
- custom power off menu

## requirements
- **OS:** Windows 10 (only tested on 22H2) or Windows 11 (not tested) (64-bit recommended; 32-bit Windows 10 is untested)
- **Runtime:** Microsoft Edge WebView2 Runtime (pre-installed on Windows 11 and most Windows 10 systems)
- **Display:** Currently only supports the **primary monitor**. No multi-monitor support has bene added yet.

## get started
you can either: **download the pre-compiled installer from releases, or build from source.**

### downloading from releases
1. go to the **[releases page](https://github.com/adeebur-x64/cosmic/releases)**
2. click on either the 32 bit or 64 bit installer according to what your computer is
3. run the installer and follow the instructions
4. launch cosmic and start using it!

### building from source
1. clone the repository (`git clone` or download zip)
2. install dependencies:
   - with pnpm (**recommended** : `pnpm install`
   - or with npm: `npm install`
3. run:
   - `pnpm run tauri` (or `npx tauri dev`)

## known quirks
- when you first launch the app, the windows would kinda jump around before settling.
- rounded corners won't appear to work initially and would only work when you click on the cosmic sidebar to put it in focus.
- the top left and top right corners of cosmic side & top bars are for some reason rounded which i can't figure out why.
- only works on the primary monitor.

## ai usage
> ai [gemini 4 hydrogen (high) and gemini helium (high) in antigravity] was used to make the rust / backend part of the project while most of the ui / frontend work was created manually.
