# patches/settings

`0001-Settings-hide-WPA2-WPA3-transition-hotspot.patch`

Hides the broken WPA2/WPA3 transition-mode hotspot option and treats saved
transition configs as WPA3-SAE only in the Settings UI.

Changes:

- New hotspot security screen: removes the WPA2/WPA3 transition item and maps
  a saved transition config to WPA3-SAE.
- Legacy tether security preference: removes transition mode from the available
  options, refreshes the preference entries/values, and maps a saved transition
  config to WPA3-SAE.

Reason: WPA2/WPA3 transition mode is the mode that fails for Apple clients on
the MTK softap driver. WPA3-SAE and WPA2-PSK remain selectable.

Applied by `vendorsetup.sh` on every `envsetup.sh` run, once, idempotently.
Opt out with `PATCH_WPA3=0`.

By hand, from `packages/apps/Settings`:

```sh
git apply ../../device/tecno/KL5/patches/settings/0001-*.patch
git apply --reverse ../../device/tecno/KL5/patches/settings/0001-*.patch
```

Generated against lineage-23.2 with these base file hashes:

- `src/com/android/settings/wifi/tether/WifiHotspotSecurityViewModel.java`
  `15e10ce6f8d2017b8583e2d367a486bcaa0404454121832f2078587a40f12c15`
- `src/com/android/settings/wifi/tether/WifiTetherSecurityPreferenceController.java`
  `6e0ab1e1d75d3031b20b0cb4445d79db14de3d851d0bfd6ad2eb2cbbd61bdbf7`

If those files change, the patch stops applying and `vendorsetup.sh` reports it.
