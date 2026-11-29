# WPA3-SAE-only hotspot test branch

This branch restores WPA3-SAE hotspot support while avoiding the broken
WPA2/WPA3 transition mode.

## What changes

- `config_wifi_softap_sae_supported` is set back to `true`.
- `patches/wifi` makes default and saved transition-mode softap configs use
  WPA3-SAE only at the hostapd HAL boundary.
- `patches/settings` hides/remaps the WPA2/WPA3 transition option.
- `patches/hostapd` accepts the fresh SAE PMK when a client sends a stale PMKID,
  which is the status 53 (`INVALID_PMKID`) iPhone failure.

The patches are applied automatically from `vendorsetup.sh` when
`envsetup.sh` is sourced. Check the terminal output for `Wi-Fi WPA3 patch OK`
and `Settings WPA3 patch OK`. Do not set `PATCH_WPA3=0` when testing this branch.

## What to test

1. Build with this device branch and make sure the Wi-Fi and Settings patches
   were applied.
2. Open hotspot security settings. Expected choices: WPA3-SAE, WPA2-PSK, None.
   WPA2/WPA3 transition should not be offered.
3. Set the hotspot to WPA3-SAE and test with an iPhone.
4. A WPA2-only client is expected to fail on WPA3-SAE. That is normal.

## Logs to capture if the iPhone still fails

```sh
adb logcat -b all | grep -i -E 'hostapd|wpa3|sae|pmkid'
adb shell dmesg | grep -i -E 'wlan|sae|pmkid'
```

If this test fails, the next step is a MediaTek hostapd/driver/firmware fix;
this branch only removes the broken transition-mode path.

## Fallback

Switch back to `lineage-23.2` (or set `PATCH_WPA3=0`) to return to the stable
WPA2-only hotspot behavior from commit `85a6419`.
