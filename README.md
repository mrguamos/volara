# Volara

A volume mixer for the macOS menu bar. Every app that's playing sound gets its own slider, and you can send each one to a different output: music to headphones, a call to the speakers.

<img src="design/screenshot.png" width="440" alt="Volara's menu bar panel">

It doesn't install an audio driver. Volara uses the process taps Apple added to Core Audio in macOS 14.2.

## What it does

- One slider per app, with a live level meter.
- An output picker per app. Apps left on "Default" follow the system output when you plug in headphones or switch in Control Center.
- Browser helper processes are grouped under their browser, so Chrome and Safari each show up as one row.
- Lives in the menu bar only, with an optional "Open at login" switch.

## Install

Download `Volara-0.1.0.zip` from the [latest release](https://github.com/mrguamos/volara/releases/latest), unzip it and move Volara to Applications. It needs macOS 14.2 or later on Apple Silicon.

The app isn't notarized by Apple yet, so the first launch takes a detour:

1. Double-click Volara. macOS refuses to open it.
2. Open System Settings > Privacy & Security, scroll down, and click "Open Anyway" next to the message about Volara.
3. Confirm, then allow Volara to record system audio when it asks.

After that it opens like any other app.

## Build from source

You need macOS 14.2 or later, Xcode (for the macOS SDK and the Metal compiler) and Rust.

```sh
git clone https://github.com/mrguamos/volara.git
cd volara
./bundle.sh
```

`bundle.sh` builds a release binary, wraps it in `Volara.app`, signs it and copies it to `/Applications`. On first launch macOS asks for permission to record system audio. Volara can't change any app's volume without it.

### Keeping the permission across rebuilds

By default the app is signed ad hoc, and macOS treats every rebuild as a new app and asks for audio permission again. To avoid that, sign with a certificate of your own:

1. In Keychain Access, open Certificate Assistant > Create a Certificate. Pick any name and set Certificate Type to "Code Signing".
2. Put that name in a file called `.sign-identity` in the repo (it's gitignored), or export it as `VOLARA_SIGN_IDENTITY`.

## How it works

To change another app's volume, Volara creates a tap on that app's audio, which silences its normal output. It then plays the captured audio back at your level, through a private aggregate device on the output you picked. That's why macOS shows the purple "System Audio Recording" indicator while Volara is working. The audio only passes through memory on its way to your speakers. Nothing is saved, and Volara has no network code.

Apps you haven't touched are only tapped while they play (for the meter), and the tap closes 5 seconds after they go quiet. Apps you've turned down or rerouted keep their tap while they're running, so they don't come back at full volume after a pause.

Grouping helper processes uses `responsibility_get_pid_responsible_for_pid`, an undocumented macOS function. It works fine for direct downloads, but it would have to be replaced before Volara could go on the App Store.

The Core Audio code is Objective-C in `shim/`. The UI is Rust with [GPUI](https://www.gpui.rs) in `src/`.

## Limitations

- Browser tabs share their browser's slider. Chrome mixes every tab in a single audio process, so per-tab volume would need a browser extension.
- No boost above 100%.
- Volumes and output choices reset when Volara restarts.
- Only tested on Apple Silicon.

## Development

```sh
cargo run --example screenshot -- design/screenshot.png
```

renders the panel offscreen with sample data, which is handy for checking UI changes without the menu bar. `examples/icon.rs` and `design/make_icon.py` regenerate the app icon.

## License

MIT
